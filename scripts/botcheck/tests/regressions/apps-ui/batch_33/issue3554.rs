//! Port of the lists-preview half of `botui/ui/suite/tests/issue_3554_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::read_suite;
use serde_json::Value;

const DASH: &str = "—";

#[derive(Clone, Debug, PartialEq)]
struct PreviewItem {
    name: String,
    email: String,
    status: String,
}

#[derive(Clone, Debug)]
struct PreviewResult {
    source: String,
    matched: Option<i64>,
    suppressed: Option<i64>,
    items: Vec<PreviewItem>,
}

fn preview_source_label(source: &str) -> String {
    match source {
        "server" => "Live preview from server".to_string(),
        "sample" => "SAMPLE DATA — OFFLINE ESTIMATE (not from server)".to_string(),
        "denied" => "Preview unavailable — access denied".to_string(),
        _ => "Preview unavailable — no server response".to_string(),
    }
}

fn sample_rows() -> Vec<PreviewItem> {
    vec![
        PreviewItem {
            name: "John Doe".to_string(),
            email: "john@example.com".to_string(),
            status: "active".to_string(),
        },
        PreviewItem {
            name: "Acme Corp".to_string(),
            email: "ops@acme.test".to_string(),
            status: "lead".to_string(),
        },
    ]
}

fn unavailable(reason: &str) -> PreviewResult {
    PreviewResult {
        source: if reason == "denied" {
            "denied".to_string()
        } else {
            "unavailable".to_string()
        },
        matched: None,
        suppressed: None,
        items: Vec::new(),
    }
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn to_rows(values: Option<&Value>) -> Vec<PreviewItem> {
    let mut rows = Vec::new();
    if let Some(Value::Array(items)) = values {
        for row in items.iter().take(10) {
            let object = match row.as_object() {
                Some(object) => object,
                None => continue,
            };
            let mut name = value_text(object.get("name"));
            if name.is_empty() {
                let first = value_text(object.get("first_name"));
                let last = value_text(object.get("last_name"));
                name = [first, last]
                    .iter()
                    .filter(|part| !part.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            if name.trim().is_empty() {
                name = DASH.to_string();
            }
            let status = {
                let lifecycle = value_text(object.get("lifecycle_status"));
                if lifecycle.is_empty() {
                    value_text(object.get("status"))
                } else {
                    lifecycle
                }
            };
            rows.push(PreviewItem {
                name,
                email: value_text(object.get("email")),
                status,
            });
        }
    }
    rows
}

fn from_server(payload: &Value) -> Option<PreviewResult> {
    let object = payload.as_object()?;
    let matched_value = object
        .get("matched")
        .filter(|v| !v.is_null())
        .or_else(|| object.get("count"));
    let matched = match matched_value {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v as i64))?,
        Some(Value::String(text)) => text.trim().parse::<i64>().ok()?,
        _ => return None,
    };
    let suppressed = match object.get("suppressed").filter(|v| !v.is_null()) {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|v| v as i64))
            .unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse::<i64>().ok().unwrap_or(0),
        _ => 0,
    };
    let rows_value = object
        .get("matches")
        .or_else(|| object.get("items"))
        .or_else(|| object.get("contacts"));
    Some(PreviewResult {
        source: "server".to_string(),
        matched: Some(matched),
        suppressed: Some(suppressed),
        items: to_rows(rows_value),
    })
}

fn request_preview(ok: bool, status: i64, body: Option<&Value>, demo: bool) -> PreviewResult {
    if !ok {
        return if demo {
            let items = sample_rows();
            PreviewResult {
                source: "sample".to_string(),
                matched: Some(items.len() as i64),
                suppressed: Some(0),
                items,
            }
        } else if status == 401 || status == 403 {
            unavailable("denied")
        } else {
            unavailable("unavailable")
        };
    }
    match body.and_then(from_server) {
        Some(result) => result,
        None => {
            if demo {
                let items = sample_rows();
                PreviewResult {
                    source: "sample".to_string(),
                    matched: Some(items.len() as i64),
                    suppressed: Some(0),
                    items,
                }
            } else if status == 401 || status == 403 {
                unavailable("denied")
            } else {
                unavailable("unavailable")
            }
        }
    }
}

struct RenderedPreview {
    source_text: String,
    count_text: String,
    suppressed_text: String,
    empty_text: String,
    empty_hidden: bool,
    note_hidden: bool,
}

