//! Pure-Rust mirror of the slides AI delta adapter (13_delta.js).
//! Used by slides_large_delta_vm.rs because Rust tests cannot execute the
//! shipped JavaScript in the Node `vm` fixture.

use regex::Regex;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub body: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub message: String,
    pub kind: String,
}

#[derive(Default)]
pub struct Fixture {
    pub live_deck: String,
    pub get_deck: String,
    pub requests: Vec<Request>,
    pub refresh: Vec<Option<i64>>,
    pub toasts: Vec<Toast>,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            live_deck: "deck-fixture".to_string(),
            get_deck: "deck-fixture".to_string(),
            requests: Vec::new(), refresh: Vec::new(), toasts: Vec::new(),
        }
    }
}

pub struct SimResponse {
    pub ok: bool,
    pub status: u16,
    pub data: Value,
}

pub fn default_response() -> SimResponse {
    SimResponse {
        ok: true,
        status: 200,
        data: json!({ "ok": true }),
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    kind: String,
    layout: String,
    position: Option<i64>,
    title: String,
    body: String,
    operation_id: Option<String>,
}

pub struct Context {
    deck_id: String,
    batch_id: String,
    seq: i64,
    slides_total: i64,
    slides_saved: i64,
    failed: usize,
    last_error: Option<String>,
    refreshed: bool,
    last_position: Option<i64>,
    pub finalize: bool,
}

pub struct Planned {
    pub items: Vec<Item>,
    pub finalize: bool,
}

fn clean_str(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|ch| {
            let code = ch as u32;
            let control = code <= 0x08 || code == 0x0b || code == 0x0c
                || (0x0e..=0x1f).contains(&code) || code == 0x7f;
            if control { ' ' } else { ch }
        })
        .collect();
    cleaned.trim().to_string()
}

fn clean_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => clean_str(text),
        Some(other) => clean_str(&other.to_string()),
    }
}

fn real_deck(value: Option<&str>) -> String {
    let trimmed = value.unwrap_or("").trim();
    if trimmed.is_empty() || trimmed == "current" || trimmed == "new" {
        String::new()
    } else {
        trimmed.to_string()
    }
}

fn resolve_deck(payload: Option<&Value>, fixture: &Fixture) -> String {
    let explicit = real_deck(payload.and_then(|p| p.get("file")).and_then(Value::as_str));
    if !explicit.is_empty() {
        return explicit;
    }
    let active = real_deck(Some(fixture.live_deck.as_str()));
    if !active.is_empty() {
        return active;
    }
    real_deck(Some(fixture.get_deck.as_str()))
}

fn parse_int_prefix(raw: &str) -> Option<i64> {
    let trimmed = raw.trim_start();
    let bytes = trimmed.as_bytes();
    let (sign, start) = match bytes.first() {
        Some(b'-') => (-1i64, 1),
        Some(b'+') => (1, 1),
        _ => (1, 0),
    };
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == start {
        return None;
    }
    trimmed[start..end].parse::<i64>().ok().map(|value| sign * value)
}

fn position_of(op: Option<&Value>) -> Option<i64> {
    let obj = match op {
        Some(Value::Object(map)) => map,
        _ => return None,
    };
    let raw = match obj.get("position") {
        Some(value) if !value.is_null() => Some(value),
        _ => match obj.get("after") {
            Some(value) if !value.is_null() => Some(value),
            _ => None,
        },
    };
    match raw? {
        Value::String(text) if !text.is_empty() => parse_int_prefix(text),
        Value::String(_) => None,
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|value| value as i64)),
        _ => None,
    }
}

fn item_from_op(op: &Value) -> Item {
    let layout = match op.get("layout").and_then(Value::as_str) {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => "two_column".to_string(),
    };
    Item {
        kind: "slide".to_string(),
        layout,
        position: position_of(Some(op)),
        title: clean_value(op.get("title")),
        body: clean_value(op.get("body")),
        operation_id: None,
    }
}

fn first_line(text: &str) -> String {
    text.split('\n')
        .next()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect()
}

fn slide_from_text(text: &str) -> Item {
    let body = clean_str(text);
    Item {
        kind: "slide".to_string(),
        layout: "title_content".to_string(),
        position: None,
        title: first_line(&body),
        body,
        operation_id: None,
    }
}

