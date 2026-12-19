use crate::business::batch_30::batch_common::common::esc_html;
use serde_json::{Map, Value};

fn status_entry(status: Option<&str>) -> (&'static str, &'static str, &'static str, &'static str) {
    match status_key(status) {
        "idle" => ("idle", "vision-status-idle", "Waiting for an image", "idle"),
        "checking" => ("checking", "vision-status-checking", "Checking", "checking"),
        "unsupported" => (
            "unsupported",
            "vision-status-unsupported",
            "Not supported by this server",
            "warn",
        ),
        "rejected" => (
            "rejected",
            "vision-status-rejected",
            "Not a recognised image",
            "danger",
        ),
        "unavailable" => (
            "unavailable",
            "vision-status-unavailable",
            "Analysis unavailable",
            "danger",
        ),
        "failed" => (
            "failed",
            "vision-status-failed",
            "Analysis failed",
            "danger",
        ),
        "completed" => (
            "completed",
            "vision-status-completed",
            "Analysis completed",
            "success",
        ),
        "empty" => (
            "empty",
            "vision-status-empty",
            "No findings reported",
            "idle",
        ),
        _ => ("unknown", "vision-status-unknown", "Not recorded", "idle"),
    }
}

pub fn status_key(status: Option<&str>) -> &'static str {
    let value = status.unwrap_or("").to_lowercase();
    if value.is_empty() {
        return "unknown";
    }
    match value.as_str() {
        "idle" | "checking" | "unsupported" | "rejected" | "unavailable" | "failed"
        | "completed" | "empty" | "unknown" => match value.as_str() {
            "idle" => "idle",
            "checking" => "checking",
            "unsupported" => "unsupported",
            "rejected" => "rejected",
            "unavailable" => "unavailable",
            "failed" => "failed",
            "completed" => "completed",
            "empty" => "empty",
            _ => "unknown",
        },
        _ => "unknown",
    }
}

pub fn status_label(status: Option<&str>) -> String {
    let (_, _, fallback, _) = status_entry(status);
    fallback.to_string()
}

pub fn tone(status: Option<&str>) -> &'static str {
    status_entry(status).3
}

pub fn kind_label(kind: Option<&str>) -> String {
    match kind.unwrap_or("").to_lowercase().as_str() {
        "ocr" => "OCR".into(),
        "objects" => "Object detection".into(),
        "damage" => "Damage analysis".into(),
        "plates" => "License plate recognition".into(),
        _ => "Mode".into(),
    }
}

pub fn kind_icon(kind: Option<&str>) -> &'static str {
    match kind.unwrap_or("").to_lowercase().as_str() {
        "ocr" => "📝",
        "objects" => "🔍",
        "damage" => "🔧",
        "plates" => "🚗",
        _ => "📄",
    }
}

pub fn format_bytes(bytes: Option<f64>) -> String {
    let Some(value) = bytes else {
        return "Not recorded".into();
    };
    if !value.is_finite() || value < 0.0 {
        return "Not recorded".into();
    }
    if value < 1024.0 {
        if value.fract() == 0.0 {
            return format!("{value:.0} B");
        }
        return format!("{value} B");
    }
    if value < 1024.0 * 1024.0 {
        return format!("{:.1} KB", value / 1024.0);
    }
    format!("{:.1} MB", value / (1024.0 * 1024.0))
}

pub fn dimension_text(width: Option<f64>, height: Option<f64>) -> String {
    let (Some(width), Some(height)) = (width, height) else {
        return "Not recorded".into();
    };
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return "Not recorded".into();
    }
    let number = |value: f64| {
        if value.fract() == 0.0 {
            format!("{value:.0}")
        } else {
            format!("{value}")
        }
    };
    format!("{} × {} px", number(width), number(height))
}

pub fn digest_match(client_digest: &str, server_digest: &str) -> &'static str {
    let client = client_digest.trim().to_lowercase();
    let server = server_digest.trim().to_lowercase();
    if client.is_empty() || server.is_empty() {
        return "unknown";
    }
    if client == server {
        "match"
    } else {
        "mismatch"
    }
}

pub fn digest_match_label(result: &str) -> &'static str {
    match result {
        "match" => "Matches the selected file",
        "mismatch" => "Does not match the selected file",
        _ => "Not compared",
    }
}

