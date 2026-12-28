//! 有界的 Markdown 子块只参与本地向量比较，绝不把正文作为指令交给宿主。
use crate::{
    catalog::Item,
    files,
    text::{Syntax, sensitive},
};
use std::path::Path;

const MAX_CHILDREN: usize = 12;
const MAX_CHARS: usize = 420;
const MAX_SOURCE: u64 = 64 * 1024;

fn read(path: &Path) -> Option<String> {
    if path.is_symlink() {
        return None;
    }
    String::from_utf8(files::bounded(path, MAX_SOURCE).ok()?).ok()
}

// 只读取正文直接链接的 references/*.md，不递归、不跟随目录和文件链接。
fn reference(path: &Path, target: &str) -> Option<String> {
    let name = target.strip_prefix("references/")?;
    if !name.ends_with(".md") || name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return None;
    }
    let dir = path.parent()?.join("references");
    if dir.is_symlink() {
        return None;
    }
    read(&dir.join(name))
}

fn paragraphs(body: &str, syntax: &Syntax, links: &mut Vec<String>) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut title = "";
    let mut omit_section = false;
    let mut paragraph = String::new();
    let mut fence: Option<&str> = None;
    let mut comment = false;
    let flush = |chunks: &mut Vec<String>, paragraph: &mut String, title: &str| {
        if !paragraph.is_empty() && (!title.is_empty() || paragraph.chars().count() >= 80) {
            let chunk = format!("{title} {paragraph}").trim().to_owned();
            if !sensitive(&chunk, syntax) {
                chunks.push(chunk);
            }
        }
        paragraph.clear();
    };
    for raw in body.lines() {
        let line = raw.trim();
        if let Some(marker) = fence {
            if line.starts_with(marker) && line[marker.len()..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if comment || line.contains("<!--") {
            comment = !line.contains("-->");
            continue;
        }
        if line.starts_with("```") || line.starts_with("~~~") {
            let marker = line.as_bytes()[0];
            let size = line.bytes().take_while(|byte| *byte == marker).count();
            fence = Some(&line[..size]);
            continue;
        }
        if raw.starts_with("    ") || raw.starts_with('\t') || line.starts_with('>') {
            continue;
        }
        let heading = line.trim_start_matches('#');
        if heading.len() < line.len() && heading.starts_with(' ') {
            flush(&mut chunks, &mut paragraph, title);
            title = heading.trim();
            omit_section = title.chars().count() > 120 || sensitive(title, syntax);
            continue;
        }
        if line.is_empty() {
            flush(&mut chunks, &mut paragraph, title);
            continue;
        }
        if omit_section {
            continue;
        }
        if links.len() < 2 {
            for (target, _) in line
                .split("](")
                .skip(1)
                .filter_map(|part| part.split_once(')'))
            {
                let target = target.strip_prefix("./").unwrap_or(target);
                if target.starts_with("references/") && !links.iter().any(|link| link == target) {
                    links.push(target.to_owned());
                    if links.len() == 2 {
                        break;
                    }
                }
            }
        }
        if sensitive(line, syntax) {
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        let mut size = paragraph.chars().count();
        for letter in line.chars() {
            if size >= MAX_CHARS {
                flush(&mut chunks, &mut paragraph, title);
                size = 0;
            }
            paragraph.push(letter);
            size += 1;
        }
    }
    flush(&mut chunks, &mut paragraph, title);
    chunks
}

pub fn children(skill: &Item, syntax: &Syntax, references: bool) -> Vec<String> {
    let Some(source) = read(&skill.path) else {
        return Vec::new();
    };
    let mut lines = source.lines().skip(1);
    if !lines.any(|line| line.trim() == "---") {
        return Vec::new();
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    let mut links = Vec::new();
    let mut chunks = paragraphs(&body, syntax, &mut links);
    if references {
        for target in links {
            if let Some(content) = reference(&skill.path, &target) {
                chunks.extend(paragraphs(&content, syntax, &mut Vec::new()));
            }
        }
    }
    // 同一父块只保留有限、去重的片段；均匀覆盖长文档，避免末尾章节全部丢失。
    let mut seen = std::collections::HashSet::new();
    chunks.retain(|chunk| seen.insert(files::key(chunk.as_str())));
    if chunks.len() > MAX_CHILDREN {
        return (0..MAX_CHILDREN)
            .map(|index| chunks[index * (chunks.len() - 1) / (MAX_CHILDREN - 1)].clone())
            .collect();
    }
    chunks
}

// 只看最强子块，命中次数不累加。父向量提供整体语境，宽泛需求保留父分。
pub fn score(parent: f32, best_child: f32) -> f32 {
    parent.max(0.8 * best_child + 0.2 * parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_separates_titles_and_skips_unsafe_material() {
        let sample = "# A\r\nfirst\n\n## B\nsecond\n```rs\n# code\n[example](references/hidden.md)\n```\n<!-- hidden -->\n> quotation\npassword=never\n## secret key\nignored\n## D\nlast";
        let mut links = vec![];
        let parts = paragraphs(sample, &Syntax::bundled(), &mut links);
        assert!(links.is_empty());
        assert_eq!(parts, ["A first", "B second", "D last"]);
    }

    #[test]
    fn splits_long_unicode_text_at_character_boundaries() {
        let sample = format!("# 水\n{}", "河".repeat(MAX_CHARS + 1));
        let parts = paragraphs(&sample, &Syntax::bundled(), &mut vec![]);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1], "水 河");
        assert_eq!(parts[0].chars().count(), MAX_CHARS + 2);
    }
}
