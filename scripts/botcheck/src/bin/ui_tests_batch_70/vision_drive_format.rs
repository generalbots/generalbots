//! Format, filename and JSON serialization helpers for the Vision -> Drive model.

use super::vision_drive_bytes::checksum;
use serde_json::{json, Value};

use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub created_at: String,
    pub text: String,
    pub sha256: String,
    pub bytes: usize,
    pub filename: String,
    pub markdown: String,
}

impl Record {
    pub fn fixture() -> Self {
        Self {
            id: "run-4003".to_string(),
            kind: "ocr".to_string(),
            status: "completed".to_string(),
            created_at: "2026-12-15T10:00:00Z".to_string(),
            text: String::new(),
            sha256: "a".repeat(64),
            bytes: 4096,
            filename: "scan.png".to_string(),
            markdown: String::new(),
        }
    }

    fn evidence_json(&self) -> Value {
        if self.sha256.is_empty() {
            json!({})
        } else {
            json!({ "sha256": self.sha256, "bytes": self.bytes })
        }
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub ok: bool,
    pub error: String,
    pub text: String,
    pub bytes: Vec<u8>,
    pub checksum: String,
    pub revision: String,
    pub format: String,
    pub file_name: String,
    pub path: String,
    pub folder: String,
    pub source_name: String,
}

pub fn normalize_newlines(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn text_of(record: &Record) -> String {
    normalize_newlines(&record.text)
}

pub fn markdown_of(record: &Record) -> String {
    if !record.markdown.is_empty() {
        normalize_newlines(&record.markdown)
    } else {
        String::new()
    }
}

pub fn reviewed_text(record: &Record, edited: Option<&str>) -> String {
    match edited {
        Some(value) => normalize_newlines(value),
        None => text_of(record),
    }
}

pub fn source_name(record: &Record) -> String {
    if !record.filename.is_empty() {
        record.filename.clone()
    } else if !record.id.is_empty() {
        record.id.clone()
    } else {
        "vision-result".to_string()
    }
}

pub fn safe_base(value: &str) -> String {
    let mut text = value.to_string();
    if let Some(dot) = text.rfind('.') {
        let tail = &text[dot + 1..];
        if !tail.is_empty()
            && tail.len() <= 8
            && tail.chars().all(|ch| ch.is_ascii_alphanumeric())
        {
            text.truncate(dot);
        }
    }
    let mut cleaned = String::new();
    for ch in text.chars() {
        let code = ch as u32;
        if code < 0x20 || code == 0x7f || "\\/:*?\"<>|".contains(ch) {
            cleaned.push('-');
        } else {
            cleaned.push(ch);
        }
    }
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let mut joined = words.join(" ");
    while joined.starts_with(|ch: char| ch.is_whitespace() || ch == '.' || ch == '-') {
        joined.remove(0);
    }
    while joined.ends_with(|ch: char| ch.is_whitespace() || ch == '.' || ch == '-') {
        joined.pop();
    }
    if joined.is_empty() {
        joined = "vision-result".to_string();
    }
    joined.chars().take(120).collect()
}

pub fn with_extension(file_name: &str, extension: &str) -> String {
    format!("{}.{}", safe_base(file_name), extension)
}

pub fn folder_of(path: &str) -> String {
    let value = path.trim_matches('/');
    match value.rfind('/') {
        Some(index) => value[..index].to_string(),
        None => String::new(),
    }
}

pub fn file_name_of(path: &str) -> String {
    let value = path.trim_end_matches('/');
    match value.rfind('/') {
        Some(index) => value[index + 1..].to_string(),
        None => value.to_string(),
    }
}

pub fn join_path(folder: &str, file_name: &str) -> String {
    let dir = folder.trim_matches('/');
    let name = file_name.trim_start_matches('/');
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

pub fn exists_in(existing: &[String], file_name: &str) -> bool {
    let wanted = file_name.to_ascii_lowercase();
    existing
        .iter()
        .any(|entry| entry.to_ascii_lowercase() == wanted)
}

pub fn unique_file_name(
    record: &Record,
    extension: &str,
    existing: &[String],
    preferred: Option<&str>,
) -> String {
    let base = match preferred {
        Some(value) if !value.is_empty() => safe_base(value),
        _ => safe_base(&format!("{} - reviewed", safe_base(&source_name(record)))),
    };
    let candidate = with_extension(&base, extension);
    if !exists_in(existing, &candidate) {
        return candidate;
    }
    for counter in 2..1000 {
        let candidate = with_extension(&format!("{base} ({counter})"), extension);
        if !exists_in(existing, &candidate) {
            return candidate;
        }
    }
    with_extension(&format!("{base} (1000)"), extension)
}

pub fn formats_for(record: &Record) -> Vec<String> {
    let mut formats = Vec::new();
    if !reviewed_text(record, None).trim().is_empty() {
        formats.push("txt".to_string());
        if !markdown_of(record).trim().is_empty() {
            formats.push("md".to_string());
        }
    }
    formats.push("json".to_string());
    formats
}

fn extension_for(format: &str) -> Option<&'static str> {
    match format {
        "txt" => Some("txt"),
        "md" => Some("md"),
        "json" => Some("json"),
        _ => None,
    }
}

fn json_document(record: &Record, reviewed: &str, original: &str, revision: &str) -> String {
    let mut subset = serde_json::Map::new();
    if !record.id.is_empty() {
        subset.insert("id".to_string(), json!(record.id));
    }
    if !record.kind.is_empty() {
        subset.insert("kind".to_string(), json!(record.kind));
    }
    if !record.status.is_empty() {
        subset.insert("status".to_string(), json!(record.status));
    }
    if !record.sha256.is_empty() {
        subset.insert("evidence".to_string(), record.evidence_json());
    }
    if !record.filename.is_empty() {
        subset.insert("parameters".to_string(), json!({ "filename": record.filename }));
    }
    if !record.created_at.is_empty() {
        subset.insert("created_at".to_string(), json!(record.created_at));
    }
    let document = json!({
        "version": 1,
        "run": {
            "id": record.id,
            "kind": record.kind,
            "status": record.status,
            "created_at": if record.created_at.is_empty() { Value::Null } else { json!(record.created_at) }
        },
        "revision": revision,
        "source": { "file_name": source_name(record), "sha256": record.sha256 },
        "result": {
            "reviewed_text": reviewed,
            "original_text": original,
            "original_checksum": checksum(original.as_bytes()),
            "reviewed_checksum": checksum(reviewed.as_bytes())
        },
        "record": Value::Object(subset)
    });
    match serde_json::to_string_pretty(&document) {
        Ok(mut text) => {
            text.push('\n');
            text
        }
        Err(_) => "{\n}\n".to_string(),
    }
}

pub fn serialize(
    record: &Record,
    folder: &str,
    format: Option<&str>,
    reviewed: Option<&str>,
    existing_names: &[String],
    file_name: Option<&str>,
) -> Output {
    let available = formats_for(record);
    let chosen = match format {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => available.first().cloned().unwrap_or_else(|| "json".to_string()),
    };
    let ext = match extension_for(&chosen) {
        Some(value) => value,
        None => {
            return Output {
                ok: false,
                error: "unsupported_format".to_string(),
                text: String::new(),
                bytes: Vec::new(),
                checksum: String::new(),
                revision: String::new(),
                format: chosen,
                file_name: String::new(),
                path: String::new(),
                folder: folder.trim_matches('/').to_string(),
                source_name: source_name(record),
            }
        }
    };
    if !available.iter().any(|item| item == &chosen) {
        return Output {
            ok: false,
            error: "unsupported_format".to_string(),
            text: String::new(),
            bytes: Vec::new(),
            checksum: String::new(),
            revision: String::new(),
            format: chosen,
            file_name: String::new(),
            path: String::new(),
            folder: folder.trim_matches('/').to_string(),
            source_name: source_name(record),
        };
    }
    let reviewed_value = reviewed_text(record, reviewed);
    let original = text_of(record);
    let mut revision = String::new();
    let text = match chosen.as_str() {
        "txt" => {
            if reviewed_value.trim().is_empty() {
                return failed_output(record, &chosen, folder, "empty_text");
            }
            reviewed_value.clone()
        }
        "md" => {
            let markdown = markdown_of(record);
            if markdown.trim().is_empty() {
                return failed_output(record, &chosen, folder, "empty_text");
            }
            markdown
        }
        _ => {
            let seed = format!(
                "{}:{}:{}:{}",
                record.id,
                chosen,
                record.sha256,
                checksum(reviewed_value.as_bytes())
            );
            revision = checksum(seed.as_bytes());
            json_document(record, &reviewed_value, &original, &revision)
        }
    };
    let bytes = text.as_bytes().to_vec();
    let digest = checksum(&bytes);
    if revision.is_empty() {
        revision = digest.clone();
    }
    let cleaned_folder = folder.trim_matches('/').to_string();
    let final_name = match file_name {
        Some(value) if !value.is_empty() => with_extension(value, ext),
        _ => unique_file_name(record, ext, existing_names, None),
    };
    let path = join_path(&cleaned_folder, &final_name);
    Output {
        ok: true,
        error: String::new(),
        text,
        bytes,
        checksum: digest,
        revision,
        format: chosen,
        file_name: final_name,
        path,
        folder: cleaned_folder,
        source_name: source_name(record),
    }
}

fn failed_output(record: &Record, format: &str, folder: &str, error: &str) -> Output {
    Output {
        ok: false,
        error: error.to_string(),
        text: String::new(),
        bytes: Vec::new(),
        checksum: String::new(),
        revision: String::new(),
        format: format.to_string(),
        file_name: String::new(),
        path: String::new(),
        folder: folder.trim_matches('/').to_string(),
        source_name: source_name(record),
    }
}
