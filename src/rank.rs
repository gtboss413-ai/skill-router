//! 相同的检索器处理任意技能及用户自定义意图。语义相似度只能产生建议。
use crate::{
    catalog::Item,
    config::Runtime,
    embedding::{Cache, dot},
    profile::{Prediction, Samples},
    text::Facts,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    time::{Duration, Instant},
};

const CONFIDENT: f32 = 0.63;
const MIN_GAP: f32 = 0.038;

#[derive(Default, Serialize)]
pub struct Recall {
    pub backend: &'static str,
    pub ready: usize,
    pub children: usize,
    pub children_ready: usize,
    pub updated: usize,
    pub elapsed_ms: u128,
    pub intent: String,
    pub confidence: f32,
    pub candidates: Vec<String>,
    pub similarity: f32,
    pub total: usize,
    pub follow: bool,
    #[serde(skip)]
    pub profiles: BTreeMap<String, Prediction>,
    #[serde(skip)]
    pub referential: bool,
}

pub fn named(skill: &Item, name: &str) -> bool {
    skill.name.eq_ignore_ascii_case(name) || skill.label.eq_ignore_ascii_case(name)
}
pub fn listed(skill: &Item, names: &[String]) -> bool {
    names.iter().any(|s| named(skill, s))
}
pub fn enabled(skill: &Item, facts: &Facts, rt: &Runtime) -> bool {
    !listed(skill, &rt.options.disabled) && !facts.denied.iter().any(|s| named(skill, s))
}
pub fn automatic(skill: &Item, rt: &Runtime) -> bool {
    !skill.manual && !listed(skill, &rt.options.manual)
}

fn accepts(item: &Item, chosen: &[String], items: &[Item], facts: &Facts) -> bool {
    let caps = &item.capabilities;
    if facts.read_only
        && !matches!(
            caps.effects.trim().to_ascii_lowercase().as_str(),
            "" | "none" | "false" | "read" | "read-only" | "只读" | "无"
        )
    {
        return false;
    }
    if !caps.avoid.is_empty() {
        let lower = facts.text.to_lowercase();
        if caps
            .avoid
            .split([',', '，', '|'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|s| lower.contains(&s.to_lowercase()))
        {
            return false;
        }
    }
    for previous in chosen {
        if named(item, previous) {
            return false;
        }
        if let Some(other) = items.iter().find(|s| named(s, previous))
            && (listed(other, &caps.conflicts) || listed(item, &other.capabilities.conflicts))
        {
            return false;
        }
    }
    true
}

// 依赖图按名称拓扑展开。缺失、被禁用、仅手动及循环依赖均不能使隐式候选通过。
fn eligible<'a>(items: &'a [Item], facts: &Facts, rt: &Runtime) -> Vec<&'a Item> {
    use std::collections::{HashSet, VecDeque};
    let allowed: Vec<_> = items
        .iter()
        .filter(|s| enabled(s, facts, rt) && automatic(s, rt))
        .collect();
    let mut degree = Vec::with_capacity(allowed.len());
    let mut waiting = HashMap::<&str, Vec<usize>>::new();
    let mut ready = VecDeque::new();
    for (idx, skill) in allowed.iter().enumerate() {
        let deps = &skill.capabilities.requires;
        degree.push(deps.len());
        if deps.is_empty() {
            ready.push_back(idx);
        }
        for dep in deps {
            waiting.entry(dep).or_default().push(idx);
        }
    }
    let mut emitted = HashSet::new();
    while let Some(idx) = ready.pop_front() {
        let skill = allowed[idx];
        for name in [&skill.name, &skill.label] {
            let key = name.to_ascii_lowercase();
            if !emitted.insert(key.clone()) {
                continue;
            }
            if let Some(children) = waiting.remove(key.as_str()) {
                for child in children {
                    degree[child] -= 1;
                    if degree[child] == 0 {
                        ready.push_back(child);
                    }
                }
            }
        }
    }
    allowed
        .into_iter()
        .zip(degree)
        .filter_map(|(skill, left)| (left == 0).then_some(skill))
        .collect()
}

