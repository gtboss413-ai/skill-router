//! 按需核验单个会话。读取、脚本返回码和模型决策分开计数，缺证据不推测。
//! 不在热路径中运行，既不写历史，也不触发模型。
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

#[derive(Default)]
struct Turn {
    id: String,
    suggested: BTreeSet<String>,
    reads: BTreeSet<String>,
    successful: BTreeSet<String>,
    failed: BTreeSet<String>,
    calls: HashMap<String, (String, bool)>,
    delivered: bool,
}

fn hint(turn: &mut Turn, payload: &Value) {
    let meta = &payload["internal_chat_message_metadata_passthrough"];
    if payload["role"] != "developer" || meta["turn_id"] != turn.id {
        return;
    }
    let Some(parts) = payload["content"].as_array() else {
        return;
    };
    for (i, p) in parts.iter().enumerate() {
        let src = &meta["content_item_metadata"][i]["provenance"];
        let text = p["text"].as_str().unwrap_or_default();
        if meta["content_item_kinds"][i] != "hooks.additional_context"
            || src["type"] != "harness"
            || !src["hook"].as_bool().unwrap_or(false)
            || p["type"] != "input_text"
            || !text.starts_with("SKILL ROUTE V4:")
        {
            continue;
        }
        turn.delivered = true;
        let line = text.lines().next().unwrap_or_default();
        if let Some(names) = line.strip_prefix("SKILL ROUTE V4: Consider ").or_else(|| {
            line.split_once("Optional (check scope): ")
                .or_else(|| line.split_once("Optional only (verify fit and scope): "))
                .map(|(_, names)| names)
        }) {
            let end = names
                .split_once(". ")
                .map_or(names.trim_end_matches('.'), |(list, _)| list);
            turn.suggested.extend(
                end.split(", ")
                    .filter(|name| crate::catalog::valid(name))
                    .map(String::from),
            );
        }
        if let Some((_, rest)) = line.split_once("Auto-invoke \"")
            && let Some((name, _)) = rest.split_once('"')
            && crate::catalog::valid(name)
        {
            turn.suggested.insert(name.into());
        }
    }
}

fn exit_status(output: &str) -> Option<u32> {
    output.lines().find_map(|line| {
        let lower = line.trim_end().to_ascii_lowercase();
        lower
            .strip_prefix("process exited with code ")
            .or_else(|| lower.strip_prefix("exit code: "))?
            .parse()
            .ok()
    })
}

