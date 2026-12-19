use super::model::split_top_level;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct GuardEntry {
    pub base_version: Option<i64>,
    pub base_content: String,
}

#[derive(Clone, Debug)]
pub struct RecoverOutcome {
    pub body: String,
    pub expected_version: i64,
    pub merged: bool,
    pub reloaded: bool,
    pub conflicts: usize,
}

fn conflict_block(local: &str, remote: &str, id: usize) -> String {
    format!(
        "<div data-gb-conflict=\"both\" data-gb-conflict-id=\"cf-{id}\">\
         <div data-gb-conflict-side=\"local\">{local}</div>\
         <div data-gb-conflict-side=\"remote\">{remote}</div></div>"
    )
}

pub fn merge_blocks(base_html: &str, local_html: &str, remote_html: &str) -> (String, usize) {
    if local_html == remote_html {
        return (local_html.to_string(), 0);
    }
    if base_html == local_html {
        return (remote_html.to_string(), 0);
    }
    if base_html == remote_html {
        return (local_html.to_string(), 0);
    }
    let base = split_top_level(base_html);
    let local = split_top_level(local_html);
    let remote = split_top_level(remote_html);
    let mut out = Vec::new();
    let mut conflicts = 0usize;
    let total = local.len().max(remote.len()).max(base.len());
    for index in 0..total {
        let base_item = base.get(index).cloned().unwrap_or_default();
        let left = local.get(index).cloned().unwrap_or_default();
        let right = remote.get(index).cloned().unwrap_or_default();
        if left == right {
            out.push(left);
        } else if left == base_item {
            out.push(right);
        } else if right == base_item {
            out.push(left);
        } else {
            conflicts += 1;
            out.push(conflict_block(&left, &right, conflicts));
        }
    }
    (out.join(""), conflicts)
}

fn sanitize(html: &str) -> String {
    html.to_string()
}

fn use_remote(
    entry: &mut GuardEntry,
    local_body: &str,
    remote_content: &str,
    remote_version: i64,
) -> (String, usize) {
    let base = if entry.base_content.is_empty() {
        remote_content.to_string()
    } else {
        entry.base_content.clone()
    };
    let (html, conflicts) = merge_blocks(&base, local_body, remote_content);
    entry.base_version = Some(remote_version);
    entry.base_content = remote_content.to_string();
    (html, conflicts)
}

pub fn recover(
    entry: &mut GuardEntry,
    local_body: &str,
    refusal: &Value,
    load: &mut dyn FnMut(&str) -> Option<Value>,
) -> RecoverOutcome {
    let current_version = refusal.get("current_version").and_then(Value::as_i64);
    let current_content = refusal
        .get("current_content")
        .and_then(Value::as_str)
        .map(str::to_string);
    if let Some(content) = current_content {
        let remote = sanitize(&content);
        let version = current_version.unwrap_or(0);
        let (body, conflicts) = use_remote(entry, local_body, &remote, version);
        return RecoverOutcome {
            body,
            expected_version: version,
            merged: true,
            reloaded: false,
            conflicts,
        };
    }
    let doc = match load("doc-3710") {
        Some(value) => value,
        None => {
            return RecoverOutcome {
                body: local_body.to_string(),
                expected_version: entry.base_version.unwrap_or(0),
                merged: false,
                reloaded: true,
                conflicts: 0,
            }
        }
    };
    let remote_content = doc
        .get("content")
        .and_then(Value::as_str)
        .map(sanitize)
        .unwrap_or_default();
    let remote_version = current_version
        .or_else(|| doc.get("version").and_then(Value::as_i64))
        .unwrap_or(0);
    let (body, conflicts) = use_remote(entry, local_body, &remote_content, remote_version);
    RecoverOutcome {
        body,
        expected_version: remote_version,
        merged: true,
        reloaded: true,
        conflicts,
    }
}
