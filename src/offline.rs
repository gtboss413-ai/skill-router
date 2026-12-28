//! 内置多语言静态向量。模型布局由 tools/pack_model.py 固定，直接读取只读段。
use crate::{
    config::Provider,
    embedding::{Vector, dot},
};

const DATA: &[u8] = include_bytes!("../assets/potion.bin");
const WORDS: usize = 500_351;
const STRINGS: usize = (2 * WORDS + 1) * 4;
const DIM: usize = 256;
pub const ENDPOINT: &str = "builtin:potion";

pub fn provider() -> Provider {
    Provider {
        endpoint: ENDPOINT.into(),
        model: "potion-multilingual-128M-q4".into(),
        revision: Some("2b825cb613fe92a9-v1".into()),
        dimensions: Some(DIM),
    }
}

fn word(i: usize) -> [u8; 4] {
    DATA[i..i + 4].try_into().unwrap()
}

fn offset(i: usize) -> usize {
    STRINGS + u32::from_le_bytes(word(i * 4)) as usize
}

fn piece(i: usize) -> &'static [u8] {
    &DATA[offset(i)..offset(i + 1)]
}

// Unigram 动态规划。保留整句最可能的切分，未知字符不贡献向量。
fn segment(text: &str) -> Vec<usize> {
    let mut path = vec![(f32::NEG_INFINITY, 0, None); text.len() + 1];
    path[0].0 = 0.;
    for (start, ch) in text.char_indices() {
        let next = start + ch.len_utf8();
        let mut single = false;
        let mut first = 0;
        let prev = path[start].0;
        for (end, state) in path.iter_mut().enumerate().skip(start + 1) {
            let prefix = &text.as_bytes()[start..end];
            let mut last = WORDS;
            while first < last {
                let mid = (first + last) / 2;
                if piece(mid) < prefix {
                    first = mid + 1
                } else {
                    last = mid
                }
            }
            if first == WORDS || !piece(first).starts_with(prefix) {
                break;
            }
            if piece(first) == prefix {
                single |= end == next;
                let score = prev + f32::from_le_bytes(word((WORDS + 1 + first) * 4));
                if score > state.0 {
                    *state = (score, start, Some(first));
                }
            }
        }
        if !single && prev - 30. > path[next].0 {
            path[next] = (prev - 30., start, None);
        }
    }
    let mut ids = Vec::new();
    let mut end = text.len();
    while end > 0 {
        let (_, start, id) = path[end];
        ids.extend(id);
        end = start;
    }
    ids
}

pub fn encode(input: &str) -> Option<Vector> {
    // 轻量空白和标点归一化，不依赖系统语言、外部分词服务或任务词典。
    let mut text = String::new();
    let mut space = true;
    for ch in input.chars() {
        if ch.is_whitespace() {
            space = true;
            continue;
        }
        let punctuation = ch.is_ascii_punctuation();
        if space || punctuation {
            text.push('▁');
        }
        text.push(ch);
        space = punctuation;
    }
    let mut out = vec![0.; DIM];
    for id in segment(&text) {
        let at = offset(WORDS) + id * (4 + DIM / 2);
        let scale = f32::from_le_bytes(word(at));
        for (pair, &byte) in out.as_chunks_mut::<2>().0.iter_mut().zip(&DATA[at + 4..]) {
            pair[0] += ((byte & 15) as f32 - 8.) * scale;
            pair[1] += ((byte >> 4) as f32 - 8.) * scale;
        }
    }
    let norm = dot(&out, &out).sqrt();
    if norm <= 0. || !norm.is_finite() {
        return None;
    }
    for x in &mut out {
        *x /= norm;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multilingual_vectors() {
        assert_eq!(offset(WORDS) + WORDS * (4 + DIM / 2), DATA.len());
        assert_eq!(encode(" \n"), None);
        let notes = encode("会议纪要和行动计划").unwrap();
        assert!((dot(&notes, &notes) - 1.).abs() < 0.0001);
        assert!(
            dot(&notes, &encode("meeting minutes and action items").unwrap())
                > dot(&notes, &encode("bake a chocolate cake").unwrap())
        );
    }
}