fn render_preview(result: &PreviewResult) -> RenderedPreview {
    let source_kind = result.source.as_str();
    let known = result.matched.is_some();
    let is_sample = source_kind == "sample";
    let is_unavailable = source_kind == "unavailable" || source_kind == "denied";
    let count_text = match result.matched {
        Some(value) => value.to_string(),
        None => DASH.to_string(),
    };
    let suppressed_text = if known {
        format!(
            "{} matched, {} suppressed",
            result.matched.unwrap_or(0),
            result.suppressed.unwrap_or(0)
        )
    } else {
        "No count available".to_string()
    };
    let empty_text = match source_kind {
        "sample" => "No sample matches for these conditions.".to_string(),
        "denied" => "Preview unavailable — access denied".to_string(),
        "unavailable" => "Preview unavailable — no server response".to_string(),
        _ => "No contacts match these conditions.".to_string(),
    };
    RenderedPreview {
        source_text: preview_source_label(source_kind),
        count_text,
        suppressed_text,
        empty_text,
        empty_hidden: !is_unavailable && !result.items.is_empty(),
        note_hidden: !is_sample,
    }
}

#[test]
fn lists_never_substitute_sample_contacts_when_server_unavailable() {
    let result = request_preview(false, 503, None, false);
    assert_eq!(result.source, "unavailable");
    assert_eq!(result.items.len(), 0, "no sample rows may be shown");
    assert!(
        result.matched.is_none() && result.suppressed.is_none(),
        "no invented totals"
    );
    assert!(
        !preview_source_label(&result.source)
            .to_lowercase()
            .contains("sample"),
        "unavailable label must not claim sample data"
    );
}

#[test]
fn lists_only_show_labelled_sample_preview_in_demo_mode() {
    let result = request_preview(false, 404, None, true);
    assert_eq!(result.source, "sample");
    assert!(!result.items.is_empty(), "demo preview keeps fixture rows");
    assert_eq!(result.items[0].name, "John Doe");
    assert!(result.items[0].email.contains('@'));
    assert!(!result.items[0].status.is_empty());
    assert!(
        preview_source_label(&result.source).starts_with("SAMPLE DATA"),
        "sample preview is explicitly labelled"
    );
}

#[test]
fn lists_keep_successful_zero_and_nonzero_answers_distinct() {
    let zero_body = serde_json::json!({"matched": 0, "suppressed": 0, "matches": []});
    let zero = request_preview(true, 200, Some(&zero_body), false);
    assert_eq!(zero.source, "server", "server source survives");
    assert_eq!(zero.matched, Some(0));
    assert_eq!(zero.suppressed, Some(0));
    assert!(zero.items.is_empty(), "a successful empty answer adds no rows");
    assert!(
        !preview_source_label(&zero.source)
            .to_lowercase()
            .contains("sample")
    );
    let nonzero_body = serde_json::json!({"matched": 7, "suppressed": 2, "matches": []});
    let nonzero = request_preview(true, 200, Some(&nonzero_body), false);
    assert_eq!(nonzero.matched, Some(7));
    assert_eq!(nonzero.suppressed, Some(2));
}

#[test]
fn lists_separate_permission_denial_from_unavailable_server() {
    let denied = request_preview(false, 403, None, false);
    assert_eq!(denied.source, "denied");
    assert!(denied.items.is_empty());
    assert!(denied.matched.is_none() && denied.suppressed.is_none());
    let label = preview_source_label(&denied.source).to_lowercase();
    assert!(label.contains("access denied"), "the denial label names access");
    assert!(!label.contains("sample"), "a denial never falls back to sample");
    let unauthenticated = request_preview(false, 401, None, false);
    assert_eq!(unauthenticated.source, "denied", "a 401 is a denial too");
    assert!(unauthenticated.matched.is_none(), "a 401 invents no totals");
}

#[test]
fn lists_render_unavailable_preview_without_sample_label() {
    let result = request_preview(false, 503, None, false);
    let rendered = render_preview(&result);
    assert!(!rendered.source_text.contains("SAMPLE"));
    assert_eq!(rendered.count_text, "—", "no invented total");
    assert!(rendered.note_hidden, "sample note stays hidden");
    assert!(!rendered.empty_hidden, "the unavailable state explains itself");
    assert!(rendered.suppressed_text.contains("No count available"));
    assert!(
        rendered.empty_text.contains("no server response"),
        "unavailable message explains the missing server"
    );
    let lists_preview = read_suite("lists/modules/04_preview.js");
    assert!(lists_preview.contains("GB_DEMO_MODE === true"));
    assert!(lists_preview.contains("Preview unavailable — access denied"));
    assert!(read_suite("lists/modules/05_render.js").contains("ns.renderPreview = function"));
}
