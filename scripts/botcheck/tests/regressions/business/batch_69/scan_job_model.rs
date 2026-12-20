use super::support::matches;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const STORAGE_KEY: &str = "gbVisionScanJob";
pub const INTENT_TTL_MS: i64 = 15 * 60 * 1000;
pub const POLL_DELAYS: [u64; 5] = [600, 1200, 2000, 3200, 4000];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub page: i64,
    pub status: String,
    pub blocks: i64,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outputs {
    pub text: String,
    pub markdown: String,
    pub json: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedJob {
    pub id: String,
    pub document_id: String,
    pub file_name: String,
    pub status: String,
    pub page_count: i64,
    pub pages: Vec<Page>,
    pub failed_pages: i64,
    pub failed_page_numbers: Vec<i64>,
    pub error: String,
    pub created_at: String,
    pub updated_at: String,
    pub outputs: Outputs,
    pub available_outputs: Vec<String>,
    pub complete: bool,
    pub partial: bool,
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub ok: bool,
    pub status: u16,
    pub data: Value,
}

pub fn reply(status: u16, data: Value) -> Reply {
    Reply {
        ok: (200..300).contains(&status),
        status,
        data,
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemStorage {
    values: BTreeMap<String, String>,
}

impl MemStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_record(record: Option<Value>) -> Self {
        let mut storage = Self::new();
        if let Some(value) = record {
            if let Ok(text) = serde_json::to_string(&value) {
                storage.set(STORAGE_KEY, &text);
            }
        }
        storage
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.values.get(key).cloned()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), value.to_string());
    }

    pub fn remove(&mut self, key: &str) {
        self.values.remove(key);
    }

    pub fn raw(&self, key: &str) -> Option<Value> {
        let raw = self.get(key)?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(value) => Some(value),
            Err(_) => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Timer {
    next: u64,
    handles: BTreeMap<u64, u64>,
}

impl Timer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pending(&self) -> usize {
        self.handles.len()
    }

    fn set(&mut self, delay: u64) -> u64 {
        self.next += 1;
        self.handles.insert(self.next, delay);
        self.next
    }

    fn clear(&mut self, id: u64) {
        self.handles.remove(&id);
    }
}

fn lower(value: &str) -> String {
    value.to_lowercase()
}

pub fn is_terminal(status: &str) -> bool {
    let value = lower(status);
    value == "completed" || value == "failed"
}

pub fn is_valid_job_id(value: &str) -> bool {
    matches(
        value.trim(),
        r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$",
    )
}

pub fn summary_status(job: &NormalizedJob) -> String {
    let status = lower(&job.status);
    if status == "completed" && job.failed_pages > 0 {
        return "completed_with_failures".to_string();
    }
    match status.as_str() {
        "failed" | "completed" | "running" | "queued" | "expired" | "read_failed" => status,
        _ => "unknown".to_string(),
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn truthy_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::String(text)) if text.is_empty() => String::new(),
        Some(other) => value_to_string(other),
    }
}

fn number_f64(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    match value {
        Value::Number(n) => n.as_f64().filter(|n| n.is_finite()),
        Value::String(text) => match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Some(number),
            _ => None,
        },
        _ => None,
    }
}

fn output_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => {
            if text.trim().is_empty() {
                String::new()
            } else {
                text.clone()
            }
        }
        Some(other) => match serde_json::to_string_pretty(other) {
            Ok(text) => text,
            Err(_) => String::new(),
        },
    }
}

fn page_record(raw: &Value) -> Page {
    let page_value = number_f64(raw.get("page"));
    let page = match page_value {
        Some(value) if value > 0.0 => value as i64,
        _ => 0,
    };
    let status = match raw.get("status").and_then(|v| v.as_str()) {
        Some(text) if !text.is_empty() => lower(text),
        _ => "unknown".to_string(),
    };
    let blocks = match number_f64(raw.get("blocks")) {
        Some(value) => value as i64,
        None => 0,
    };
    Page {
        page,
        status,
        blocks,
        error: truthy_string(raw.get("error")),
    }
}

