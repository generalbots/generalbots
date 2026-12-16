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

    fn process_loop(
        &mut self,
        batch_id: &str,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        loop {
            if self.pending.is_some() {
                return;
            }
            let next = match self.batches.get_mut(batch_id) {
                Some(batch) => {
                    if batch.cancelled || batch.halted {
                        batch.queue.clear();
                        None
                    } else if batch.queue.is_empty() {
                        None
                    } else {
                        Some(batch.queue.remove(0))
                    }
                }
                None => return,
            };
            let mut item = match next {
                Some(item) => item,
                None => {
                    self.finalize_batch(batch_id);
                    return;
                }
            };
            if item.operation_id.is_none() {
                let (batch_name, kind) = match self.batches.get(batch_id) {
                    Some(batch) => (batch.batch_id.clone(), item.kind.clone()),
                    None => return,
                };
                if let Some(batch) = self.batches.get_mut(batch_id) {
                    batch.seq += 1;
                    let suffix = if kind == "title" { "rename" } else { "insert" };
                    item.operation_id = Some(format!("{}:{}:{}", batch_name, suffix, batch.seq));
                }
            }
            let (url, body) = self.build_body(batch_id, &item);
            self.calls.push(Call {
                url: url.clone(),
                body: body.clone(),
            });
            match handler(&url, &body) {
                HandlerResult::Ready(response) => {
                    self.handle_response(batch_id, &item, response);
                }
                HandlerResult::Pending => {
                    self.pending = Some(PendingCall {
                        batch_id: batch_id.to_string(),
                        item,
                    });
                    return;
                }
            }
        }
    }

    fn resolve_pending(
        &mut self,
        response: HttpResponse,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.handle_response(&pending.batch_id, &pending.item, response);
        self.process_loop(&pending.batch_id, handler);
    }

    fn apply(
        &mut self,
        payload: &Value,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) -> String {
        let batch = self.create_batch(payload);
        let batch_id = batch.batch_id.clone();
        let explicit_target = payload
            .get("file")
            .and_then(|value| value.as_str())
            .map(|value| !real_deck(value).is_empty())
            .unwrap_or(false);
        self.batches.insert(batch_id.clone(), batch);
        if !explicit_target || self.batches[&batch_id].deck_id.is_empty() {
            self.toast("slides-deck-error", "error");
            return batch_id;
        }
        let ops = payload
            .get("ops")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        for op in ops {
            if op.is_null() {
                continue;
            }
            match op.get("op").and_then(|value| value.as_str()).unwrap_or("") {
                "add_slide" => {
                    let item = item_from_op(&op);
                    self.enqueue(&batch_id, item);
                }
                "finalize" => {
                    if let Some(batch) = self.batches.get_mut(&batch_id) {
                        batch.finalize = true;
                    }
                }
                "fill" => {
                    let field = op
                        .get("field")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let value = op.get("value").cloned().unwrap_or(Value::Null);
                    if field.contains("title") {
                        let item = SlideItem {
                            kind: "title".to_string(),
                            layout: String::new(),
                            position: None,
                            title: clean(value.as_str().unwrap_or("")),
                            body: String::new(),
                            operation_id: None,
                        };
                        self.enqueue(&batch_id, item);
                    } else if field.contains("body") || field.contains("slide") {
                        for entry in split_slides(&value) {
                            let item = slide_item(&entry);
                            self.enqueue(&batch_id, item);
                        }
                    }
                }
                _ => {}
            }
        }
        self.process_loop(&batch_id, handler);
        batch_id
    }

    fn retry(
        &mut self,
        batch_id: &str,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        match self.batches.get_mut(batch_id) {
            Some(batch) => {
                if batch.cancelled || batch.failed_items.is_empty() {
                    return;
                }
                let items: Vec<SlideItem> = batch.failed_items.drain(..).collect();
                batch.last_error = None;
                batch.refreshed = false;
                for item in &items {
                    batch.queue.push(item.clone());
                }
            }
            None => return,
        }
        self.process_loop(batch_id, handler);
    }

    fn call_bodies(&self, url: &str) -> Vec<Value> {
        self.calls
            .iter()
            .filter(|call| call.url == url)
            .map(|call| call.body.clone())
            .collect()
    }

    fn toasts_of(&self, kind: &str) -> Vec<&Toast> {
        self.toasts
            .iter()
            .filter(|toast| kind.is_empty() || toast.kind == kind)
            .collect()
    }
}

