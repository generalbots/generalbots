use super::support::substitute;
use regex::Regex;
use serde_json::Value;

pub const PREFIX: &str = "docs-large:";
pub const VERSION: i64 = 1;
pub const SIZES_MB: &[i64] = &[5, 10, 20];
pub const DEFAULT_THRESHOLD_MB: f64 = 10.0;
pub const CEILING_BYTES: i64 = 2 * 1024 * 1024;
pub const OP_OVERHEAD: i64 = 48;
pub const NOMINAL_BLOCK_BYTES: i64 = 1024;
pub const ROW_HEIGHT: f64 = 28.0;
pub const OVERSCAN: f64 = 4.0;
pub const VIEWPORT_ROWS: i64 = 6;
pub const LOCAL_NOTE: &str = "Local only — preview, not the server load path";
pub const DEFERRED_NOTE: &str = "Deferred: streaming import, server body limits, gzip/brotli transport, server ETag/If-Match enforcement, async export and measured baseline.";
pub const BASELINE_LOCAL: &str =
    "LOCAL ESTIMATE — not measured browser/server numbers";

#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    pub block_id: String,
    pub bytes: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub version: i64,
    pub size_mb: i64,
    pub mode: String,
    pub etag: String,
    pub etag_sent: String,
    pub queue: Vec<Op>,
    pub editing_enabled: bool,
    pub full_bytes: i64,
}

pub fn default_state() -> State {
    State {
        version: VERSION,
        size_mb: SIZES_MB[0],
        mode: "automatic".to_string(),
        etag: "v1".to_string(),
        etag_sent: "v1".to_string(),
        queue: Vec::new(),
        editing_enabled: false,
        full_bytes: 0,
    }
}

pub fn js_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => match n.as_f64() { Some(v) => v, None => 0.0 },
        Some(Value::String(s)) => match s.trim().parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

pub fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => match n.as_f64() { Some(v) => v != 0.0, None => false },
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Null) | None => false,
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub fn op_bytes(text_len: i64) -> i64 {
    OP_OVERHEAD + text_len.max(0)
}

pub fn op_bytes_value(value: &Value) -> i64 {
    let n = js_number(Some(value));
    if !n.is_finite() {
        return OP_OVERHEAD;
    }
    let floored = n.floor();
    if floored > 0.0 {
        OP_OVERHEAD + floored as i64
    } else {
        OP_OVERHEAD
    }
}

pub fn enqueue(state: &mut State, block_id: &str, text_len: i64) -> Op {
    let op = Op { block_id: block_id.to_string(), bytes: op_bytes(text_len) };
    let found = state.queue.iter().position(|item| item.block_id == op.block_id);
    match found {
        Some(index) => state.queue[index] = op.clone(),
        None => state.queue.push(op.clone()),
    }
    op
}

pub fn incremental_bytes(state: &State) -> i64 {
    state.queue.iter().map(|op| op.bytes).sum()
}

pub fn set_mode(state: &mut State, mode: &str) -> String {
    state.mode = if mode == "manual" { "manual" } else { "automatic" }.to_string();
    state.mode.clone()
}

