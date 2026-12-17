use super::support::{array_of, require_json, require_text, string_of, suite};
use serde_json::{Map, Value};

const CONTRACT: &str =
    "botui/ui/suite/tests/webtest-integrations-sharepoint-transfer/contract.json";

fn is_control(ch: char) -> bool {
    ch <= '\u{001f}' || ('\u{007f}'..='\u{009f}').contains(&ch)
}

pub(crate) fn safe_id(value: &str) -> String {
    let id = value.trim();
    if id.is_empty() || id.chars().count() > 400 {
        return String::new();
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return String::new();
    }
    if id.chars().any(is_control)
        || id.chars().any(char::is_whitespace)
        || id.chars().any(|ch| matches!(ch, '?' | '#' | '&' | '"' | '\''))
    {
        return String::new();
    }
    let allowed = id.chars().all(|ch| {
        ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                '!' | '-' | '_' | '.' | '=' | '+' | ':' | ',' | '%' | '@' | '~'
            )
    });
    if allowed {
        id.to_string()
    } else {
        String::new()
    }
}

pub(crate) fn safe_key(prefix: &str, relative: &str) -> Result<String, String> {
    if prefix.starts_with('/') || relative.starts_with('/') {
        return Err("absolute_path".to_string());
    }
    if prefix.contains('\\') || relative.contains('\\') {
        return Err("backslash_path".to_string());
    }
    let parts: Vec<&str> = prefix
        .split('/')
        .chain(relative.split('/'))
        .filter(|part| !part.is_empty())
        .collect();
    let mut segments: Vec<String> = Vec::new();
    for part in parts {
        let segment = part.trim();
        if segment.is_empty() {
            return Err("empty_path".to_string());
        }
        if segment.chars().any(is_control) {
            return Err("control_character".to_string());
        }
        if segment == "." || segment == ".." {
            return Err("parent_segment".to_string());
        }
        if segment.chars().count() > 200 {
            return Err("segment_too_long".to_string());
        }
        segments.push(segment.to_string());
    }
    if segments.is_empty() {
        return Err("empty_path".to_string());
    }
    if segments.len() > 40 {
        return Err("too_deep".to_string());
    }
    Ok(segments.join("/"))
}

fn replace_runs<F: Fn(char) -> bool>(value: &str, predicate: F, replacement: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for ch in value.chars() {
        if predicate(ch) {
            if !in_run {
                out.push_str(replacement);
                in_run = true;
            }
        } else {
            out.push(ch);
            in_run = false;
        }
    }
    out
}

pub(crate) fn file_name(value: &str) -> String {
    let trimmed = value.trim();
    let with_spaces = replace_runs(trimmed, is_control, " ");
    let with_dash = replace_runs(&with_spaces, |ch| ch == '/' || ch == '\\', "-");
    let with_hyphens = replace_runs(&with_dash, char::is_whitespace, "-");
    let name = with_hyphens
        .trim_matches(|ch: char| ch == '.' || ch == '-' || ch.is_whitespace())
        .to_string();
    if name.is_empty() {
        return "sharepoint-list.csv".to_string();
    }
    let mut name = if name.to_ascii_lowercase().ends_with(".csv") {
        name
    } else {
        format!("{name}.csv")
    };
    let chars: Vec<char> = name.chars().collect();
    if chars.len() > 200 {
        let head: String = chars[..196].iter().collect();
        let trimmed_head = head.trim_end_matches(|ch: char| ch == '.' || ch == '-' || ch.is_whitespace());
        name = format!("{trimmed_head}.csv");
    }
    name
}

pub(crate) fn conflict(value: Option<&str>) -> &'static str {
    match value {
        Some("overwrite") => "overwrite",
        Some("keep_both") => "keep_both",
        _ => "skip",
    }
}

pub(crate) fn error_message(code: &str) -> &'static str {
    match code {
        "not_connected" => "This workspace has not connected the account.",
        "not_configured" => "This deployment has no OAuth client for this provider.",
        "provider_denied" => "The grant does not cover this item.",
        "invalid_mapping" => "The column mapping does not match this list.",
        "path_refused" => "That destination path is not allowed.",
        "too_large" => "The selection is larger than the transfer limit.",
        "version_conflict" => "The remote item changed since it was read.",
        _ => "The request failed.",
    }
}