fn slide_from_entry(entry: &Value) -> Item {
    let object = match entry {
        Value::Object(map) => map,
        _ => return slide_from_text(&clean_value(Some(entry))),
    };
    let body = match object.get("body") {
        Some(value) if !value.is_null() => clean_value(Some(value)),
        _ => clean_value(object.get("text")),
    };
    let heading = match object.get("title") {
        Some(value) if !value.is_null() => clean_value(Some(value)),
        _ => match object.get("heading") {
            Some(value) if !value.is_null() => clean_value(Some(value)),
            _ => String::new(),
        },
    };
    let title = if heading.is_empty() { first_line(&body) } else { heading };
    let layout = match object.get("layout").and_then(Value::as_str) {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => "title_content".to_string(),
    };
    Item {
        kind: "slide".to_string(), layout, position: position_of(Some(entry)),
        title, body, operation_id: None,
    }
}

fn split_slides(value: &Value) -> Vec<Item> {
    if let Value::Array(entries) = value {
        return entries.iter().map(slide_from_entry).collect();
    }
    let text = match value {
        Value::Null => String::new(),
        Value::String(raw) => raw.clone(),
        other => other.to_string(),
    };
    let rx = match Regex::new(r"\n{2,}") { Ok(rx) => rx, Err(_) => return Vec::new() };
    let mut parts: Vec<String> = rx
        .split(&text)
        .filter(|part| !part.trim().is_empty())
        .map(|part| part.to_string())
        .collect();
    if parts.is_empty() { parts.push(text); }
    parts.iter().map(|part| slide_from_text(part)).collect()
}

pub fn plan_apply(payload: &Value) -> Planned {
    let mut items = Vec::new();
    let mut finalize = false;
    let ops = match payload.get("ops").and_then(Value::as_array) {
        Some(ops) => ops,
        None => return Planned { items, finalize },
    };
    for op in ops {
        let kind = op.get("op").and_then(Value::as_str).unwrap_or("");
        if kind == "add_slide" {
            items.push(item_from_op(op));
        } else if kind == "finalize" {
            finalize = true;
        } else if kind == "fill" {
            let field = op.get("field").and_then(Value::as_str).unwrap_or("").to_lowercase();
            let value = op.get("value").unwrap_or(&Value::Null);
            if field.contains("title") {
                items.push(Item {
                    kind: "title".to_string(), layout: "two_column".to_string(),
                    position: None, title: clean_value(Some(value)),
                    body: String::new(), operation_id: None,
                });
            } else if field.contains("body") || field.contains("slide") {
                items.extend(split_slides(value));
            }
        }
    }
    Planned { items, finalize }
}

pub fn create_context(fixture: &Fixture, payload: Option<&Value>, seq: &mut i64) -> Context {
    *seq += 1;
    let deck_id = resolve_deck(payload, fixture);
    let explicit_batch = payload.and_then(|data| {
        let from_batch = clean_value(data.get("batch_id"));
        if !from_batch.is_empty() { return Some(from_batch); }
        let from_id = clean_value(data.get("id"));
        if from_id.is_empty() { None } else { Some(from_id) }
    });
    let batch_id = explicit_batch.unwrap_or_else(|| format!("delta-test-{seq}"));
    Context {
        deck_id, batch_id, seq: 0, slides_total: 0, slides_saved: 0, failed: 0,
        last_error: None, refreshed: false, last_position: None, finalize: false,
    }
}

fn still_on_deck(fixture: &Fixture, deck_id: &str) -> bool {
    !deck_id.is_empty() && real_deck(Some(fixture.live_deck.as_str())) == deck_id
}

fn refresh(fixture: &mut Fixture, ctx: &mut Context) {
    if ctx.refreshed || !still_on_deck(fixture, &ctx.deck_id) {
        return;
    }
    ctx.refreshed = true;
    fixture.refresh.push(ctx.last_position);
}

fn push_toast(fixture: &mut Fixture, message: String, kind: &str) {
    fixture.toasts.push(Toast { message, kind: kind.to_string() });
}