pub fn retrieve(
    rt: &Runtime,
    items: &[Item],
    facts: &Facts,
    chosen: &[String],
    warm: bool,
    skip: bool,
) -> Recall {
    let start = Instant::now();
    let opt = &rt.options;
    let mut result = Recall {
        backend: "skipped",
        ..Recall::default()
    };
    if !warm && (skip || facts.text.is_empty() || facts.private) {
        return result;
    }
    let Some(provider) = opt.embedding.as_ref() else {
        result.backend = "disabled";
        return result;
    };
    let samples = Samples::load(opt);
    let pool: Vec<_> = eligible(items, facts, rt)
        .into_iter()
        .filter(|s| {
            !listed(s, &opt.managed)
                && (!s.description.is_empty() || !s.capabilities.usage.is_empty())
        })
        .collect();
    let corpus: Vec<String> = pool
        .iter()
        .map(|s| {
            let caps = &s.capabilities;
            [s.name.as_str(), &caps.usage, &caps.output, &s.description]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(640)
                .collect()
        })
        .collect();
    // 先填现有父向量和意图样例。子块索引使用独立区间，不改变样例的行号。
    let mut children = Vec::new();
    let mut ranges = Vec::with_capacity(pool.len());
    for skill in &pool {
        let start = children.len();
        if opt.parent_child != Some(false) {
            children.extend(crate::chunks::children(
                skill,
                &opt.syntax,
                opt.child_references,
            ));
        }
        ranges.push(start..children.len());
    }
    result.children = children.len();
    let docs: Vec<_> = corpus
        .iter()
        .map(String::as_str)
        .chain(samples.documents())
        .chain(children.iter().map(String::as_str))
        .collect();
    result.total = docs.len();
    if docs.is_empty() && !warm {
        return result;
    }
    let query: String = facts.text.chars().take(512).collect();
    let timeout = if warm {
        Duration::from_secs(90)
    } else {
        Duration::from_millis(opt.timeout_ms.unwrap_or(115).clamp(10, 500))
    };
    let data =
        Cache::new(&rt.cache, provider).retrieve(&docs, (!warm).then_some(query.as_str()), timeout);
    result.ready = data.rows.iter().flatten().count();
    let (primary_rows, child_rows) = data.rows.split_at(docs.len() - children.len());
    result.children_ready = child_rows.iter().flatten().count();
    result.updated = data.updated;
    result.elapsed_ms = start.elapsed().as_millis();
    // 缓存的技能向量不能替代本轮查询。失败、超时或无模型时，宿主保留选择权。
    if data.failed {
        result.backend = "degraded";
        return result;
    }
    if warm {
        result.backend = "warm";
        return result;
    }
    let Some(mut vector) = data.query else {
        result.backend = "degraded";
        return result;
    };
    let (skill_rows, sample_rows) = primary_rows.split_at(pool.len());
    // 冷启动时不让恰好排在目录前面的技能享有选择优势。
    if skill_rows.iter().any(Option::is_none) {
        result.backend = "warming";
        return result;
    }
    result.backend = "semantic";
    let mut expanded = false;
    if sample_rows.iter().all(Option::is_some) {
        let class = samples.classify(&vector, sample_rows);
        result.intent = class.intent;
        result.confidence = class.confidence;
        result.profiles = class.profiles;
        result.referential = class.referential;
        expanded = !result.intent.is_empty()
            && result.confidence >= 0.61
            && !opt
                .flow
                .get(&result.intent)
                .is_some_and(|f| f.silent || f.inherit)
            && samples.expand(&mut vector, sample_rows, &result.intent);
    }
    let mut parents = Vec::new();
    let mut best_parent = f32::NEG_INFINITY;
    let prefs = opt
        .preferences
        .get(&result.intent)
        .filter(|_| !result.intent.is_empty());
    let mut chosen = chosen.to_owned();
    let limit = opt.max_candidates.unwrap_or(2);
    for ((skill, row), range) in pool.iter().zip(skill_rows).zip(ranges) {
        let Some(descriptor) = row else { continue };
        if !accepts(skill, &chosen, items, facts) {
            continue;
        }
        let parent = dot(&vector, descriptor);
        best_parent = best_parent.max(parent);
        parents.push((skill, range, parent));
    }
    let mut hits = Vec::with_capacity(parents.len());
    for (skill, range, parent) in parents {
        let mut similarity = parent;
        // 子块尚未齐备时，全目录使用原来的父向量排序，避免部分技能抢先加分。
        if result.children_ready == result.children
            && let Some(best) = child_rows[range]
                .iter()
                .flatten()
                .map(|child| dot(&vector, child))
                .max_by(f32::total_cmp)
        {
            // 父块已明确命中时，微弱的局部相似度优势不足以推翻整体判断。
            let fused = crate::chunks::score(parent, best);
            if best_parent < CONFIDENT || fused >= best_parent + MIN_GAP {
                similarity = fused;
            }
        }
        let preferred = prefs.is_some_and(|v| listed(skill, v));
        let tie = if listed(skill, &opt.prefer) {
            0.016
        } else {
            0.
        };
        let score = if preferred {
            1. + similarity * 0.01
        } else {
            similarity + tie
        };
        hits.push((*skill, score, similarity, preferred));
    }
    hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.label.cmp(&b.0.label)));
    if let Some(&(first, best, similarity, preferred)) = hits.first() {
        result.similarity = similarity;
        let gap = best - hits.get(1).map_or(0., |s| s.1);
        let distinct = preferred
            || expanded && similarity >= 0.57
            || best >= CONFIDENT
            || best >= 0.555 && gap >= MIN_GAP;
        if limit > 0
            && distinct
            && !opt.flow.get(&result.intent).is_some_and(|f| {
                f.inherit || f.silent && !preferred && similarity <= result.confidence + 0.05
            })
        {
            result.candidates.push(first.label.clone());
            chosen.push(first.label.clone());
            if limit > 1
                && let Some(&(other, score, _, _)) = hits.get(1)
                && score >= 0.565
                && (!expanded || score >= 0.61)
                && best - score < 0.065
                && accepts(other, &chosen, items, facts)
            {
                result.candidates.push(other.label.clone());
            }
        }
    }
    result.elapsed_ms = start.elapsed().as_millis();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_data() {
        let map: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../assets/examples.json")).unwrap();
        assert!(
            map.iter()
                .all(|(name, v)| crate::catalog::valid(name) && !v.is_empty())
        );
    }
}
