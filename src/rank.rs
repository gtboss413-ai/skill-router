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

// 对照同主题下的执行请求。弱相似需要更大的分差，避免仅凭主题一致就否决。
fn suppress(passive: f32, action: f32) -> bool {
    let margin = passive - action;
    (passive >= 0.65 && margin >= 0.05) || (passive >= 0.60 && margin >= 0.15)
}

const CONFIDENT: f32 = 0.63;
const SECOND_MIN: f32 = 0.565;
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

// 融合后前两名接近时，要求同一个父块明确领先，且第三名不能挤在同一分数段。
fn corroborated(parent: f32, leader: f32, runner: f32, second: f32, third: f32) -> bool {
    const SUPPORT_GAP: f32 = 0.03;
    parent == leader
        && parent >= 0.60
        && parent - runner >= SUPPORT_GAP
        && second >= SECOND_MIN
        && second - third >= SUPPORT_GAP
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
    #[cfg(all(feature = "bundled", not(feature = "qwen")))]
    let builtin = provider.endpoint == crate::offline::ENDPOINT;
    #[cfg(any(not(feature = "bundled"), feature = "qwen"))]
    let builtin = false;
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
    // 通用的暂停和释义样例与技能共用一次查询。只抑制建议，不影响点名和宿主权限。
    #[cfg(feature = "qwen")]
    let qwen = provider.endpoint == crate::qwen::ENDPOINT;
    #[cfg(not(feature = "qwen"))]
    let qwen = false;
    let controls: Vec<&str> = if qwen && opt.defaults != Some(false) {
        serde_json::from_str(include_str!("../assets/passive.json")).expect("validated examples")
    } else {
        vec![]
    };
    let contrasts: Vec<[&str; 2]> = if controls.is_empty() {
        vec![]
    } else {
        serde_json::from_str(include_str!("../assets/contrast.json")).expect("validated pairs")
    };
    let docs: Vec<_> = corpus
        .iter()
        .map(String::as_str)
        .chain(samples.documents())
        .chain(controls.iter().copied())
        .chain(children.iter().map(String::as_str))
        // 附加到末尾，保持原文档的分批次序和父子块索引。
        .chain(contrasts.iter().flatten().copied())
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
    let cache = Cache::new(&rt.cache, provider);
    let input = (!warm).then_some(query.as_str());
    #[cfg(feature = "qwen")]
    let data = if provider.endpoint == crate::qwen::ENDPOINT {
        cache.qwen(&rt.home.join("skill-router/bin/qwen"), &docs, input)
    } else {
        cache.retrieve(&docs, input, timeout)
    };
    #[cfg(not(feature = "qwen"))]
    let data = cache.retrieve(&docs, input, timeout);
    result.ready = data.rows.iter().flatten().count();
    let (original, pairs) = data.rows.split_at(docs.len() - contrasts.len() * 2);
    let (primary_rows, child_rows) = original.split_at(original.len() - children.len());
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
    let (sample_rows, control_rows) = sample_rows.split_at(sample_rows.len() - controls.len());
    if control_rows
        .iter()
        .flatten()
        .any(|row| dot(&vector, row) >= 0.65)
        || pairs
            .as_chunks::<2>()
            .0
            .iter()
            .any(|pair| match (&pair[0], &pair[1]) {
                (Some(passive), Some(action)) => {
                    suppress(dot(&vector, passive), dot(&vector, action))
                }
                _ => false,
            })
    {
        return result;
    }
    let mut expanded = false;
    let mut tentative = None;
    let mut allow_rescue = false;
    if sample_rows.iter().all(Option::is_some) {
        let class = samples.classify(&vector, sample_rows);
        tentative = class.tentative;
        allow_rescue = class.intent.is_empty()
            && !facts.material
            && opt.prefer.is_empty()
            && !tentative
                .as_ref()
                .and_then(|label| opt.flow.get(label))
                .is_some_and(|flow| flow.silent || flow.inherit);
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
    let mut runner_parent = f32::NEG_INFINITY;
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
        // 保留并列父块，避免把同分误判为明确领先。
        if parent > best_parent {
            runner_parent = best_parent;
        } else {
            runner_parent = runner_parent.max(parent);
        }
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
            // 静态向量可能放大短段落的偶然相似，要求摘要也有语义支持。
            let fused = if builtin && parent < 0.45 {
                parent
            } else {
                crate::chunks::score(parent, best)
            };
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
        hits.push((*skill, score, similarity, preferred, parent));
    }
    hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.label.cmp(&b.0.label)));
    if let Some(&(first, best, similarity, preferred, parent)) = hits.first() {
        result.similarity = similarity;
        let gap = best - hits.get(1).map_or(0., |s| s.1);
        // 内置模型在多技能目录中优先避免误选，模糊请求交给宿主原生判断。
        if builtin && hits.len() > 1 && (similarity < 0.60 || gap < 0.075) {
            return result;
        }
        // 只有一个可用技能时没有可比较的分差，避免把主题相近误当作任务相同。
        if qwen && hits.len() == 1 && similarity < 0.65 {
            return result;
        }
        let distinct = preferred
            || expanded && similarity >= 0.57
            || best >= CONFIDENT
            || best >= 0.555 && gap >= MIN_GAP;
        // 只在缺少明确意图时补一个可选建议，原有高置信结果与候选上限不变。
        if limit > 0 && allow_rescue {
            if best < 0.60
                && let Some(names) = tentative
                    .as_ref()
                    .and_then(|label| opt.preferences.get(label))
                && let [name] = names.as_slice()
            {
                let mut matches = hits.iter().filter(|hit| named(hit.0, name));
                if let Some(hit) = matches.next()
                    && matches.next().is_none()
                    && hit.2 >= 0.50
                    && best - hit.2 <= 0.08
                {
                    result.similarity = hit.2;
                    result.candidates.push(hit.0.label.clone());
                }
            }
            if result.candidates.is_empty()
                && result.children > 0
                && result.children_ready == result.children
                && !distinct
                && let [_, second, third, ..] = hits.as_slice()
                && corroborated(parent, best_parent, runner_parent, second.1, third.1)
            {
                result.candidates.push(first.label.clone());
            }
        }
        if result.candidates.is_empty()
            && limit > 0
            && distinct
            && !opt.flow.get(&result.intent).is_some_and(|f| {
                f.inherit || f.silent && !preferred && similarity <= result.confidence + 0.05
            })
        {
            result.candidates.push(first.label.clone());
            chosen.push(first.label.clone());
            if !builtin
                && limit > 1
                && let Some(&(other, score, _, _, _)) = hits.get(1)
                && score >= SECOND_MIN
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
    fn near_tie_needs_independent_parent_and_cluster_support() {
        // 同一类文档的分数接近，只有第二至第三名分差大，不能推断用户要操作文档。
        assert!(!corroborated(0.628, 0.628, 0.606, 0.606, 0.568));
        assert!(!corroborated(0.61, 0.61, 0.57, 0.56, 0.48));
        assert!(corroborated(0.61, 0.61, 0.58, 0.60, 0.55));
        assert!(!corroborated(0.60, 0.61, 0.57, 0.60, 0.55));
        assert!(!corroborated(0.61, 0.61, 0.60, 0.60, 0.55));
        assert!(!corroborated(0.61, 0.61, 0.58, 0.60, 0.59));
        assert!(!corroborated(0.59, 0.59, 0.54, 0.55, 0.48));
    }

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

#[test]
fn contrast_requires_relevance_and_separation() {
    assert!(!suppress(0.59, 0.1));
    assert!(!suppress(0.63, 0.52));
    assert!(!suppress(0.8, 0.78));
    assert!(suppress(0.63, 0.4));
    assert!(suppress(0.7, 0.6));
    let pairs: Vec<[&str; 2]> =
        serde_json::from_str(include_str!("../assets/contrast.json")).unwrap();
    assert!(
        !pairs.is_empty()
            && pairs
                .iter()
                .all(|[negative, positive]| negative != positive)
    );
}