fn post_request(fixture: &mut Fixture, url: &str, body: Value, response: &SimResponse) -> Result<Value, String> {
    fixture.requests.push(Request { url: url.to_string(), method: "POST".to_string(), body });
    let detail = response
        .data
        .get("message")
        .or_else(|| response.data.get("error"))
        .and_then(Value::as_str)
        .map(|text| text.to_string());
    if !response.ok {
        return Err(detail.unwrap_or_else(|| format!("HTTP {}", response.status)));
    }
    if response.data.get("success") == Some(&Value::Bool(false)) {
        return Err(detail.unwrap_or_else(|| "Save refused".to_string()));
    }
    Ok(response.data.clone())
}

fn operation_id(ctx: &mut Context, kind: &str) -> String {
    ctx.seq += 1;
    format!("{}:{}:{}", ctx.batch_id, kind, ctx.seq)
}

fn commit_body(ctx: &Context, item: &Item) -> Value {
    let mut map = Map::new();
    map.insert("presentation_id".to_string(), Value::String(ctx.deck_id.clone()));
    map.insert("layout".to_string(), Value::String(item.layout.clone()));
    map.insert("batch_id".to_string(), Value::String(ctx.batch_id.clone()));
    map.insert(
        "operation_id".to_string(),
        Value::String(item.operation_id.clone().unwrap_or_default()),
    );
    if let Some(position) = item.position {
        map.insert("position".to_string(), json!(position));
    }
    if !item.title.is_empty() {
        map.insert("title".to_string(), Value::String(item.title.clone()));
    }
    if !item.body.is_empty() {
        map.insert("body".to_string(), Value::String(item.body.clone()));
    }
    Value::Object(map)
}

pub fn commit(fixture: &mut Fixture, ctx: &mut Context, mut item: Item, response: &SimResponse) -> Result<Value, String> {
    if item.operation_id.is_none() {
        let kind = if item.kind == "title" { "rename" } else { "insert" };
        let id = operation_id(ctx, kind);
        item.operation_id = Some(id);
        if item.kind != "title" {
            ctx.slides_total += 1;
        }
    }
    if item.kind == "title" {
        let body = json!({
            "presentation_id": ctx.deck_id,
            "title": item.title,
            "batch_id": ctx.batch_id,
            "operation_id": item.operation_id
        });
        return post_request(fixture, "/api/slides/rename", body, response);
    }
    let body = commit_body(ctx, &item);
    let saved = post_request(fixture, "/api/slides/slide/add", body, response)?;
    ctx.slides_saved += 1;
    if let Some(position) = item.position {
        ctx.last_position = Some(position);
    }
    Ok(saved)
}

fn failure_message(ctx: &Context) -> String {
    let label = if ctx.failed == 1 {
        "1 change".to_string()
    } else {
        format!("{} changes", ctx.failed)
    };
    let mut reason = match &ctx.last_error {
        Some(message) if !message.is_empty() => message.clone(),
        _ => String::new(),
    };
    if reason.is_empty() {
        reason = label;
    } else if ctx.slides_total > 1 || ctx.failed > 1 {
        reason = format!("{label} — {reason}");
    }
    format!("Insert failed: {reason}")
}

pub fn finalize(fixture: &mut Fixture, ctx: &mut Context) {
    refresh(fixture, ctx);
    if ctx.failed > 0 {
        let message = failure_message(ctx);
        push_toast(fixture, message, "error");
    } else if ctx.finalize {
        push_toast(
            fixture,
            format!("Generated {} slides.", ctx.slides_saved),
            "success",
        );
    }
}

pub fn add_slide(fixture: &mut Fixture, seq: &mut i64, op: &Value, payload: Option<&Value>, response: &SimResponse) {
    let mut ctx = create_context(fixture, payload, seq);
    if ctx.deck_id.is_empty() {
        push_toast(fixture, "The deck could not be generated.".to_string(), "error");
        return;
    }
    let item = item_from_op(op);
    match commit(fixture, &mut ctx, item, response) {
        Ok(_) => refresh(fixture, &mut ctx),
        Err(error) => {
            ctx.failed += 1;
            ctx.last_error = Some(error);
            let message = failure_message(&ctx);
            push_toast(fixture, message, "error");
        }
    }
}
