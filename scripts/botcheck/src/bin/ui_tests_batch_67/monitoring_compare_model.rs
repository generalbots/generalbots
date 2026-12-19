//! Monitoring paused-compare model for #3972.

use serde_json::{json, Value};

pub fn stamp_iso(iso: &str) -> String {
    iso.replace('T', " ")
        .trim_end_matches('Z')
        .to_string()
}

struct CompareEntry {
    key: String,
    kind: &'static str,
    unit: String,
    raw: Value,
    sample: Value,
}

pub struct MonitoringModel {
    paused: bool,
    pub root_telemetry_state: String,
    pub root_live_paused: bool,
    pub cpu_value: String,
    displayed_snapshot: Option<Value>,
    baseline: Option<Value>,
    latest: Option<Value>,
    unavailable: bool,
    open: bool,
    pub compare_open_hidden: bool,
    pub compare_panel_hidden: bool,
    pub compare_open_expanded: String,
    pub compare_open_focused: bool,
    pub pause_focused: bool,
    pub compare_times: String,
    pub compare_body: String,
}

impl MonitoringModel {
    pub fn new() -> Self {
        Self {
            paused: false,
            root_telemetry_state: "unknown".to_string(),
            root_live_paused: false,
            cpu_value: "—".to_string(),
            displayed_snapshot: None,
            baseline: None,
            latest: None,
            unavailable: false,
            open: false,
            compare_open_hidden: true,
            compare_panel_hidden: true,
            compare_open_expanded: "false".to_string(),
            compare_open_focused: false,
            pause_focused: false,
            compare_times: String::new(),
            compare_body: String::new(),
        }
    }

    fn apply_snapshot(&mut self, snapshot: &Value) {
        self.displayed_snapshot = Some(snapshot.clone());
        let metrics = match snapshot.get("metrics").and_then(Value::as_array) {
            Some(items) => items.clone(),
            None => Vec::new(),
        };
        for sample in &metrics {
            if sample.get("id").and_then(Value::as_str) == Some("cpu") {
                self.cpu_value = format_sample(sample);
            }
        }
        self.root_telemetry_state = "live".to_string();
    }

    pub fn poll(&mut self) {}

    pub fn deliver(&mut self, snapshot: &Value) {
        if self.paused {
            self.latest = Some(snapshot.clone());
            self.unavailable = false;
            self.controls();
        } else {
            self.apply_snapshot(snapshot);
        }
    }

    pub fn reject(&mut self) {
        if self.paused {
            self.latest = None;
            self.unavailable = true;
            if self.open {
                self.render_compare();
            }
            self.controls();
        } else {
            self.root_telemetry_state = "offline".to_string();
        }
    }

    pub fn click_pause(&mut self) {
        if !self.paused {
            self.paused = true;
            self.root_live_paused = true;
            self.baseline = self.displayed_snapshot.clone();
            self.latest = None;
            self.unavailable = false;
            self.open = false;
            self.controls();
            self.root_telemetry_state = "paused".to_string();
            return;
        }
        self.paused = false;
        self.root_live_paused = false;
        self.root_telemetry_state = "offline".to_string();
        self.baseline = None;
        self.latest = None;
        self.unavailable = false;
        self.open = false;
        self.compare_open_hidden = true;
        self.render_compare();
    }

    fn controls(&mut self) {
        let ready = self.baseline.is_some() && (self.latest.is_some() || self.unavailable);
        self.compare_open_hidden = !ready;
        if !ready {
            self.open = false;
            self.render_compare();
            return;
        }
        if !self.open {
            self.compare_open_expanded = "false".to_string();
        }
        self.render_compare();
    }