pub fn toggle_mode(state: &mut State) -> String {
    let next = if state.mode == "manual" { "automatic" } else { "manual" };
    set_mode(state, next)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanResult {
    pub kind: &'static str,
    pub bytes: i64,
    pub queued: usize,
    pub stale: bool,
    pub over_ceiling: bool,
    pub ok: bool,
    pub status: u16,
    pub message_key: &'static str,
    pub fallback: String,
}

pub fn plan(state: &State) -> PlanResult {
    let queued = state.queue.len();
    let kind = if queued > 0 { "incremental" } else { "full" };
    let bytes = if kind == "incremental" {
        incremental_bytes(state)
    } else {
        state.full_bytes.max(0)
    };
    let stale = state.etag_sent != state.etag;
    let over_ceiling = bytes > CEILING_BYTES;
    let mut result = PlanResult {
        kind,
        bytes,
        queued,
        stale,
        over_ceiling,
        ok: true,
        status: 200,
        message_key: "docs-large-save-ok",
        fallback: "Saved { $n } bytes".to_string(),
    };
    if stale {
        result.ok = false;
        result.status = 409;
        result.message_key = "docs-large-save-stale";
        result.fallback = "Stale save rejected — ETag mismatch, no data lost".to_string();
    } else if over_ceiling && kind == "full" {
        result.ok = false;
        result.status = 413;
        result.message_key = "docs-large-save-413";
        result.fallback =
            "Document too large for full save — use incremental / split".to_string();
    } else if over_ceiling && kind == "incremental" {
        result.ok = false;
        result.status = 413;
        result.message_key = "docs-large-save-inc-413";
        result.fallback = "Change batch too large — split it; nothing lost".to_string();
    }
    result
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommitOutcome {
    pub ok: bool,
    pub lost_data: bool,
    pub queue_depth: usize,
    pub etag: String,
}

pub fn commit(state: &mut State, result: &PlanResult) -> CommitOutcome {
    if !result.ok {
        return CommitOutcome {
            ok: false,
            lost_data: false,
            queue_depth: state.queue.len(),
            etag: state.etag.clone(),
        };
    }
    if result.kind == "incremental" {
        state.queue.clear();
    }
    state.etag = bump_etag(&state.etag);
    state.etag_sent = state.etag.clone();
    CommitOutcome {
        ok: true,
        lost_data: false,
        queue_depth: state.queue.len(),
        etag: state.etag.clone(),
    }
}

pub fn bump_etag(etag: &str) -> String {
    let rx = match Regex::new(r"^v(\d+)$") {
        Ok(rx) => rx,
        Err(_) => return "v2".to_string(),
    };
    match rx.captures(etag).and_then(|caps| caps.get(1)) {
        Some(m) => match m.as_str().parse::<i64>() {
            Ok(number) => format!("v{}", number + 1),
            Err(_) => "v2".to_string(),
        },
        None => "v2".to_string(),
    }
}

pub fn save_message(result: &PlanResult) -> String {
    let bytes = result.bytes.to_string();
    substitute(&result.fallback, &[("n", bytes.as_str())])
}

pub fn bytes_for_mb(size_mb: i64) -> i64 {
    size_mb * 1024 * 1024
}

pub fn block_count(size_mb: i64) -> i64 {
    (bytes_for_mb(size_mb) + NOMINAL_BLOCK_BYTES - 1) / NOMINAL_BLOCK_BYTES
}

pub fn block_id(index: i64) -> String {
    let n = index.max(0);
    let mut tail = n.to_string();
    while tail.len() < 6 {
        tail = format!("0{tail}");
    }
    format!("blk-{tail}")
}

pub fn block_text(index: i64) -> String {
    let words = [
        "report", "quarter", "figure", "appendix", "section", "review", "table",
        "summary", "baseline", "measure", "render", "window", "block", "draft",
    ];
    let n = index.max(0);
    let word = words[(n as usize) % words.len()];
    format!("Paragraph {} — {}", n + 1, word)
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisibleRange {
    pub start: i64,
    pub end: i64,
    pub count: i64,
}

pub fn visible_range(
    scroll_top: f64,
    viewport_height: f64,
    total: i64,
    row_height: f64,
    overscan: f64,
) -> VisibleRange {
    let row = if row_height != 0.0 && row_height.is_finite() {
        row_height.max(1.0)
    } else {
        ROW_HEIGHT
    };
    let over = if overscan != 0.0 && overscan.is_finite() { overscan.max(0.0) } else { 0.0 };
    let top = scroll_top.max(0.0);
    let height = viewport_height.max(row);
    let count = total.max(0);
    if count == 0 {
        return VisibleRange { start: 0, end: 0, count: 0 };
    }
    let mut start = ((top / row).floor() - over).max(0.0) as i64;
    let span = (height / row).ceil() as i64 + (over * 2.0) as i64;
    let end = count.min(start + span);
    start = start.min(end).max(0);
    VisibleRange { start, end, count: end - start }
}

pub fn mount_label(range: &VisibleRange, total: i64) -> String {
    let s = range.start.to_string();
    let e = range.end.to_string();
    let t = total.to_string();
    substitute(
        "Mounted range: { $s }–{ $e } of { $t }",
        &[("s", s.as_str()), ("e", e.as_str()), ("t", t.as_str())],
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub size_mb: f64,
    pub threshold_mb: f64,
    pub read_only: bool,
    pub banner_key: &'static str,
    pub banner_fallback: &'static str,
    pub action_key: Option<&'static str>,
    pub action_fallback: &'static str,
}

pub fn degrade_evaluate(size_mb: f64, threshold_mb: Option<f64>) -> Verdict {
    let threshold = match threshold_mb {
        Some(value) if value != 0.0 && value.is_finite() => value,
        _ => DEFAULT_THRESHOLD_MB,
    };
    let size = if size_mb.is_finite() { size_mb } else { 0.0 };
    let read_only = size > threshold;
    Verdict {
        size_mb: size,
        threshold_mb: threshold,
        read_only,
        banner_key: if read_only { "docs-large-degraded-banner" } else { "docs-large-edit-ready" },
        banner_fallback: if read_only {
            "Editing will be slow — opened in read-only preview"
        } else {
            "Editing enabled — document within threshold"
        },
        action_key: if read_only { Some("docs-large-enable-anyway") } else { None },
        action_fallback: "Enable editing anyway",
    }
}

pub fn degrade_start(size_mb: f64, threshold_mb: Option<f64>, state: &mut State) -> Verdict {
    let verdict = degrade_evaluate(size_mb, threshold_mb);
    state.editing_enabled = !verdict.read_only;
    verdict
}

pub fn enable_anyway(state: &mut State) -> bool {
    state.editing_enabled = true;
    state.editing_enabled
}

pub fn degrade_editable(verdict: &Verdict, state: &State) -> bool {
    !verdict.read_only || state.editing_enabled
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub size: String,
    pub blocks: i64,
    pub heap: String,
    pub ttfp: String,
    pub keystroke: String,
    pub autosave: String,
    pub wire: String,
}

pub fn baseline_estimate(size_mb: i64) -> Estimate {
    let size = size_mb as f64;
    Estimate {
        size: format!("{size_mb} MB"),
        blocks: block_count(size_mb),
        heap: format!("{} MB", (size * 6.0).round() as i64),
        ttfp: format!("{:.1} s", 0.4 + size * 0.12),
        keystroke: format!("{} ms", (6.0 + size * 0.4).round() as i64),
        autosave: format!("{} ms", (20.0 + size * 8.0).round() as i64),
        wire: format!("{} B", bytes_for_mb(size_mb)),
    }
}

pub fn baseline_rows() -> Vec<Estimate> {
    SIZES_MB.iter().map(|size| baseline_estimate(*size)).collect()
}

pub const BASELINE_COLUMNS: &[&str] = &[
    "docs-large-col-size",
    "docs-large-col-heap",
    "docs-large-col-ttfp",
    "docs-large-col-keystroke",
    "docs-large-col-autosave",
    "docs-large-col-wire",
];

pub fn store_key(doc_id: &str) -> String {
    format!("{PREFIX}{doc_id}")
}

pub fn resolve_doc_id(article_id: Option<&str>, title_value: Option<&str>) -> String {
    if let Some(value) = article_id {
        if !value.is_empty() {
            return value.to_string();
        }
    }
    if let Some(value) = title_value {
        if !value.is_empty() {
            return value.to_string();
        }
    }
    "current".to_string()
}

pub fn load_state(stored: Option<&Value>, fresh: &State) -> State {
    let raw = match stored {
        Some(Value::Object(map)) => map,
        _ => return fresh.clone(),
    };
    let numeric_size = js_number(raw.get("sizeMb"));
    let size_mb = if SIZES_MB.iter().any(|size| *size as f64 == numeric_size) {
        numeric_size as i64
    } else {
        fresh.size_mb
    };
    let mode = if raw.get("mode").and_then(Value::as_str) == Some("manual") {
        "manual".to_string()
    } else {
        "automatic".to_string()
    };
    let etag = match raw.get("etag").and_then(Value::as_str) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => fresh.etag.clone(),
    };
    let etag_sent = match raw.get("etagSent").and_then(Value::as_str) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => fresh.etag_sent.clone(),
    };
    let queue = match raw.get("queue") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| Op {
                block_id: match item.get("blockId").and_then(Value::as_str) {
                    Some(value) => value.to_string(),
                    None => String::new(),
                },
                bytes: match item.get("bytes").and_then(Value::as_i64) {
                    Some(value) => value,
                    None => 0,
                },
            })
            .collect(),
        _ => Vec::new(),
    };
    let editing_enabled = js_truthy(raw.get("editingEnabled"));
    let full_number = js_number(raw.get("fullBytes"));
    let full_bytes = if full_number.is_finite() && full_number > 0.0 {
        full_number as i64
    } else {
        0
    };
    State {
        version: VERSION,
        size_mb,
        mode,
        etag,
        etag_sent,
        queue,
        editing_enabled,
        full_bytes,
    }
}