#[test]
fn sharepoint_safe_id_matches_the_shared_contract_table() {
    let contract = require_json(CONTRACT);
    let safe = match contract.get("safe_id") {
        Some(value) => value,
        None => {
            assert!(false, "contract safe_id table missing");
            return;
        }
    };
    for entry in array_of(safe, "accepted", "safe_id.accepted") {
        let id = match entry.as_str() {
            Some(text) => text,
            None => {
                assert!(false, "accepted id must be a string");
                continue;
            }
        };
        assert_eq!(safe_id(id), id, "accepted {id:?}");
    }
    for entry in array_of(safe, "refused", "safe_id.refused") {
        let id = match entry.as_str() {
            Some(text) => text,
            None => {
                assert!(false, "refused id must be a string");
                continue;
            }
        };
        assert_eq!(safe_id(id), "", "refused {id:?}");
    }
    let module = suite("integrations/modules/10h_files_sharepoint.js");
    require_text(&module, "var MAX_ID_CHARS = 400;", "id length limit");
    require_text(&module, "var ID_CHARS = /^[A-Za-z0-9!\\-_.=+:,%@~]+$/;", "id charset");
    require_text(&module, "id.indexOf(\"..\") !== -1", "parent markers refused");
    require_text(&module, "CONTROL.test(id) || /\\s/.test(id) || RESERVED.test(id)", "control, space and reserved refused");
}

#[test]
fn sharepoint_safe_destination_key_matches_the_server_table() {
    let contract = require_json(CONTRACT);
    let entries = array_of(&contract, "destination_key", "contract destination_key");
    let mut checked = 0usize;
    for entry in entries {
        let prefix = string_of(entry, "prefix", "destination_key");
        let name = string_of(entry, "name", "destination_key");
        if let Some(expected) = entry.get("key").and_then(Value::as_str) {
            assert_eq!(safe_key(&prefix, &name), Ok(expected.to_string()));
            checked += 1;
        }
        if let Some(expected) = entry.get("error").and_then(Value::as_str) {
            assert_eq!(safe_key(&prefix, &name), Err(expected.to_string()));
            checked += 1;
        }
    }
    assert!(checked >= entries.len(), "every vector was checked");
    let module = suite("integrations/modules/10h_files_sharepoint.js");
    require_text(&module, "var MAX_SEGMENT_CHARS = 200;", "segment limit");
    require_text(&module, "var MAX_KEY_SEGMENTS = 40;", "depth limit");
    for reason in [
        "absolute_path",
        "backslash_path",
        "empty_path",
        "control_character",
        "parent_segment",
        "segment_too_long",
        "too_deep",
    ] {
        require_text(&module, &format!("\"{reason}\""), "typed key refusal");
    }
}

#[test]
fn sharepoint_built_body_is_the_validated_request() {
    let contract = require_json(CONTRACT);
    let request = match contract.get("request") {
        Some(value) => value,
        None => {
            assert!(false, "contract request missing");
            return;
        }
    };
    let site_id = string_of(request, "site_id", "request");
    let list_id = string_of(request, "list_id", "request");
    let list_name = string_of(request, "list_name", "request");
    let bucket = string_of(request, "destination_bucket", "request");
    let prefix = string_of(request, "destination_prefix", "request");
    let expected_key = string_of(request, "expected_key", "request");
    let expected_file = string_of(request, "expected_file_name", "request");
    let columns = array_of(request, "columns", "request");
    assert_eq!(safe_id(&site_id), site_id);
    assert_eq!(safe_id(&list_id), list_id);
    assert_eq!(file_name(&list_name), expected_file);
    let key = match safe_key(&prefix, &file_name(&list_name)) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "contract key refused: {error}");
            String::new()
        }
    };
    assert_eq!(key, expected_key);
    let mut mapping = Vec::new();
    for column in columns {
        let name = match column.as_str() {
            Some(text) => text,
            None => continue,
        };
        let mut entry = Map::new();
        entry.insert("source".into(), Value::String(name.to_string()));
        entry.insert("target".into(), Value::String(name.to_string()));
        mapping.push(Value::Object(entry));
    }
    let mut body = Map::new();
    body.insert("site_id".into(), Value::String(site_id));
    body.insert("list_id".into(), Value::String(list_id));
    body.insert("destination_bucket".into(), Value::String(bucket));
    body.insert("destination_key".into(), Value::String(key));
    body.insert(
        "conflict".into(),
        Value::String(conflict(request.get("conflict").and_then(Value::as_str)).to_string()),
    );
    if !mapping.is_empty() {
        body.insert("mapping".into(), Value::Array(mapping));
    }
    let expected = match request.get("expected_body") {
        Some(value) => value,
        None => {
            assert!(false, "expected_body missing");
            return;
        }
    };
    assert_eq!(Value::Object(body), expected.clone());
    assert_eq!(columns.len(), 2, "provenance counts columns");
    let module = suite("integrations/modules/10j_files_sharepoint_import.js");
    for needle in [
        "site_id: target.siteId,",
        "list_id: target.listId,",
        "destination_bucket: destination.bucket,",
        "destination_key: key.key,",
        "conflict: namespace.filesConflict(files)",
        "source: column.internal, target: column.internal",
        "files.sharepointColumns.length <= 200",
        "columns: files.sharepointColumns.length,",
    ] {
        require_text(&module, needle, "sharepoint job body contract");
    }
    require_text(
        &module,
        "if (files.sharepointColumnsStatus === \"ready\" &&",
        "mapping omitted until columns load",
    );
}

