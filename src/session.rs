//! 只恢复已完成回合中宿主实际投递的阶段提示。历史文本与模型自述没有授权效力。
use crate::catalog;
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn hint(item: &Value, completed: &str) -> Option<String> {
    let meta = &item["internal_chat_message_metadata_passthrough"];
    if item["type"] != "message" || item["role"] != "developer" || meta["turn_id"] != completed {
        return None;
    }
    for (i, part) in item["content"].as_array()?.iter().enumerate() {
        let src = &meta["content_item_metadata"][i]["provenance"];
        if meta["content_item_kinds"][i] != "hooks.additional_context"
            || src["type"] != "harness"
            || src["hook"] != true
            || part["type"] != "input_text"
        {
            continue;
        }
        let line = part["text"].as_str()?.lines().next()?;
        if !line.starts_with("SKILL ROUTE V4:") {
            continue;
        }
        let (_, stage) = line.split_once(" Phase hint=")?;
        let word = stage.split_whitespace().next()?.strip_suffix('.')?;
        if catalog::valid(word) {
            return Some(word.to_owned());
        }
    }
    None
}

pub fn prior(home: &Path, id: &str, path: &Path) -> Option<String> {
    if id.is_empty() || id.len() > 96 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return None;
    }
    let root = home.join("sessions").canonicalize().ok()?;
    let path = path.canonicalize().ok()?;
    let file = path.file_name()?.to_str()?;
    if !path.starts_with(root)
        || !file.starts_with("rollout-")
        || !file.ends_with(&format!("-{id}.jsonl"))
        || !path.is_file()
    {
        return None;
    }
    let mut f = File::open(path).ok()?;
    let before = f.metadata().ok()?;
    let offset = before.len().saturating_sub(1_048_576);
    let mut start = Vec::new();
    if offset > 0 {
        f.by_ref().take(524288).read_to_end(&mut start).ok()?;
    }
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    f.by_ref().take(1_048_576).read_to_end(&mut bytes).ok()?;
    let after = f.metadata().ok()?;
    if after.len() != before.len()
        || before.modified().ok()? != after.modified().ok()?
        || !bytes.ends_with(b"\n")
    {
        return None;
    }
    let header = if offset > 0 { &start } else { &bytes };
    let head: Value = serde_json::from_slice(header.split(|&b| b == b'\n').next()?).ok()?;
    let meta = &head["payload"];
    let first = if meta["forked_from_id"].is_null() {
        0
    } else {
        meta["forked_from_ordinal_exclusive"].as_u64()?
    };
    if head["type"] != "session_meta"
        || head["ordinal"].as_u64()? != first
        || meta["id"] != id
        || !meta["session_id"].is_null() && meta["session_id"] != id
    {
        return None;
    }
    let mut lines = bytes[..bytes.len() - 1].split(|&c| c == b'\n');
    if offset > 0 {
        lines.next()?;
    }
    let mut next = None;
    let mut complete = None;
    let mut phase = None;
    for line in lines.rev() {
        let row: Value = serde_json::from_slice(line).ok()?;
        let ordinal = row["ordinal"].as_u64()?;
        if next.is_some_and(|n| ordinal.checked_add(1) != Some(n)) {
            return None;
        }
        next = Some(ordinal);
        let p = &row["payload"];
        if row["type"] == "compacted"
            || !row["metadata"]["compaction_output"].is_null()
            || p["item"]["type"] == "ContextCompaction"
            || matches!(
                p["type"].as_str(),
                Some("thread_rolled_back" | "turn_aborted" | "context_compacted" | "compaction")
            )
        {
            return None;
        }
        if row["type"] == "event_msg" && p["type"] == "task_complete" {
            if complete.is_some() {
                return None;
            }
            complete = Some(p["turn_id"].as_str()?.to_owned());
            continue;
        }
        let Some(turn) = complete.as_deref() else {
            continue;
        };
        if row["type"] == "event_msg" && p["type"] == "task_started" {
            return if p["turn_id"] == turn { phase } else { None };
        }
        if row["type"] == "response_item"
            && let Some(label) = hint(p, turn)
        {
            if phase.is_some() {
                return None;
            }
            phase = Some(label);
        }
    }
    None
}