fn ok_response(revision: Option<u64>) -> HttpResponse {
    let mut data = json!({ "success": true });
    if let Some(revision) = revision {
        data["revision"] = json!(revision);
    }
    HttpResponse {
        ok: true,
        status: 200,
        data,
    }
}

fn failed_response(status: u16) -> HttpResponse {
    HttpResponse {
        ok: false,
        status,
        data: json!({ "success": false }),
    }
}

fn ready(response: HttpResponse) -> HandlerResult {
    HandlerResult::Ready(response)
}

#[test]
fn slides_ai_deck_switch_keeps_target_and_content() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut handler = |_url: &str, _body: &Value| HandlerResult::Pending;
    let payload = json!({
        "id": "batch-deck-switch",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": [
                { "title": "Quarterly plan", "body": "Ship the adapter — keep Unicode: ação" },
                { "title": "Risks", "body": "Ordered inserts, not a burst" }
            ]},
            { "op": "finalize" }
        ]
    });
    let batch_id = delta.apply(&payload, &mut handler);
    assert_eq!(batch_id, "batch-deck-switch");
    let calls = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(calls.len(), 1, "the first generated slide was not sent");
    let first = &calls[0];
    let first_operation = first["operation_id"].as_str().unwrap_or("").to_string();
    assert_eq!(first["presentation_id"], "deck-A");
    assert_eq!(first["batch_id"], "batch-deck-switch");
    assert_eq!(first["title"], "Quarterly plan");
    assert_eq!(first["body"], "Ship the adapter — keep Unicode: ação");

    delta.live_deck = "deck-B".to_string();
    delta.resolve_pending(ok_response(None), &mut handler);
    assert_eq!(delta.toasts_of("success").len(), 0);
    assert_eq!(delta.refresh_calls.len(), 0);
    let calls = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(calls.len(), 2);
    let second = &calls[1];
    assert_eq!(second["presentation_id"], "deck-A");
    assert_eq!(second["title"], "Risks");
    assert_eq!(second["body"], "Ordered inserts, not a burst");
    assert_ne!(second["operation_id"], json!(first_operation));
    delta.resolve_pending(ok_response(None), &mut handler);
    assert_eq!(delta.call_bodies("/api/slides/slide/add").len(), 2);
    assert_eq!(delta.toasts_of("success").len(), 1);
    assert_eq!(delta.toasts_of("error").len(), 0);
    assert_eq!(delta.refresh_calls.len(), 0);
}

#[test]
fn slides_ai_failed_insert_blocks_success_and_retry_writes_only_that_slide() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let generated: Vec<Value> = (0..100)
        .map(|i| json!({ "title": format!("Heading {}", i + 1), "body": format!("Body {}", i + 1) }))
        .collect();
    let mut inserts = 0usize;
    let mut handler = |url: &str, _body: &Value| {
        if url == "/api/slides/slide/add" {
            inserts += 1;
            if inserts == 37 {
                return ready(failed_response(500));
            }
        }
        ready(ok_response(None))
    };
    let payload = json!({
        "id": "batch-failed-insert",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 100);
    for (index, body) in bodies.iter().enumerate() {
        assert_eq!(body["presentation_id"], "deck-A");
        assert_eq!(body["title"], json!(format!("Heading {}", index + 1)));
        assert_eq!(body["body"], json!(format!("Body {}", index + 1)));
    }
    assert_eq!(delta.toasts_of("success").len(), 0);
    assert_eq!(delta.toasts_of("error").len(), 1);
    assert_eq!(delta.refresh_calls.len(), 1);

    let mut ok_handler = |_url: &str, _body: &Value| ready(ok_response(None));
    delta.retry("batch-failed-insert", &mut ok_handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 101);
    assert_eq!(bodies[100]["title"], "Heading 37");
    assert_eq!(bodies[100]["body"], "Body 37");
    assert_eq!(bodies[100]["operation_id"], bodies[36]["operation_id"]);
    assert_eq!(bodies[100]["presentation_id"], "deck-A");
    assert_eq!(delta.refresh_calls.len(), 2);
    let successes = delta.toasts_of("success");
    assert_eq!(successes.len(), 1);
    assert_eq!(successes[0].kind, "success");
    assert_eq!(delta.toasts_of("error").len(), 1);
}