pub fn explanation_for(status: &str, capability: Option<&str>, has_evidence: bool) -> &'static str {
    let mut key = if status == "completed" && !has_evidence {
        "legacy"
    } else {
        status
    };
    if capability == Some("invalid_image") {
        key = "rejected";
    }
    match key {
        "unsupported" => "No recognition engine is connected to this tab. The digest, size and dimensions below are the only verified facts; nothing was recognised.",
        "rejected" => "The uploaded bytes are not a PNG, JPEG, GIF or WEBP image. No analysis was attempted.",
        "unavailable" => "The vision service is unavailable. Nothing was analysed; the evidence below describes the file the server received.",
        "failed" => "The request failed before an answer was recorded. The evidence below describes the file the server received.",
        "completed" => "A recognition engine recorded this run. Only the evidence fields below are treated as facts.",
        "legacy" => "This record predates verifiable evidence. Its old label and confidence were not produced by a recognition engine, so they are not displayed.",
        _ => "",
    }
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn num_field(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn fact(label: &str, value: &str, class_name: Option<&str>) -> String {
    let class = class_name
        .map(|name| format!(" {name}"))
        .unwrap_or_default();
    format!(
        "<div class=\"evidence-fact{class}\"><dt>{}</dt><dd>{}</dd></div>",
        esc_html(label),
        value
    )
}

pub fn render_evidence(
    evidence: Option<&Value>,
    engine: &str,
    digest_match_option: Option<&str>,
) -> String {
    let Some(evidence) = evidence.filter(|value| value.is_object()) else {
        return "<p class=\"evidence-empty\">No verifiable evidence was recorded for this run.</p>".into();
    };
    let unavailable = "Not recorded";
    let digest = match str_field(evidence, "sha256") {
        Some(sha) if !sha.is_empty() => format!("<code class=\"evidence-digest\">{}</code>", esc_html(sha)),
        _ => unavailable.into(),
    };
    let engine_text = if engine == "none" || engine.is_empty() {
        "None connected".to_string()
    } else {
        engine.to_string()
    };
    let declared = str_field(evidence, "declared_mime").filter(|s| !s.is_empty()).unwrap_or(unavailable);
    let detected = str_field(evidence, "detected_mime").filter(|s| !s.is_empty()).unwrap_or(unavailable);
    let mut rows = vec![
        fact("SHA-256", &digest, Some("evidence-fact-digest")),
        fact("Size", &esc_html(&format_bytes(num_field(evidence, "bytes"))), None),
        fact(
            "Dimensions",
            &esc_html(&dimension_text(
                num_field(evidence, "width"),
                num_field(evidence, "height"),
            )),
            None,
        ),
        fact("Declared type", &esc_html(declared), None),
        fact("Detected type", &esc_html(detected), None),
        fact("Recognition engine", &esc_html(&engine_text), None),
    ];
    if let Some(result) = digest_match_option {
        rows.push(fact(
            "File match",
            &esc_html(digest_match_label(result)),
            Some(&format!("evidence-fact-{result}")),
        ));
    }
    format!(
        "<h4 class=\"evidence-heading\">Verifiable evidence</h4><dl class=\"evidence-facts\">{}</dl>",
        rows.join("")
    )
}

fn record_json(data: &Value) -> String {
    let mut copy = Map::new();
    for key in [
        "id",
        "kind",
        "status",
        "capability",
        "engine",
        "evidence",
        "parameters",
        "created_at",
    ] {
        if let Some(value) = data.get(key) {
            if !value.is_null() {
                copy.insert(key.to_string(), value.clone());
            }
        }
    }
    serde_json::to_string_pretty(&Value::Object(copy)).unwrap_or_default()
}

fn render_raw_record(data: &Value) -> String {
    let json = record_json(data);
    if json.is_empty() {
        return String::new();
    }
    format!(
        "<details class=\"vision-raw\"><summary>Server record</summary><pre>{}</pre></details>",
        esc_html(&json)
    )
}

pub fn render_analysis(data: &Value, digest_match_option: Option<&str>) -> String {
    let status = status_key(str_field(data, "status"));
    let engine = str_field(data, "engine").unwrap_or("none");
    let has_evidence = data
        .get("evidence")
        .is_some_and(|value| value.is_object());
    let mut html = format!(
        "<div class=\"vision-outcome\" data-status=\"{status}\"><div class=\"vision-outcome-head\"><span class=\"status-pill {}\">{}</span>",
        tone(Some(status)),
        esc_html(&status_label(Some(status)))
    );
    if let Some(kind) = str_field(data, "kind") {
        if !kind.is_empty() {
            html.push_str(&format!(
                "<span class=\"vision-outcome-kind\">{}</span>",
                esc_html(&kind_label(Some(kind)))
            ));
        }
    }
    html.push_str("</div>");
    let explanation = explanation_for(status, str_field(data, "capability"), has_evidence);
    if !explanation.is_empty() {
        html.push_str(&format!(
            "<p class=\"vision-explanation\" role=\"status\" aria-live=\"polite\">{}</p>",
            esc_html(explanation)
        ));
    }
    html.push_str(&render_evidence(
        data.get("evidence"),
        engine,
        digest_match_option,
    ));
    if let Some(text) = str_field(data, "text").or_else(|| {
        data.get("evidence")
            .and_then(|e| str_field(e, "ocr_text"))
    }) {
        if !text.trim().is_empty() {
            html.push_str(&format!(
                "<section class=\"vision-text-review\"><textarea rows=\"12\">{}</textarea></section>",
                esc_html(text)
            ));
        }
    }
    let mut facts = Vec::new();
    let filename = data
        .get("parameters")
        .and_then(|parameters| str_field(parameters, "filename"));
    if let Some(filename) = filename {
        facts.push(fact("File", &esc_html(filename), None));
    }
    if let Some(created_at) = str_field(data, "created_at") {
        if !created_at.is_empty() {
            facts.push(fact("Recorded", &esc_html(created_at), None));
        }
    }
    if !facts.is_empty() {
        html.push_str(&format!(
            "<dl class=\"evidence-facts evidence-record\">{}</dl>",
            facts.join("")
        ));
    }
    html.push_str(&render_raw_record(data));
    html.push_str("</div>");
    html
}

pub fn render_history_item(item: &Value, selected: bool) -> String {
    let status = status_key(str_field(item, "status"));
    let digest = item
        .get("evidence")
        .and_then(|evidence| str_field(evidence, "sha256"))
        .map(|sha| sha.chars().take(12).collect::<String>())
        .unwrap_or_else(|| "Not recorded".into());
    let bytes = item
        .get("evidence")
        .and_then(|evidence| num_field(evidence, "bytes"))
        .map(|bytes| format_bytes(Some(bytes)))
        .unwrap_or_default();
    let id = str_field(item, "id").unwrap_or("");
    let kind = str_field(item, "kind");
    let filename = item
        .get("parameters")
        .and_then(|parameters| str_field(parameters, "filename"));
    format!(
        "<div class=\"history-item{}\" data-review-id=\"{}\" tabindex=\"0\" role=\"button\" aria-pressed=\"{}\"><div class=\"history-thumb\" aria-hidden=\"true\">{}</div><div class=\"history-info\"><div class=\"history-type\">{}</div>{}<div class=\"history-time\">{}</div><div class=\"history-count\"><span class=\"status-pill {}\">{}</span> <code class=\"history-digest\">{}</code>{}</div></div></div>",
        if selected { " selected" } else { "" },
        esc_html(id),
        if selected { "true" } else { "false" },
        esc_html(kind_icon(kind)),
        esc_html(&kind_label(kind)),
        filename
            .map(|name| format!("<div class=\"history-file\">{}</div>", esc_html(name)))
            .unwrap_or_default(),
        esc_html(str_field(item, "created_at").unwrap_or("")),
        tone(Some(status)),
        esc_html(&status_label(Some(status))),
        esc_html(&digest),
        if bytes.is_empty() {
            String::new()
        } else {
            format!(" · {}", esc_html(&bytes))
        }
    )
}

pub fn render_history(items: &[Value], selected_id: Option<&str>) -> String {
    if items.is_empty() {
        return "<div class=\"empty-state\">No analysis runs recorded yet.</div>".into();
    }
    let selected = selected_id.unwrap_or("");
    items
        .iter()
        .map(|item| {
            let item_id = str_field(item, "id").unwrap_or("");
            let is_selected = !selected.is_empty() && item_id == selected;
            render_history_item(item, is_selected)
        })
        .collect()
}
