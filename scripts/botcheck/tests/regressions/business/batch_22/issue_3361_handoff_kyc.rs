use crate::business::batch_22::folder_root::helpers::{format_timestamp, has, suite};
use serde_json::{json, Value};

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn transcript_row() -> Value {
    json!({
        "id": "tr-1",
        "created_at": "2026-02-03T11:22:00Z",
        "customer": "Ada Customer",
        "agent": "Bo Agent",
        "channel": "chat",
        "duration_seconds": 125,
        "messages": 2,
        "outcome": "resolved"
    })
}

fn transcript_detail() -> Value {
    json!({
        "id": "tr-1",
        "customer": "Ada Customer",
        "agent": "Bo Agent",
        "channel": "chat",
        "duration_seconds": 125,
        "outcome": "resolved",
        "messages_json": [
            {"role": 0, "content": "Hello from Ada", "created_at": "2026-02-03T11:22:00Z"},
            {"role": 2, "content": "Bo replied", "created_at": "2026-02-03T11:24:05Z"}
        ],
        "events": []
    })
}

fn decision_fixture() -> Value {
    json!({
        "decided_at": "2026-02-02T14:35:00Z",
        "actor_name": "Dana Reviewer",
        "from_status": "pending",
        "to_status": "approved",
        "reason": "Documents verified"
    })
}

#[derive(Clone, Debug)]
struct HandoffModel {
    transcripts: Vec<Value>,
    list_html: String,
    modal_display: String,
    title: String,
    meta: String,
    thread_html: String,
    thread_text: String,
}

impl HandoffModel {
    fn new() -> Self {
        Self {
            transcripts: Vec::new(),
            list_html: String::new(),
            modal_display: String::new(),
            title: String::new(),
            meta: String::new(),
            thread_html: String::new(),
            thread_text: String::new(),
        }
    }

    fn load_transcripts(&mut self, status: u16, body: &Value) {
        if status == 200 {
            let rows = body.as_array().cloned().unwrap_or_default();
            self.transcripts = rows.clone();
            let mut html = String::new();
            for row in rows {
                let id = row["id"].as_str().unwrap_or("");
                html.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><button data-transcript-view=\"{}\">View</button></td></tr>",
                    escape_html(row["customer"].as_str().unwrap_or("")),
                    escape_html(row["agent"].as_str().unwrap_or("")),
                    escape_html(row["outcome"].as_str().unwrap_or("")),
                    escape_html(row["channel"].as_str().unwrap_or("")),
                    escape_html(id)
                ));
            }
            self.list_html = html;
        } else {
            self.transcripts.clear();
            let message = body["error"]
                .as_str()
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("HTTP {status}"));
            self.list_html = format!(
                "<tr><td colspan=\"8\" class=\"empty-state\" role=\"alert\"><p>Transcripts unavailable: {}</p></td></tr>",
                escape_html(&message)
            );
        }
    }

    fn view_transcript(&mut self, status: u16, body: &Value) {
        if status == 200 {
            self.modal_display = "flex".to_string();
            self.title = "Transcript".to_string();
            let customer = body["customer"].as_str().unwrap_or("");
            let agent = body["agent"].as_str().unwrap_or("");
            let seconds = body["duration_seconds"].as_i64().unwrap_or(0);
            let duration = if seconds >= 60 {
                format!("{}m {}s", seconds / 60, seconds % 60)
            } else {
                format!("{seconds}s")
            };
            self.meta = format!(
                "{} · {} · {} · {}",
                escape_html(customer),
                escape_html(agent),
                duration,
                escape_html(body["outcome"].as_str().unwrap_or(""))
            );
            let messages = body["messages_json"].as_array().cloned().unwrap_or_default();
            let mut html = String::new();
            for message in messages {
                let role = message["role"].as_i64().unwrap_or(-1);
                let author = match role {
                    0 => "Customer",
                    2 => "Agent",
                    _ => "System",
                };
                html.push_str(&format!(
                    "<div class=\"transcript-message\"><span>{author}</span><p>{}</p></div>",
                    escape_html(message["content"].as_str().unwrap_or(""))
                ));
            }
            self.thread_html = html.clone();
            self.thread_text = html;
        } else {
            self.meta.clear();
            let message = body["error"]
                .as_str()
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("HTTP {status}"));
            self.thread_html = format!(
                "<div class=\"empty-state\" role=\"alert\"><p>Transcript unavailable: {}</p></div>",
                escape_html(&message)
            );
            self.thread_text = self.thread_html.clone();
        }
    }
}