    fn render_compare(&mut self) {
        self.compare_panel_hidden = !self.open;
        self.compare_open_expanded = if self.open { "true" } else { "false" }.to_string();
        if !self.open {
            return;
        }
        let Some(baseline) = self.baseline.clone() else {
            self.compare_times.clear();
            self.compare_body =
                "<p class=\"telemetry-compare-empty\" role=\"status\">No comparable measurements in these samples.</p>"
                    .to_string();
            return;
        };
        let baseline_time = snapshot_time(&baseline);
        if self.unavailable {
            self.compare_times = format!(
                "Paused sample: {baseline_time} · Latest sample: Unavailable"
            );
            self.compare_body = "<p class=\"telemetry-compare-empty\" role=\"status\" data-compare-offline>Latest sample unavailable — telemetry is offline.</p>".to_string();
            return;
        }
        let Some(latest) = self.latest.clone() else {
            self.compare_body.clear();
            return;
        };
        let latest_time = snapshot_time(&latest);
        self.compare_times = format!(
            "Paused sample: {baseline_time} · Latest sample: {latest_time}"
        );
        let before_entries = entries(&baseline);
        let latest_entries = entries(&latest);
        let mut keys = Vec::new();
        for entry in before_entries.iter().chain(latest_entries.iter()) {
            if !keys.contains(&entry.key) {
                keys.push(entry.key.clone());
            }
        }
        if keys.is_empty() {
            self.compare_body = "<p class=\"telemetry-compare-empty\" role=\"status\">No comparable measurements in these samples.</p>".to_string();
            return;
        }
        let mut html = String::new();
        for key in keys {
            let before = before_entries.iter().find(|entry| entry.key == key);
            let latest = latest_entries.iter().find(|entry| entry.key == key);
            html.push_str(&row_html(&key, before, latest));
        }
        self.compare_body = html;
    }

    pub fn click_compare_open(&mut self) {
        if self.baseline.is_none() || !(self.latest.is_some() || self.unavailable) {
            return;
        }
        self.open = !self.open;
        self.render_compare();
    }

    pub fn click_compare_close(&mut self) {
        self.open = false;
        self.render_compare();
        self.compare_open_focused = true;
    }
}

fn snapshot_time(snapshot: &Value) -> String {
    match snapshot.get("generated_at").and_then(Value::as_str) {
        Some(value) => stamp_iso(value),
        None => "never".to_string(),
    }
}

fn format_sample(sample: &Value) -> String {
    let number = sample.get("value").and_then(Value::as_f64);
    let Some(value) = number else {
        return "—".to_string();
    };
    match sample.get("unit").and_then(Value::as_str) {
        Some("%") => format!("{value:.1}%"),
        Some("ms") => format!("{} ms", value.round()),
        Some("count") => format!("{}", value.round()),
        _ => format!("{value}"),
    }
}

fn entries(snapshot: &Value) -> Vec<CompareEntry> {
    let mut map = Vec::new();
    if let Some(metrics) = snapshot.get("metrics").and_then(Value::as_array) {
        for sample in metrics {
            let Some(id) = sample.get("id").and_then(Value::as_str) else {
                continue;
            };
            map.push(CompareEntry {
                key: format!("metric:{id}"),
                kind: "metric",
                unit: match sample.get("unit").and_then(Value::as_str) {
                    Some(value) => value.to_string(),
                    None => String::new(),
                },
                raw: match sample.get("value") {
                    Some(value) => value.clone(),
                    None => Value::Null,
                },
                sample: sample.clone(),
            });
        }
    }
    if let Some(services) = snapshot.get("services").and_then(Value::as_array) {
        for sample in services {
            let Some(id) = sample.get("id").and_then(Value::as_str) else {
                continue;
            };
            map.push(CompareEntry {
                key: format!("service:{id}"),
                kind: "service",
                unit: "status".to_string(),
                raw: match sample.get("text") {
                    Some(value) => value.clone(),
                    None => Value::Null,
                },
                sample: sample.clone(),
            });
        }
    }
    map
}

fn value_of(entry: Option<&CompareEntry>) -> Option<String> {
    let entry = entry?;
    if entry.kind == "service" {
        let text = match entry.raw.as_str() {
            Some(value) => value,
            None => "",
        };
        if text.is_empty() {
            return None;
        }
        return Some(text.to_string());
    }
    if entry.sample.get("status").and_then(Value::as_str) == Some("unknown") {
        return None;
    }
    if entry.raw.is_null() {
        return None;
    }
    Some(format_sample(&entry.sample))
}

fn numeric(entry: &CompareEntry) -> Option<f64> {
    if entry.kind != "metric" {
        return None;
    }
    if entry.sample.get("status").and_then(Value::as_str) == Some("unknown") {
        return None;
    }
    entry.raw.as_f64()
}

