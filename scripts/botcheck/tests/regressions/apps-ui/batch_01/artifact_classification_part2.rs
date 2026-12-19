use super::*;

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn banner_html(metadata: &Metadata) -> String {
    let watermark = match metadata.watermark.as_deref() {
        Some(value) if !value.trim().is_empty() => format!(
            "<span class=\"gb-artifact-classification-watermark\">{}</span>",
            escape_html(value)
        ),
        _ => String::new(),
    };
    let downgrade_text = "Label shown; the full watermark applies to the preview and export.";
    let downgrade = if metadata.downgraded {
        format!(
            "<span class=\"gb-artifact-classification-downgrade\">{}</span>",
            escape_html(downgrade_text)
        )
    } else {
        String::new()
    };
    format!(
        "<div class=\"gb-artifact-classification\" role=\"status\" aria-live=\"polite\" data-artifact-classified=\"1\" data-classification=\"{}\" data-artifact=\"{}\"><span class=\"gb-artifact-classification-badge\">{}</span>{}{}</div>",
        escape_html(&metadata.classification),
        escape_html(&metadata.artifact),
        escape_html(&metadata.label),
        downgrade,
        watermark
    )
}

fn json_string_field(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return Some(text.trim().to_string());
            }
        }
    }
    None
}

fn json_bool_field(value: &Value, keys: &[&str]) -> bool {
    keys.iter()
        .any(|key| value.get(*key).and_then(Value::as_bool) == Some(true))
}

fn normalize_json(value: &Value) -> Classification {
    if let Some(nested) = value.get("classification") {
        if nested.is_object() {
            return normalize_json(nested);
        }
    }
    if value.is_string() {
        let mut input = Input::default();
        input.level = value.as_str().map(|entry| entry.to_string());
        return normalize(&input);
    }
    if !value.is_object() {
        return Classification {
            missing: true,
            code: Some("classification_missing".to_string()),
            ..Classification::default()
        };
    }
    let mut audience = Vec::new();
    if let Some(items) = value.get("audience").and_then(Value::as_array) {
        for item in items {
            if let Some(entry) = item.as_str() {
                if let Some(cleaned) = text_string(entry) {
                    audience.push(cleaned);
                }
            }
        }
    } else if let Some(raw) = value.get("audience").and_then(Value::as_str) {
        for entry in raw.split(|ch| ch == ';' || ch == ',') {
            if let Some(cleaned) = text_string(entry) {
                audience.push(cleaned);
            }
        }
    }
    let input = Input {
        level: json_string_field(
            value,
            &[
                "level",
                "classificationLevel",
                "sensitivity",
                "sensitivityLevel",
                "classification",
                "label",
            ],
        ),
        label: json_string_field(
            value,
            &["label", "displayName", "classificationLabel", "sensitivityLabel"],
        ),
        watermark: json_string_field(value, &["watermark", "watermarkText"]),
        export_authorized: json_bool_field(value, &["exportAuthorized", "export_authorized"]),
        shareable: json_bool_field(value, &["shareable", "allowShare"]),
        audience,
        expires_at: json_string_field(value, &["expiresAt", "expires_at"]),
    };
    normalize(&input)
}

pub fn read_response(raw: Option<&str>) -> Option<Classification> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(value) => Some(normalize_json(&value)),
        Err(_) => Some(Classification {
            missing: true,
            code: Some("classification_invalid".to_string()),
            ..Classification::default()
        }),
    }
}

#[derive(Debug, Clone)]
pub struct ThumbNode {
    pub classification: Option<String>,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub already_classified: bool,
    pub inserted_html: Option<String>,
    pub marked: bool,
}

pub fn decorate_thumbnail_node(node: &mut ThumbNode) -> bool {
    if node.already_classified {
        return false;
    }
    let input = Input {
        level: node.classification.clone(),
        label: node.label.clone(),
        watermark: node.watermark.clone(),
        ..Input::default()
    };
    let classification = normalize(&input);
    let decision = evaluate(
        "thumbnail",
        Some(&classification),
        Grant {
            view: true,
            ..Grant::default()
        },
        "2026-12-15T00:00:00Z",
    );
    if decision.outcome == "deny" {
        return false;
    }
    let Some(metadata) = decision.metadata else {
        return false;
    };
    node.inserted_html = Some(banner_html(&metadata));
    node.marked = true;
    true
}

pub fn decorate_thumbnails(nodes: &mut [ThumbNode]) -> usize {
    let mut count = 0;
    for node in nodes {
        if decorate_thumbnail_node(node) {
            count += 1;
        }
    }
    count
}
