//! Text extraction for workspace page search and snippets (#4790).

use serde_json::Value;

fn collect_strings(value: &Value, key: &str, out: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            let skip = matches!(
                key,
                "id" | "type" | "block_type" | "icon" | "icon_type" | "icon_value"
                    | "language" | "role" | "permission"
            );
            if !skip && !text.trim().is_empty() {
                out.push(text.trim().to_string());
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_strings(item, key, out);
            }
        }
        Value::Object(map) => {
            for (child_key, child) in map {
                collect_strings(child, child_key, out);
            }
        }
        _ => {}
    }
}

/// Flattens user-visible block text into searchable lines.
pub(crate) fn visible_text(content: &Value) -> String {
    let mut parts = Vec::new();
    collect_strings(content, "", &mut parts);
    parts.join(" \u{2022} ")
}

pub(crate) fn matches_query(title: &str, content: &Value, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return false;
    }
    if title.to_lowercase().contains(&needle) {
        return true;
    }
    visible_text(content).to_lowercase().contains(&needle)
}

pub(crate) fn snippet_for(title: &str, content: &Value, query: &str) -> String {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return String::new();
    }
    let text = visible_text(content);
    let lower = text.to_lowercase();
    if let Some(byte_pos) = lower.find(&needle) {
        let char_pos = lower[..byte_pos].chars().count();
        let chars: Vec<char> = text.chars().collect();
        let start = char_pos.saturating_sub(40);
        let end = (char_pos + needle.chars().count() + 80).min(chars.len());
        let mut snippet: String = chars[start..end].iter().collect();
        if start > 0 {
            snippet.insert(0, '…');
        }
        if end < chars.len() {
            snippet.push('…');
        }
        return snippet;
    }
    if title.to_lowercase().contains(&needle) {
        let chars: Vec<char> = text.chars().collect();
        let mut snippet: String = chars.into_iter().take(120).collect();
        if snippet.is_empty() {
            snippet = title.to_string();
        }
        return snippet;
    }
    String::new()
}