pub fn normalize_job(raw: &Value) -> NormalizedJob {
    let source = raw;
    let mut pages: Vec<Page> = match source.get("pages").and_then(|v| v.as_array()) {
        Some(items) => items.iter().map(page_record).filter(|page| page.page > 0).collect(),
        None => Vec::new(),
    };
    pages.sort_by_key(|page| page.page);
    let failed: Vec<Page> = pages
        .iter()
        .filter(|page| page.status == "failed")
        .cloned()
        .collect();
    let summarised = match number_f64(source.get("failed_pages")) {
        Some(value) if value > 0.0 => value as i64,
        _ => 0,
    };
    let failed_pages = if !failed.is_empty() {
        failed.len() as i64
    } else {
        summarised
    };
    let outputs_raw = match source.get("outputs") {
        Some(value) if value.is_object() => value,
        _ => &Value::Null,
    };
    let outputs = Outputs {
        text: output_text(outputs_raw.get("searchable_text")),
        markdown: output_text(outputs_raw.get("markdown")),
        json: output_text(outputs_raw.get("json")),
    };
    let status = match source.get("status").and_then(|v| v.as_str()) {
        Some(text) if !text.is_empty() => lower(text),
        _ => "unknown".to_string(),
    };
    let page_count_value = match number_f64(source.get("page_count")) {
        Some(value) => value as i64,
        None => 0,
    };
    let page_count = if page_count_value != 0 {
        page_count_value
    } else {
        pages.len() as i64
    };
    let available_outputs: Vec<String> = [
        ("text", outputs.text.as_str()),
        ("markdown", outputs.markdown.as_str()),
        ("json", outputs.json.as_str()),
    ]
    .iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, _)| (*name).to_string())
    .collect();
    let complete = status == "completed" && failed_pages == 0;
    let partial = status == "completed" && failed_pages > 0;
    NormalizedJob {
        id: truthy_string(source.get("id")),
        document_id: truthy_string(source.get("document_id")),
        file_name: truthy_string(source.get("file_name")),
        status,
        page_count,
        pages,
        failed_pages,
        failed_page_numbers: failed.iter().map(|page| page.page).collect(),
        error: truthy_string(source.get("error")),
        created_at: truthy_string(source.get("created_at")),
        updated_at: truthy_string(source.get("updated_at")),
        outputs,
        available_outputs,
        complete,
        partial,
    }
}

pub fn progress(job: &NormalizedJob) -> (i64, i64) {
    let reported = job.pages.len() as i64;
    (reported, std::cmp::max(job.page_count, reported))
}

pub struct Controller<F: FnMut(&str, &str) -> Reply> {
    request: F,
    pub storage: MemStorage,
    pub timer: Timer,
    pub hidden: bool,
    now: i64,
    random: f64,
    pub generation: u64,
    pub active_job_id: String,
    pub job: Option<NormalizedJob>,
    pub record: Option<Value>,
    pub entries: Vec<NormalizedJob>,
    pub entries_status: String,
    pub status: String,
    pub error: String,
    pub submitted_at: i64,
    poll_handle: Option<u64>,
    poll_attempt: usize,
    pending_submit: bool,
    pending_submit_response: Option<Reply>,
    pub hold_pending: bool,
}

impl<F: FnMut(&str, &str) -> Reply> Controller<F> {
    pub fn create(
        storage: MemStorage,
        timer: Timer,
        request: F,
        now: i64,
        random: f64,
        hidden: bool,
    ) -> Self {
        let record = match storage.raw(STORAGE_KEY) {
            Some(value) if value.is_object() => Some(value),
            _ => None,
        };
        Self {
            request,
            storage,
            timer,
            hidden,
            now,
            random,
            generation: 0,
            active_job_id: String::new(),
            job: None,
            record,
            entries: Vec::new(),
            entries_status: "idle".to_string(),
            status: "idle".to_string(),
            error: String::new(),
            submitted_at: 0,
            poll_handle: None,
            poll_attempt: 0,
            pending_submit: false,
            pending_submit_response: None,
            hold_pending: false,
        }
    }

    fn read_record(&self) -> Option<Value> {
        match self.storage.raw(STORAGE_KEY) {
            Some(value) if value.is_object() => Some(value),
            _ => None,
        }
    }

    fn write_record(&mut self, record: &Value) {
        match serde_json::to_string(record) {
            Ok(text) => self.storage.set(STORAGE_KEY, &text),
            Err(_) => {}
        }
    }

    fn clear_record(&mut self) {
        self.storage.remove(STORAGE_KEY);
    }

    fn new_document_id(&self) -> String {
        let mut hex = String::new();
        for _ in 0..32 {
            let digit = (self.random * 16.0).floor() as i32;
            hex.push(char::from_digit(digit.rem_euclid(16) as u32, 16).unwrap_or('0'));
        }
        format!("scan-{hex}")
    }

    fn stop_polling(&mut self) {
        if let Some(handle) = self.poll_handle.take() {
            self.timer.clear(handle);
        }
    }

    fn schedule_poll(&mut self) {
        self.stop_polling();
        if self.active_job_id.is_empty() || is_terminal(&self.status) || self.hidden {
            return;
        }
        if self.status == "expired" || self.status == "read_failed" {
            return;
        }
        let index = std::cmp::min(self.poll_attempt, POLL_DELAYS.len() - 1);
        let delay = POLL_DELAYS[index];
        self.poll_attempt += 1;
        self.poll_handle = Some(self.timer.set(delay));
    }

}

#[path = "scan_job_model_part2.rs"]
mod scan_job_model_part2;
