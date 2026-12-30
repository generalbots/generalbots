use super::support::{read, require_source, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct SlideItem {
    kind: String,
    layout: String,
    position: Option<i64>,
    title: String,
    body: String,
    operation_id: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct DeltaError {
    code: Option<String>,
    status: u16,
}

#[derive(Clone, Debug, Default)]
struct Batch {
    deck_id: String,
    batch_id: String,
    seq: u32,
    slides_saved: usize,
    failed_items: Vec<SlideItem>,
    last_error: Option<DeltaError>,
    refreshed: bool,
    last_position: Option<i64>,
    cancelled: bool,
    revision: Option<u64>,
    stale_revision: bool,
    halted: bool,
    finalize: bool,
    queue: Vec<SlideItem>,
}

#[derive(Clone, Debug)]
struct Toast {
    message: String,
    kind: String,
}

#[derive(Clone, Debug)]
struct Call {
    url: String,
    body: Value,
}

#[derive(Clone, Debug)]
struct HttpResponse {
    ok: bool,
    status: u16,
    data: Value,
}

enum HandlerResult {
    Ready(HttpResponse),
    Pending,
}

struct PendingCall {
    batch_id: String,
    item: SlideItem,
}

struct SlidesDelta {
    batches: BTreeMap<String, Batch>,
    toasts: Vec<Toast>,
    calls: Vec<Call>,
    refresh_calls: Vec<Option<i64>>,
    live_deck: String,
    pending: Option<PendingCall>,
    minted_deck: String,
}

fn clean(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            let code = ch as u32;
            if (code <= 0x08)
                || code == 0x0b
                || code == 0x0c
                || (0x0e..=0x1f).contains(&code)
                || code == 0x7f
            {
                ' '
            } else {
                ch
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn real_deck(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "current" || trimmed == "new" {
        String::new()
    } else {
        trimmed.to_string()
    }
}

fn resolve_deck(payload: &Value, live_deck: &str, minted: &str) -> String {
    let explicit = payload
        .get("file")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let real = real_deck(explicit);
    if !real.is_empty() {
        return real;
    }
    let active = real_deck(live_deck);
    if !active.is_empty() {
        return active;
    }
    real_deck(minted)
}

fn first_line(text: &str) -> String {
    text.split('\n')
        .next()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect()
}

fn position_of(value: &Value) -> Option<i64> {
    let raw = match value.get("position") {
        Some(v) if !v.is_null() => v,
        _ => match value.get("after") {
            Some(v) if !v.is_null() => v,
            _ => return None,
        },
    };
    match raw {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => {
            if text.is_empty() {
                None
            } else {
                text.trim().parse::<i64>().ok()
            }
        }
        _ => None,
    }
}

fn slide_item(entry: &Value) -> SlideItem {
    match entry {
        Value::Object(map) => {
            let body_raw = map
                .get("body")
                .or_else(|| map.get("text"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let body = clean(body_raw);
            let title = if let Some(value) = map.get("title") {
                clean(value.as_str().unwrap_or(""))
            } else if let Some(value) = map.get("heading") {
                clean(value.as_str().unwrap_or(""))
            } else {
                clean(&first_line(&body))
            };
            let layout = map
                .get("layout")
                .and_then(|value| value.as_str())
                .unwrap_or("title_content")
                .to_string();
            SlideItem {
                kind: "slide".to_string(),
                layout,
                position: position_of(entry),
                title,
                body,
                operation_id: None,
            }
        }
        other => {
            let text = clean(other.as_str().unwrap_or(""));
            SlideItem {
                kind: "slide".to_string(),
                layout: "title_content".to_string(),
                position: None,
                title: first_line(&text),
                body: text,
                operation_id: None,
            }
        }
    }
}

fn item_from_op(op: &Value) -> SlideItem {
    let layout = op
        .get("layout")
        .and_then(|value| value.as_str())
        .unwrap_or("two_column")
        .to_string();
    SlideItem {
        kind: "slide".to_string(),
        layout,
        position: position_of(op),
        title: clean(op.get("title").and_then(|v| v.as_str()).unwrap_or("")),
        body: clean(op.get("body").and_then(|v| v.as_str()).unwrap_or("")),
        operation_id: None,
    }
}

fn split_slides(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::String(text) => {
            let parts: Vec<&str> = text.split("\n\n").filter(|part| !part.trim().is_empty()).collect();
            if parts.is_empty() {
                vec![json!(text)]
            } else {
                parts.into_iter().map(|part| json!(part)).collect()
            }
        }
        other => vec![other.clone()],
    }
}

impl SlidesDelta {
    fn new() -> Self {
        Self {
            batches: BTreeMap::new(),
            toasts: Vec::new(),
            calls: Vec::new(),
            refresh_calls: Vec::new(),
            live_deck: String::new(),
            pending: None,
            minted_deck: "<deck>".to_string(),
        }
    }

    fn reset(&mut self) {
        self.batches.clear();
        self.toasts.clear();
        self.calls.clear();
        self.refresh_calls.clear();
        self.pending = None;
        self.live_deck = "deck-A".to_string();
    }

    fn toast(&mut self, key: &str, kind: &str) {
        self.toasts.push(Toast {
            message: format!("<{key}>"),
            kind: kind.to_string(),
        });
    }

    fn refresh(&mut self, batch_id: &str) {
        let (deck_id, refreshed, last_position) = match self.batches.get(batch_id) {
            Some(batch) => (batch.deck_id.clone(), batch.refreshed, batch.last_position),
            None => return,
        };
        if refreshed || deck_id.is_empty() || self.live_deck != deck_id {
            return;
        }
        if let Some(batch) = self.batches.get_mut(batch_id) {
            batch.refreshed = true;
        }
        self.refresh_calls.push(last_position);
    }

    fn finalize_batch(&mut self, batch_id: &str) {
        let (cancelled, failed, finalize) = match self.batches.get(batch_id) {
            Some(batch) => (
                batch.cancelled,
                batch.failed_items.len(),
                batch.finalize,
            ),
            None => return,
        };
        if cancelled {
            return;
        }
        self.refresh(batch_id);
        if failed > 0 {
            self.toast("slides-insert-status-failed", "error");
        } else if finalize {
            self.toast("slides-deck-generated", "success");
        }
    }

    fn create_batch(&mut self, payload: &Value) -> Batch {
        let deck_id = resolve_deck(payload, &self.live_deck, &self.minted_deck);
        let raw_id = payload
            .get("batch_id")
            .or_else(|| payload.get("id"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let batch_id = {
            let cleaned = clean(raw_id);
            if cleaned.is_empty() {
                format!("delta-0-{}", self.batches.len() + 1)
            } else {
                cleaned
            }
        };
        Batch {
            deck_id,
            batch_id: batch_id.clone(),
            finalize: false,
            ..Batch::default()
        }
    }

    fn enqueue(&mut self, batch_id: &str, item: SlideItem) {
        if let Some(batch) = self.batches.get_mut(batch_id) {
            batch.queue.push(item);
        }
    }

    fn failure_error(&self, response: &HttpResponse) -> DeltaError {
        if !response.ok {
            let code = if response.status == 409 {
                Some("stale_revision".to_string())
            } else {
                None
            };
            return DeltaError {
                code,
                status: response.status,
            };
        }
        let code = response
            .data
            .get("code")
            .and_then(|value| value.as_str())
            .map(|value| value.to_string());
        DeltaError {
            code,
            status: response.status,
        }
    }

    fn note_failure(&mut self, batch_id: &str, item: &SlideItem, error: DeltaError) {
        let stale = error.code.as_deref() == Some("stale_revision");
        if let Some(batch) = self.batches.get_mut(batch_id) {
            batch.failed_items.push(item.clone());
            batch.last_error = Some(error);
            if stale {
                batch.stale_revision = true;
                batch.halted = true;
            }
        }
    }

    fn handle_response(&mut self, batch_id: &str, item: &SlideItem, response: HttpResponse) {
        let succeeded = response.ok && response.data.get("success") != Some(&Value::Bool(false));
        if succeeded {
            let revision = response
                .data
                .get("revision")
                .and_then(|value| value.as_u64());
            if let Some(batch) = self.batches.get_mut(batch_id) {
                if item.kind != "title" {
                    batch.slides_saved += 1;
                    if let Some(rev) = revision {
                        batch.revision = Some(rev);
                    }
                    if let Some(position) = item.position {
                        batch.last_position = Some(position);
                    }
                }
            }
            return;
        }
        let error = self.failure_error(&response);
        self.note_failure(batch_id, item, error);
    }

    fn build_body(&self, batch_id: &str, item: &SlideItem) -> (String, Value) {
        let batch = match self.batches.get(batch_id) {
            Some(batch) => batch,
            None => return (String::new(), Value::Null),
        };
        let op_id = item.operation_id.clone().unwrap_or_default();
        if item.kind == "title" {
            return (
                "/api/slides/rename".to_string(),
                json!({
                    "presentation_id": batch.deck_id,
                    "title": item.title,
                    "batch_id": batch.batch_id,
                    "operation_id": op_id,
                }),
            );
        }
        let layout = if item.layout.is_empty() {
            "two_column"
        } else {
            item.layout.as_str()
        };
        let mut body = json!({
            "presentation_id": batch.deck_id,
            "layout": layout,
            "batch_id": batch.batch_id,
            "operation_id": op_id,
        });
        if let Some(revision) = batch.revision {
            body["revision"] = json!(revision);
        }
        if let Some(position) = item.position {
            body["position"] = json!(position);
        }
        if !item.title.is_empty() {
            body["title"] = json!(item.title);
        }
        if !item.body.is_empty() {
            body["body"] = json!(item.body);
        }
        ("/api/slides/slide/add".to_string(), body)
    }
}

#[path = "docs_real_deck/part2.rs"]
mod part2;

#[path = "docs_real_deck/part3.rs"]
mod part3;