fn output_text(item: &Value) -> String {
    match &item["output"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn normalized(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) {
        path.replace('\\', "/").into()
    } else {
        path.into()
    }
}

pub fn inspect(
    home: &Path,
    path: &Path,
    items: &[crate::catalog::Item],
) -> Result<Value, Box<dyn std::error::Error>> {
    let path = path.canonicalize()?;
    let root = home.join("sessions").canonicalize()?;
    if !path.starts_with(root) || !path.is_file() {
        return Err("仅支持当前用户的本地会话文件".into());
    }
    let home = crate::config::user_home()?;
    let mut files = HashMap::new();
    for item in items {
        if let Some(file) = item.path.to_str() {
            for key in [item.name.as_str(), item.label.as_str()] {
                files.entry(key).or_insert(file);
            }
        }
    }
    let mut rows = BufReader::new(File::open(&path)?).lines();
    let header: Value = serde_json::from_str(&rows.next().ok_or("空文件")??)?;
    let id = header["payload"]["id"].as_str().ok_or("缺少会话标识")?;
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if header["type"] != "session_meta"
        || id.is_empty()
        || !file.starts_with("rollout-")
        || !file.ends_with(&format!("-{id}.jsonl"))
    {
        return Err("会话标识不匹配".into());
    }
    let mut count = 0;
    let mut reads_without_hint = 0;
    let mut turns = vec![];
    let mut active = None;
    for line in rows {
        let row: Value = serde_json::from_str(&line?)?;
        let p = &row["payload"];
        let kind = p["type"].as_str().unwrap_or_default();
        if row["type"] == "compacted"
            || matches!(
                kind,
                "turn_aborted" | "thread_rolled_back" | "context_compacted" | "compaction"
            )
        {
            active = None;
            continue;
        }
        if row["type"] == "event_msg" && kind == "task_started" {
            active = p["turn_id"].as_str().map(|id| Turn {
                id: id.into(),
                ..Turn::default()
            });
            continue;
        }
        let Some(turn) = active.as_mut() else {
            continue;
        };
        if row["type"] == "event_msg" && kind == "task_complete" {
            if p["turn_id"] == turn.id && (turn.delivered || !turn.reads.is_empty()) {
                if turn.delivered {
                    count += 1;
                } else {
                    reads_without_hint += 1;
                }
                turns.push(
                    json!({"hintDelivered":turn.delivered,"routed":turn.suggested,"full_text_visible":turn.reads,
                    "script_exit_zero":turn.successful,"script_exit_nonzero":turn.failed}),
                );
            }
            active = None;
            continue;
        }
        if row["type"] != "response_item" {
            continue;
        }
        if kind == "message" {
            hint(turn, p);
            continue;
        }
        let Some(call) = p["call_id"].as_str() else {
            continue;
        };
        if matches!(kind, "function_call" | "custom_tool_call") {
            let input = p["arguments"]
                .as_str()
                .or_else(|| p["input"].as_str())
                .unwrap_or_default();
            if input.contains("SKILL.md") || input.contains("/scripts/") {
                turn.calls.insert(
                    call.into(),
                    (
                        input
                            .replace("$HOME", &home.to_string_lossy())
                            .replace("~/", &format!("{}/", home.display())),
                        p["name"] == "exec_command",
                    ),
                );
            }
        } else if matches!(kind, "function_call_output" | "custom_tool_call_output")
            && let Some((command, direct)) = turn.calls.remove(call)
        {
            let output = output_text(p).replace("\r\n", "\n");
            // 原生规则可以独立于 Hook 生效。仅在调用路径和完整输出都吻合时记录读取。
            if command.contains("SKILL.md") {
                // exec_command 的 JSON 参数会转义反斜杠。Windows 允许两种目录分隔符。
                let args = serde_json::from_str::<Value>(&command).ok();
                let cmd = args
                    .as_ref()
                    .and_then(|value| value["cmd"].as_str())
                    .unwrap_or(&command);
                let cmd = normalized(cmd);
                for item in items {
                    let Some(path) = item.path.to_str() else {
                        continue;
                    };
                    if cmd.contains(normalized(path).as_ref())
                        && item.path.ends_with("SKILL.md")
                        && !item.path.is_symlink()
                        && let Ok(bytes) = crate::files::bounded(&item.path, 1024 * 1024)
                        && let Ok(body) = std::str::from_utf8(&bytes)
                        && !body.trim().is_empty()
                        && output.contains(body.replace("\r\n", "\n").trim())
                    {
                        turn.reads.insert(item.label.clone());
                    }
                }
            }
            for skill in &turn.suggested {
                let Some(&file) = files.get(skill.as_str()) else {
                    continue;
                };
                // 仅归属直接、单一脚本调用。组合调用或包装进程的退出码不能证明子命令成功。
                if direct && let Some(dir) = file.strip_suffix("SKILL.md") {
                    let args: Value = serde_json::from_str(&command).unwrap_or_default();
                    let cmd = args["cmd"].as_str().unwrap_or_default();
                    let mut parts = cmd.split_whitespace();
                    let first = parts.next().unwrap_or_default();
                    let executable = if matches!(first, "bash" | "sh" | "python3" | "node") {
                        parts.next().unwrap_or_default()
                    } else {
                        first
                    };
                    if executable
                        .trim_matches(['"', '\''])
                        .starts_with(&format!("{dir}scripts/"))
                        && !cmd.contains([';', '|', '&', '\n', '`', '$', '>', '<'])
                        && !cmd.contains("../")
                        && let Some(code) = exit_status(&output)
                    {
                        if code == 0 {
                            turn.successful.insert(skill.clone());
                        } else {
                            turn.failed.insert(skill.clone());
                        }
                    }
                }
            }
        }
    }
    Ok(
        json!({"completed_with_v4_hint":count,"completed_with_read_without_hint":reads_without_hint,"observations":turns}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_original_and_compact_route_hints() {
        for prefix in [
            "Optional only (verify fit and scope):",
            "Optional (check scope):",
            "Consider",
        ] {
            let mut turn = Turn {
                id: "demo".into(),
                ..Turn::default()
            };
            hint(
                &mut turn,
                &json!({
                    "role":"developer",
                    "content":[{"type":"input_text","text":format!("SKILL ROUTE V4: {prefix} north, south. Phase hint=prepare.")}],
                    "internal_chat_message_metadata_passthrough":{
                        "turn_id":"demo","content_item_kinds":["hooks.additional_context"],
                        "content_item_metadata":[{"provenance":{"type":"harness","hook":true}}]
                    }
                }),
            );
            assert_eq!(
                turn.suggested,
                BTreeSet::from(["north".to_owned(), "south".to_owned()])
            );
        }
    }
}
