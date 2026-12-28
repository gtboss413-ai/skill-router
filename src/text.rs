//! 在任何召回之前划定输入边界。附件、引文和代码只提供结构证据，不参与点名和意图预测。
use crate::catalog::{self, Item};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// 仅描述明确调用语法和保守的限制条件。允许增加本地语言，禁止在项目配置中覆盖。
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Syntax {
    verbs: Vec<String>,
    prefixes: Vec<String>,
    marked_prefixes: Vec<String>,
    deny: Vec<String>,
    read_only: Vec<String>,
    private: Vec<String>,
}
impl Syntax {
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../assets/syntax.json")).expect("checked syntax")
    }
    pub fn extend(&mut self, extra: Self) {
        self.verbs.extend(extra.verbs);
        self.prefixes.extend(extra.prefixes);
        self.marked_prefixes.extend(extra.marked_prefixes);
        self.deny.extend(extra.deny);
        self.read_only.extend(extra.read_only);
        self.private.extend(extra.private);
        for list in [
            &mut self.verbs,
            &mut self.prefixes,
            &mut self.marked_prefixes,
            &mut self.deny,
            &mut self.read_only,
            &mut self.private,
        ] {
            list.retain(|v| !v.trim().is_empty() && v.len() <= 120);
            for v in list.iter_mut() {
                *v = v.to_lowercase();
            }
            list.sort_by_key(|v| std::cmp::Reverse(v.len()));
            list.dedup();
        }
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    pub text: String,
    pub extensions: BTreeSet<String>,
    pub fences: BTreeSet<String>,
    pub material: bool,
    pub private: bool,
    pub read_only: bool,
    pub explicit: Option<String>,
    pub unresolved: bool,
    pub denied: BTreeSet<String>,
}

fn extension(value: &str) -> Option<String> {
    let name = value.trim_matches(|c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c));
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty()
        && (1..=12).contains(&ext.len())
        && ext.starts_with(|c: char| c.is_ascii_alphabetic())
        && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| ext.to_ascii_lowercase())
}

fn files(facts: &mut Facts, text: &str) {
    for word in text.split(|c: char| !c.is_ascii_alphanumeric() && !"._-".contains(c)) {
        if let Some(ext) = extension(word)
            && facts.extensions.len() < 32
        {
            facts.extensions.insert(ext);
        }
    }
}

// 不解析编程语言语义，只识别粘贴代码、引用和转义块的外形。
fn code_line(s: &str) -> bool {
    s.starts_with(['>', '}'])
        || s.starts_with("//")
        || s.starts_with("/*")
        || s.starts_with("&#")
        || s.starts_with("&gt;")
        || s.starts_with("<!--")
        || s.ends_with('\\')
        || s.ends_with(");")
        || s.ends_with("};")
        || s.starts_with("{{")
        || s.starts_with("{\"")
        || s.starts_with("[{")
        || s.ends_with('{')
        || s.ends_with(';') && s.contains(['=', '(', ')'])
        || (s.contains("!(")
            && s.split_once("!(")
                .is_some_and(|(name, _)| name.chars().all(|c| c.is_alphanumeric() || c == '_')))
}

fn quoted(facts: &mut Facts, line: &str) -> String {
    let mut out = String::new();
    let mut input = line.chars().peekable();
    while let Some(c) = input.next() {
        let end = match c {
            '`' | '"' => c,
            '“' => '”',
            '‘' => '’',
            '「' => '」',
            '『' => '』',
            '\'' if !out.ends_with(char::is_alphanumeric) => c,
            _ => {
                out.push(c);
                continue;
            }
        };
        let mut body = String::new();
        for next in input.by_ref() {
            if next == end {
                break;
            }
            body.push(next);
        }
        if c == '`' && !body.contains(char::is_whitespace) {
            files(facts, &body);
        }
        facts.material = true;
        out.push(' ');
    }
    out
}

pub(crate) fn sensitive(text: &str, syntax: &Syntax) -> bool {
    // 安全边界独立于意图模型。疑似密钥、路径、URI、邮箱及长标识不发给向量服务。
    let lower = text.to_ascii_lowercase();
    if lower.contains("://")
        || lower.contains("-----begin")
        || lower.contains('@')
        || lower.contains(":\\")
        || syntax.private.iter().any(|v| lower.contains(v))
    {
        return true;
    }
    for v in lower.split_whitespace() {
        if v.starts_with('/') && v[1..].contains('/')
            || v.matches('/').count() > 1
            || v.starts_with("sk-")
        {
            return true;
        }
        if v.split(|c: char| !c.is_ascii_alphanumeric() && !"_+/=-".contains(c))
            .any(|w| w.len() >= 28)
            || v.split(|c: char| !c.is_ascii_digit()).any(|w| w.len() >= 7)
        {
            return true;
        }
    }
    false
}