#[test]
fn slides_ai_explicit_target_deck_and_revision_contract() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-B".to_string();
    let mut handler = |_url: &str, _body: &Value| ready(ok_response(None));
    let payload = json!({
        "id": "batch-other-deck",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "title", "value": "Generated title" },
            { "op": "fill", "field": "body", "value": "Only body" },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut handler);
    let renames = delta.call_bodies("/api/slides/rename");
    assert_eq!(renames.len(), 1);
    assert_eq!(renames[0]["presentation_id"], "deck-A");
    assert_eq!(renames[0]["title"], "Generated title");
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["presentation_id"], "deck-A");
    assert_eq!(bodies[0]["title"], "Only body");
    assert_eq!(bodies[0]["body"], "Only body");
    assert_eq!(delta.refresh_calls.len(), 0);
    assert_eq!(delta.toasts_of("success").len(), 1);

    // Every insert carries the last acknowledged deck revision.
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut revision = 1000u64;
    let mut revision_handler = |_url: &str, _body: &Value| {
        revision += 1;
        ready(ok_response(Some(revision)))
    };
    let generated = json!([
        { "title": "First", "body": "One" },
        { "title": "Second", "body": "Two" },
        { "title": "Third", "body": "Three" }
    ]);
    let payload = json!({
        "id": "batch-revision",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut revision_handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 3);
    assert!(bodies[0].get("revision").is_none());
    assert_eq!(bodies[1]["revision"], 1001);
    assert_eq!(bodies[2]["revision"], 1002);
    assert_ne!(bodies[2]["operation_id"], bodies[1]["operation_id"]);
    assert_eq!(delta.toasts_of("success").len(), 1);

    // A stale revision stops the queue and reports one clear error.
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut inserts = 0usize;
    let mut stale_handler = |_url: &str, _body: &Value| {
        inserts += 1;
        if inserts == 1 {
            return ready(ok_response(Some(2000)));
        }
        ready(HttpResponse {
            ok: false,
            status: 409,
            data: json!({
                "success": false,
                "error": "stale revision: the deck changed after this operation was created",
                "message": "The deck changed after this generation started.",
                "code": "stale_revision",
                "revision": 2000,
                "current_revision": 2005
            }),
        })
    };
    let generated: Vec<Value> = (0..5)
        .map(|i| json!({ "title": format!("Stale {i}"), "body": format!("Body {i}") }))
        .collect();
    let payload = json!({
        "id": "batch-stale",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut stale_handler);
    drop(stale_handler);
    assert_eq!(inserts, 2, "a stale refusal must stop the queue");
    let batch = match delta.batches.get("batch-stale") {
        Some(batch) => batch,
        None => {
            assert!(false, "stale batch missing");
            return;
        }
    };
    assert!(batch.stale_revision);
    assert_eq!(
        batch.last_error.as_ref().and_then(|e| e.code.as_deref()),
        Some("stale_revision")
    );
    assert_eq!(batch.last_error.as_ref().map(|e| e.status), Some(409));
    assert_eq!(batch.failed_items.len(), 1);
    assert_eq!(batch.failed_items[0].title, "Stale 1");
    assert_eq!(batch.slides_saved, 1);
    assert_eq!(delta.toasts_of("success").len(), 0);
    let errors = delta.toasts_of("error");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("slides-insert-status-failed"));
}

#[test]
fn slides_ai_insert_route_and_service_contract_static() {
    let request = read("botserver/crates/botslides/src/types/requests.rs");
    require_source(
        &request,
        &[
            "pub title: Option<String>",
            "pub body: Option<String>",
            "pub batch_id: Option<String>",
            "pub operation_id: Option<String>",
            "pub revision: Option<u64>",
            "pub struct AddSlideResponse",
            "pub replayed: bool",
        ],
        "AddSlideRequest/AddSlideResponse",
    );
    let handler = read("botserver/crates/botslides/src/handlers/slides/slide_ops.rs");
    require_source(
        &handler,
        &[
            "fn revision_of",
            "fn advance_revision",
            "replayed: true",
            "StatusCode::CONFLICT",
            "\"code\": \"stale_revision\"",
            "presentation.slides.iter().any(|slide| &slide.id == id)",
        ],
        "add-slide handler contract",
    );
    let source = suite("slides/modules/13_delta.js");
    require_source(
        &source,
        &[
            "payload.file",
            "body.title",
            "body.body",
            "failedItems",
            "batch_id",
            "operation_id",
            "body.revision = ctx.revision",
            "ctx.revision = saved.revision",
            "error.code === \"stale_revision\"",
        ],
        "delta adapter contract",
    );
}
