//! 意图、自定义分类和追问共享同一次向量查询。未取得向量的样例没有投票权。
use crate::{
    config::Options,
    embedding::{Vector, dot},
};
use serde::Serialize;
use std::collections::BTreeMap;

pub type Profile = BTreeMap<String, BTreeMap<String, Vec<String>>>;

#[derive(Serialize)]
pub struct Prediction {
    label: String,
    confidence: f32,
}

#[derive(Default)]
pub struct Classification {
    pub intent: String,
    pub tentative: Option<String>,
    pub confidence: f32,
    pub profiles: BTreeMap<String, Prediction>,
    pub referential: bool,
}

enum Target {
    Intent(String),
    Reference(String),
    Profile(String, String),
}

pub struct Samples(Vec<(Target, String)>);

/// 每个标签只取最高相似度。多个近似样例不能把同一标签的权重叠加。
#[derive(Default)]
struct Scores<'a>(BTreeMap<&'a str, f32>);

impl<'a> Scores<'a> {
    fn record(&mut self, label: &'a str, similarity: f32) {
        let best = self.0.entry(label).or_default();
        *best = best.max(similarity);
    }

    fn select(self) -> (Option<&'a str>, f32, Option<&'a str>) {
        let mut ranked: Vec<_> = self.0.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let Some(&(label, best)) = ranked.first() else {
            return (None, 0., None);
        };
        let runner = ranked.get(1).map_or(0., |row| row.1);
        let clear = best >= 0.71 || best >= 0.60 && best - runner >= 0.075;
        // 边缘意图只允许查找已有偏好，不进入阶段、追问或查询扩展。
        let tentative = !clear && best >= 0.65 && best - runner >= 0.05;
        (clear.then_some(label), best, tentative.then_some(label))
    }
}

impl Samples {
    pub fn load(options: &Options) -> Self {
        let mut intents: BTreeMap<String, Vec<String>> = if options.defaults == Some(false) {
            BTreeMap::new()
        } else {
            serde_json::from_str(include_str!("../assets/examples.json"))
                .expect("validated examples")
        };
        for (label, lines) in &options.examples {
            if lines.is_empty() {
                intents.remove(label);
            } else {
                intents
                    .entry(label.clone())
                    .or_default()
                    .extend(lines.clone());
            }
        }
        let mut rows = Vec::new();
        for (label, lines) in intents {
            for text in lines {
                rows.push((Target::Intent(label.clone()), text));
            }
        }
        for (label, flow) in &options.flow {
            for text in &flow.references {
                rows.push((Target::Reference(label.clone()), text.clone()));
            }
        }
        for (axis, labels) in &options.profiles {
            for (label, lines) in labels {
                for text in lines {
                    rows.push((Target::Profile(axis.clone(), label.clone()), text.clone()));
                }
            }
        }
        Self(rows)
    }

    pub fn documents(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(_, text)| text.as_str())
    }

    pub fn classify(&self, query: &[f32], rows: &[Option<Vector>]) -> Classification {
        let mut intents = Scores::default();
        let mut references = Scores::default();
        let mut groups = BTreeMap::<&str, Scores>::new();
        for ((target, _), row) in self.0.iter().zip(rows) {
            let Some(vector) = row else { continue };
            let similarity = dot(query, vector);
            match target {
                Target::Intent(label) => intents.record(label, similarity),
                Target::Reference(label) => references.record(label, similarity),
                Target::Profile(axis, label) => {
                    groups.entry(axis).or_default().record(label, similarity)
                }
            }
        }
        let (intent, confidence, tentative) = intents.select();
        // 承接比普通建议更保守，还须由调用方核实同一会话及已完成回合。
        let referential = intent.is_some_and(|label| {
            references
                .0
                .get(label)
                .is_some_and(|&similarity| similarity >= 0.86)
        });
        let mut profiles = BTreeMap::new();
        for (axis, scores) in groups {
            let (label, confidence, _) = scores.select();
            if let Some(label) = label {
                profiles.insert(
                    axis.to_owned(),
                    Prediction {
                        label: label.to_owned(),
                        confidence,
                    },
                );
            }
        }
        Classification {
            intent: intent.unwrap_or_default().to_owned(),
            tentative: tentative.map(str::to_owned),
            confidence,
            profiles,
            referential,
        }
    }

    // 只用已确信的意图中心修正查询方向。分类组和续问样例不参与修正。
    pub fn expand(&self, query: &mut [f32], rows: &[Option<Vector>], intent: &str) -> bool {
        let mut center = vec![0.; query.len()];
        for ((target, _), row) in self.0.iter().zip(rows) {
            if matches!(target, Target::Intent(label) if label == intent)
                && let Some(vector) = row
            {
                for (sum, value) in center.iter_mut().zip(vector) {
                    *sum += value;
                }
            }
        }
        let norm = dot(&center, &center).sqrt();
        if norm <= f32::EPSILON {
            return false;
        }
        for (value, mean) in center.iter_mut().zip(query.iter()) {
            *value = mean + *value / norm;
        }
        let norm = dot(&center, &center).sqrt();
        if norm <= f32::EPSILON {
            return false;
        }
        for (value, combined) in query.iter_mut().zip(center) {
            *value = combined / norm;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tentative_intent_does_not_authorize_followup() {
        let options: Options = serde_json::from_str(
            r#"{"defaults":false,"examples":{"draft":["a"],"edit":["b"]},"profiles":{"work":{"high":["a"]}}}"#
        ).unwrap();
        let samples = Samples::load(&options);
        let classify = |runner| {
            samples.classify(
                &[1.],
                &[Some(vec![0.66]), Some(vec![runner]), Some(vec![0.66])],
            )
        };
        let weak = classify(0.60);
        assert_eq!(weak.tentative.as_deref(), Some("draft"));
        assert!(weak.intent.is_empty() && !weak.referential);
        assert!(classify(0.62).tentative.is_none());
        let strong = classify(0.52);
        assert_eq!(strong.intent, "draft");
        assert!(strong.tentative.is_none());
    }

    #[test]
    fn samples_are_compared_as_vectors_only() {
        let options: Options = serde_json::from_str(
            r#"{"defaults":false,"examples":{"ship":["same"]},"flow":{"ship":{"references":["same"]}},"profiles":{"work":{"high":["same"]}}}"#
        ).unwrap();
        let samples = Samples::load(&options);
        let along = Some(vec![1., 0.]);
        let away = Some(vec![0., 1.]);
        let query = [1., 0.];
        let empty = samples.classify(&query, &[None, None, None]);
        assert!(empty.intent.is_empty() && !empty.referential && empty.profiles.is_empty());
        let first = samples.classify(&query, &[along.clone(), away.clone(), along.clone()]);
        assert_eq!(first.intent, "ship");
        assert!(!first.referential);
        assert_eq!(first.profiles["work"].label, "high");
        let next = samples.classify(&query, &[along.clone(), along, away]);
        assert!(next.referential && next.profiles.is_empty());
    }
}