// 这是显式命令的语法与否定边界，不是工作流分类器。仅允许目录中已发现的名称。
fn commands(facts: &mut Facts, items: &[Item], syntax: &Syntax) {
    let lower = facts.text.to_lowercase();
    let mut choices = Vec::new();
    for clause in lower.split(['\n', ',', '，', '。', '!', '！', ';', '；']) {
        let clause = clause.trim();
        for (start, _) in clause
            .char_indices()
            .filter(|&(_, c)| c.is_ascii_alphanumeric())
        {
            if start > 0
                && clause[..start].ends_with(|c: char| {
                    c.is_ascii_alphanumeric() || "_-./:".contains(c) && c != '/'
                })
            {
                continue;
            }
            let name = clause[start..]
                .split(|c: char| !c.is_ascii_alphanumeric() && !":_.+-".contains(c))
                .next()
                .unwrap_or_default()
                .trim_end_matches(['.', ':']);
            if !catalog::valid(name) || clause[start + name.len()..].starts_with('/') {
                continue;
            }
            let before = clause[..start].trim_end();
            let marked = before.ends_with(['$', '/']);
            let prefix = if marked {
                before[..before.len() - 1].trim_end()
            } else {
                before
            };
            let mut prev = prefix;
            let mut verb = false;
            for v in &syntax.verbs {
                if let Some(p) = prefix.strip_suffix(v)
                    && (!v.is_ascii() || p.is_empty() || p.ends_with(char::is_whitespace))
                {
                    prev = p.trim_end();
                    verb = true;
                    break;
                }
            }
            let neg = syntax.deny.iter().any(|p| prev.ends_with(p));
            if !neg && !(marked || verb) {
                continue;
            }
            if neg {
                facts.denied.insert(name.to_owned());
                continue;
            }
            if !prev.is_empty()
                && !syntax.prefixes.iter().any(|v| v == prev)
                && !(marked && syntax.marked_prefixes.iter().any(|v| v == prev))
            {
                continue;
            }
            // 先解完整名。短名没有唯一解释时停止，不用相似技能替代被点名的技能。
            let exact = items.iter().find(|s| s.label.eq_ignore_ascii_case(name));
            let mut alias = items.iter().filter(|s| s.name.eq_ignore_ascii_case(name));
            let first = alias.next();
            let resolved = exact.or_else(|| first.filter(|_| alias.next().is_none()));
            if let Some(skill) = resolved {
                choices.push(skill.label.clone());
            } else if marked || first.is_some() {
                facts.unresolved = true;
            }
        }
    }
    facts.explicit = choices
        .into_iter()
        .find(|s| !facts.denied.contains(&s.to_ascii_lowercase()));
}

pub fn parse(prompt: &str, items: &[Item], syntax: &Syntax) -> Facts {
    let mut facts = Facts::default();
    let source = prompt.trim_start();
    let authored = if source.starts_with("# Files mentioned by the user:") {
        facts.material = true;
        source.split_once("## My request:").map_or("", |(_, q)| q)
    } else {
        source
    };
    let mut fence: Option<(char, usize)> = None;
    let mut lines = Vec::new();
    for raw in authored.lines() {
        let s = raw.trim();
        if let Some((marker, width)) = fence {
            if s.chars().take_while(|x| *x == marker).count() >= width
                && s.trim_matches(marker).trim().is_empty()
            {
                fence = None;
            }
            continue;
        }
        if s.starts_with("```") || s.starts_with("~~~") {
            let marker = s.chars().next().unwrap_or_default();
            let len = s.chars().take_while(|x| *x == marker).count();
            fence = Some((marker, len));
            let lang = s[len..].split_whitespace().next().unwrap_or_default();
            if catalog::valid(lang) {
                facts.fences.insert(lang.to_ascii_lowercase());
            }
            facts.material = true;
            continue;
        }
        if code_line(s) || raw.starts_with("    ") || raw.starts_with('\t') {
            facts.material = true;
            continue;
        }
        let plain = quoted(&mut facts, s);
        if !plain.trim().is_empty() {
            files(&mut facts, &plain);
            lines.push(plain);
        }
    }
    let text = lines.join("\n");
    facts.private = sensitive(&text, syntax);
    facts.text = text.trim().chars().take(8192).collect();
    let lower = facts.text.to_ascii_lowercase();
    facts.read_only = syntax.read_only.iter().any(|v| lower.contains(v));
    commands(&mut facts, items, syntax);
    facts
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(text: &str, items: &[Item]) -> Facts {
        super::parse(text, items, &Syntax::bundled())
    }
    #[test]
    fn separates_material() {
        let a = parse(
            "# Files mentioned by the user:\n## $other\n## My request:\n> $other\n```rs\n$other\n```\nexample!(META, \"abc\");\\\n为什么这样？",
            &[],
        );
        assert_eq!(a.text, "为什么这样？");
        assert!(a.fences.contains("rs"));
        assert!(a.material);
        assert!(parse("审阅 `abc.foo`", &[]).extensions.contains("foo"));
        assert!(parse("~\n~~~txt\n$other\n~~~\nsee ‘text’", &[]).material);
    }
    #[test]
    fn privacy_is_conservative() {
        for text in [
            "password=x",
            "http://localhost/a",
            "x@y.com",
            "/test/example/a",
            "aabbccddeeff001122334455668899",
        ] {
            assert!(sensitive(text, &Syntax::bundled()));
        }
    }
}