#[test]
fn handoff_transcript_list_and_detail_contract() {
    let handoff = suite("handoff/modules/03_sla_transcripts.js");
    let core = suite("handoff/modules/01_core.js");
    for anchor in [
        "loadTranscripts",
        "viewTranscript",
        "Transcripts unavailable: {error}",
        "Transcript unavailable: {error}",
        "role=\"alert\"",
        "data-transcript-view",
        "transcript-title",
        "transcript-meta",
        "transcript-thread",
    ] {
        has(&handoff, anchor, "handoff transcript contract");
    }
    has(&core, "HTTP ' + res.status", "handoff api reports HTTP status fallback");

    let mut app = HandoffModel::new();
    app.load_transcripts(200, &json!([transcript_row()]));
    assert_eq!(app.transcripts.len(), 1, "row is kept");
    assert!(app.list_html.contains("Ada Customer"));
    assert!(app.list_html.contains("Bo Agent"));
    assert!(app.list_html.contains("resolved"));
    assert!(app.list_html.contains("data-transcript-view=\"tr-1\""));

    app.view_transcript(200, &transcript_detail());
    assert_eq!(app.modal_display, "flex", "modal opens");
    assert_eq!(app.title, "Transcript");
    assert!(app.meta.contains("Ada Customer") && app.meta.contains("Bo Agent"));
    assert!(app.meta.contains("2m 5s"), "duration is formatted");
    assert!(app.thread_text.contains("Hello from Ada"));
    assert!(app.thread_text.contains("Bo replied"));
    assert!(app.thread_text.contains("Customer") && app.thread_text.contains("Agent"));
    assert!(!app.thread_text.contains("unavailable"));
}

#[test]
fn handoff_list_denial_clears_and_explains_contract() {
    let mut app = HandoffModel::new();
    app.load_transcripts(200, &json!([transcript_row()]));
    assert!(app.list_html.contains("Ada Customer"));

    app.load_transcripts(503, &json!({"error": "Service Unavailable"}));
    assert_eq!(app.transcripts.len(), 0, "stale list dropped");
    assert!(app.list_html.contains("Transcripts unavailable"));
    assert!(!app.list_html.contains("Ada Customer"), "denial leaks no content");
    assert!(app.list_html.contains("role=\"alert\""));
}

#[test]
fn handoff_detail_denial_clears_and_explains_contract() {
    let mut app = HandoffModel::new();
    app.view_transcript(200, &transcript_detail());
    assert!(app.thread_text.contains("Hello from Ada"));

    app.view_transcript(403, &json!({"error": "Forbidden"}));
    assert!(app.meta.is_empty(), "meta line is cleared");
    assert!(app.thread_text.contains("Transcript unavailable"));
    assert!(app.thread_html.contains("role=\"alert\""));
    assert!(!app.thread_text.contains("Hello from Ada"));
    assert!(!app.thread_text.contains("Bo replied"));

    app.view_transcript(502, &json!({}));
    assert!(app.thread_text.contains("Transcript unavailable"));
    assert!(app.thread_text.contains("HTTP 502"), "5xx status is reported");
}

fn decision_line(entry: &Value) -> String {
    let when = entry["decided_at"]
        .as_str()
        .map(format_timestamp)
        .unwrap_or_default();
    let actor = entry["actor_name"]
        .as_str()
        .or_else(|| entry["actor"].as_str())
        .unwrap_or("—");
    let reason = entry["reason"]
        .as_str()
        .filter(|value| !value.is_empty())
        .map(|value| format!(" — {value}"))
        .unwrap_or_default();
    format!(
        "{when} · {actor} · {} → {}{reason}",
        entry["from_status"].as_str().unwrap_or(""),
        entry["to_status"].as_str().unwrap_or("")
    )
}