fn delta_text(diff: f64, unit: &str) -> String {
    let sign = if diff > 0.0 {
        "+"
    } else if diff < 0.0 {
        "-"
    } else {
        ""
    };
    let abs = diff.abs();
    if unit == "%" {
        return format!("{sign}{abs:.1}%");
    }
    if unit == "ms" {
        return format!("{sign}{} ms", abs.round());
    }
    if unit == "count" {
        return format!("{sign}{}", abs.round());
    }
    let text = format!("{abs:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if unit.is_empty() {
        format!("{sign}{trimmed}")
    } else {
        format!("{sign}{trimmed} {unit}")
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn row_html(key: &str, before: Option<&CompareEntry>, latest: Option<&CompareEntry>) -> String {
    let before_value = value_of(before);
    let latest_value = value_of(latest);
    let mut state_name = "ok";
    let mut change = "—".to_string();
    let mut note = String::new();
    if latest.is_none() {
        state_name = "unavailable";
        note = "Missing in latest sample".to_string();
    } else if before.is_none() {
        state_name = "unavailable";
        note = "Not in paused sample".to_string();
    } else if let (Some(before_entry), Some(latest_entry)) = (before, latest) {
        if before_entry.unit != latest_entry.unit {
            state_name = "unavailable";
            let from = if before_entry.unit.is_empty() {
                "—"
            } else {
                before_entry.unit.as_str()
            };
            let to = if latest_entry.unit.is_empty() {
                "—"
            } else {
                latest_entry.unit.as_str()
            };
            note = format!("Units changed ({from} → {to})");
        } else if before_value.is_none() || latest_value.is_none() {
            state_name = "unavailable";
            note = "Unavailable".to_string();
        } else if before_entry.kind == "service" {
            change = if before_entry.raw == latest_entry.raw {
                "Unchanged".to_string()
            } else {
                "Changed".to_string()
            };
        } else {
            let before_num = numeric(before_entry);
            let latest_num = numeric(latest_entry);
            match (before_num, latest_num) {
                (Some(from), Some(to)) => {
                    change = delta_text(to - from, &before_entry.unit);
                }
                _ => {
                    state_name = "unavailable";
                    note = "Unavailable".to_string();
                }
            }
        }
    }
    let before_text = match before_value {
        Some(value) => value,
        None => "—".to_string(),
    };
    let latest_text = match latest_value {
        Some(value) => value,
        None => "—".to_string(),
    };
    let note_html = if note.is_empty() {
        String::new()
    } else {
        format!(
            "<span class=\"telemetry-compare-note\" data-compare-note>{}</span>",
            escape(&note)
        )
    };
    format!(
        r#"<div class="telemetry-compare-row" data-compare-key="{}" data-compare-state="{}"><span class="telemetry-compare-label">{}</span><span class="telemetry-compare-cell"><span class="telemetry-compare-caption">Before</span> <span data-compare-before>{}</span></span><span class="telemetry-compare-cell"><span class="telemetry-compare-caption">Latest</span> <span data-compare-latest>{}</span></span><span class="telemetry-compare-cell"><span class="telemetry-compare-caption">Change</span> <span data-compare-change>{}</span></span>{}</div>"#,
        escape(key),
        state_name,
        escape(key),
        escape(&before_text),
        escape(&latest_text),
        escape(&change),
        note_html
    )
}

pub fn row_of(html: &str, key: &str) -> String {
    let marker = format!("data-compare-key=\"{key}\"");
    let Some(index) = html.find(&marker) else {
        return String::new();
    };
    let start = match html[..index].rfind("<div class=\"telemetry-compare-row\"") {
        Some(position) => position,
        None => index,
    };
    let next = match html[index + marker.len()..].find("<div class=\"telemetry-compare-row\"") {
        Some(offset) => index + marker.len() + offset,
        None => html.len(),
    };
    html[start..next].to_string()
}

pub fn cell(row: &str, name: &str) -> String {
    let marker = format!("data-compare-{name}>");
    let Some(index) = row.find(&marker) else {
        return String::new();
    };
    let rest = &row[index + marker.len()..];
    match rest.find('<') {
        Some(end) => rest[..end].to_string(),
        None => String::new(),
    }
}

pub fn snapshot(time: &str, metrics: Value, services: Value) -> Value {
    json!({
        "connection": "connected",
        "generated_at": time,
        "freshness_threshold_seconds": 30,
        "activity": "3 sessions active",
        "metrics": metrics,
        "services": services,
    })
}