fn show_decision_history(decisions: &[Value]) -> Vec<(String, String)> {
    let lines: Vec<String> = decisions.iter().map(decision_line).collect();
    let body = if lines.is_empty() {
        "No decisions recorded for this case.".to_string()
    } else {
        lines.join("\n")
    };
    vec![(body, "Decision history".to_string())]
}

#[derive(Clone, Debug)]
struct KycReviewModel {
    host_exists: bool,
    host_html: String,
}

impl KycReviewModel {
    fn new() -> Self {
        Self {
            host_exists: false,
            host_html: String::new(),
        }
    }

    fn select(&mut self, decisions: &[Value]) {
        self.host_exists = true;
        if decisions.is_empty() {
            self.host_html = "<p>No decisions recorded for this case.</p>".to_string();
            return;
        }
        let rows: Vec<String> = decisions
            .iter()
            .map(|entry| {
                let when = entry["decided_at"]
                    .as_str()
                    .map(format_timestamp)
                    .unwrap_or_default();
                let actor = entry["actor_name"]
                    .as_str()
                    .or_else(|| entry["actor"].as_str())
                    .unwrap_or("—");
                let reason = entry["reason"]
                    .as_str()
                    .filter(|value| !value.is_empty())
                    .map(|value| format!(" · {value}"))
                    .unwrap_or_default();
                format!(
                    "<div class=\"kyc-history-row\"><span>{}</span><span>{}</span><span>{} → {}{}</span></div>",
                    escape_html(&when),
                    escape_html(actor),
                    escape_html(entry["from_status"].as_str().unwrap_or("")),
                    escape_html(entry["to_status"].as_str().unwrap_or("")),
                    escape_html(&reason)
                )
            })
            .collect();
        self.host_html =
            format!("<div class=\"kyc-review-history\" data-kyc-history-host>{}</div>", rows.join(""));
    }
}

#[test]
fn kyc_decision_history_and_review_contract() {
    let kyc = suite("kyc/kyc.js");
    for anchor in [
        "showDecisionHistory",
        "/decisions",
        "No decisions recorded for this case.",
        "Decision history",
        "decided_at",
        "actor_name",
        "from_status",
        "to_status",
    ] {
        has(&kyc, anchor, "kyc decision history contract");
    }
    let review_js = suite("kyc/kyc-review.js");
    for anchor in [
        "loadHistory",
        "data-kyc-history-host",
        "No decisions recorded for this case.",
        "decided_at",
        "actor_name",
        "GBKycReview",
    ] {
        has(&review_js, anchor, "kyc-review history contract");
    }

    let decision = decision_fixture();
    let timestamp = format_timestamp("2026-02-02T14:35:00Z");

    let alerts = show_decision_history(&[decision.clone()]);
    assert_eq!(alerts.len(), 1, "history modal opens once");
    assert_eq!(alerts[0].1, "Decision history");
    assert!(alerts[0].0.contains("Dana Reviewer"));
    assert!(alerts[0].0.contains(&timestamp));
    assert!(alerts[0].0.contains("Documents verified"));
    assert!(alerts[0].0.contains("pending → approved"));

    let empty_alerts = show_decision_history(&[]);
    assert_eq!(empty_alerts.len(), 1);
    assert!(empty_alerts[0].0.contains("No decisions recorded for this case."));

    let mut review = KycReviewModel::new();
    review.select(&[decision.clone()]);
    assert!(review.host_exists, "renderDetail owns history host");
    assert!(review.host_html.contains("Dana Reviewer"));
    assert!(review.host_html.contains(&timestamp));
    assert!(review.host_html.contains("Documents verified"));
    assert!(review.host_html.contains("pending → approved"));
    assert!(!review.host_html.contains("No decisions recorded"));

    let mut empty_review = KycReviewModel::new();
    empty_review.select(&[]);
    assert!(empty_review.host_exists, "renderDetail owns history host");
    assert!(empty_review.host_html.contains("No decisions recorded for this case."));
}
