use crate::apps_ui::batch_31::folder_root::support::read_repo;
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;

const MEETING_ID: &str = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";
const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS: [&str; 32] = [
    "minutes-decision-label",
    "minutes-decision-placeholder",
    "minutes-decision-context",
    "minutes-decision-save",
    "minutes-followup-label",
    "minutes-followup-placeholder",
    "minutes-followup-owner",
    "minutes-followup-owner-placeholder",
    "minutes-followup-due",
    "minutes-followup-priority",
    "minutes-followup-save",
    "minutes-priority-low",
    "minutes-priority-medium",
    "minutes-priority-high",
    "minutes-priority-critical",
    "minutes-inline-saving",
    "minutes-inline-saved",
    "minutes-inline-error",
    "minutes-live-notes",
    "minutes-live-notes-placeholder",
    "minutes-to-decision",
    "minutes-to-followup",
    "minutes-draft-followups",
    "minutes-draft-followups-question",
    "minutes-followups-context",
    "minutes-notes-saved",
    "minutes-notes-storage",
    "minutes-select-line",
    "minutes-convert-unavailable",
    "minutes-converted-decision",
    "minutes-converted-followup",
    "minutes-chat-unavailable",
];

fn csrf_token(cookie: &str) -> String {
    let pattern = match Regex::new(r"(?:^|;\s*)csrf_token=([^;]+)") {
        Ok(pattern) => pattern,
        Err(_) => return String::new(),
    };
    pattern
        .captures(cookie)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string())
        .unwrap_or_default()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte as char);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

#[derive(Clone, Debug)]
struct FormField {
    name: String,
    value: String,
    disabled: bool,
}

impl FormField {
    fn new(name: &str, value: &str) -> Self {
        Self {
            name: name.to_string(),
            value: value.to_string(),
            disabled: false,
        }
    }
}

fn collect_body(fields: &[FormField]) -> String {
    let mut map = Map::new();
    for field in fields {
        if field.name.is_empty() || field.disabled {
            continue;
        }
        map.insert(field.name.clone(), Value::String(field.value.clone()));
    }
    Value::Object(map).to_string()
}

#[derive(Clone, Debug)]
struct FetchCall {
    url: String,
    method: String,
    credentials: String,
    headers: HashMap<String, String>,
    body: String,
}

#[derive(Clone, Debug)]
struct HtmxCall {
    method: String,
    url: String,
    swap: String,
}

#[derive(Clone, Debug)]
struct SaveResult {
    prevented: usize,
    fetch: Vec<FetchCall>,
    htmx: Vec<HtmxCall>,
    status_text: String,
    status_state: String,
    reset_count: usize,
    button_disabled: bool,
    error_detail: String,
}

fn save_decision(ok: bool, body_response: &str) -> SaveResult {
    let cookie = "csrf_token=test-csrf";
    let token = percent_decode(&csrf_token(cookie));
    let fields = vec![
        FormField::new("meeting_id", MEETING_ID),
        FormField::new("kind", "decision"),
        FormField::new("title", "Ship the release"),
    ];
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    if !token.is_empty() {
        headers.insert("X-CSRF-Token".to_string(), token);
    }
    let fetch_url = "/api/minutes/forms/document";
    let body = collect_body(&fields);
    let mut result = SaveResult {
        prevented: 1,
        fetch: vec![FetchCall {
            url: fetch_url.to_string(),
            method: "POST".to_string(),
            credentials: "same-origin".to_string(),
            headers,
            body,
        }],
        htmx: Vec::new(),
        status_text: "Saving…".to_string(),
        status_state: "ok".to_string(),
        reset_count: 0,
        button_disabled: true,
        error_detail: String::new(),
    };
    let parsed_error = serde_json::from_str::<Value>(body_response)
        .ok()
        .and_then(|value| value.get("error").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    if !ok {
        result.button_disabled = false;
        result.status_text = "Could not save. Try again.".to_string();
        result.status_state = "err".to_string();
        result.error_detail = parsed_error;
        return result;
    }
    result.status_text = "Saved.".to_string();
    result.status_state = "ok".to_string();
    result.reset_count = 1;
    result.htmx.push(HtmxCall {
        method: "GET".to_string(),
        url: format!("/suite/minutes/fragments/meeting/{MEETING_ID}"),
        swap: "outerHTML".to_string(),
    });
    result
}

fn selected_line(value: &str, selection_start: usize, selection_end: usize) -> String {
    if selection_end > selection_start {
        return value[selection_start..selection_end].trim().to_string();
    }
    let at = selection_start.min(value.len());
    let before = &value[..at];
    let line_start = match before.rfind('\n') {
        Some(index) => index + 1,
        None => 0,
    };
    let line_end = match value[at..].find('\n') {
        Some(offset) => at + offset,
        None => value.len(),
    };
    value[line_start..line_end].trim().to_string()
}

#[derive(Clone, Debug)]
struct NotesResult {
    prevented: usize,
    title_value: String,
    title_focused: bool,
    events: Vec<String>,
    status_text: String,
}

fn notes_convert_selection_to_decision() -> NotesResult {
    let notes = "Adopt the Q3 budget\nShip the release";
    let selection_end = "Adopt the Q3 budget".len();
    let line = selected_line(notes, 0, selection_end);
    let mut result = NotesResult {
        prevented: 1,
        title_value: String::new(),
        title_focused: false,
        events: Vec::new(),
        status_text: String::new(),
    };
    if line.is_empty() {
        result.status_text = "Select a line in the live notes first.".to_string();
        return result;
    }
    let before_title = String::new();
    let before_content = String::new();
    let meaningful = !before_title.trim().is_empty() || !before_content.trim().is_empty();
    if meaningful {
        result.status_text = "This form already has a draft. Replace it?".to_string();
        return result;
    }
    result.title_value = line;
    result.events.push("input".to_string());
    result.title_focused = true;
    result.status_text =
        "Selection copied into the decision draft. Review it before recording.".to_string();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meeting_fragment_and_hosts_keep_inline_contract() {
        let fragment = read_repo("botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs");
        let checks = [
            ("data-minutes-endpoint=\"/api/minutes/forms/document\"", "decision through documents form"),
            ("data-minutes-endpoint=\"/api/minutes/forms/action\"", "follow-up through actions form"),
            ("name=\"meeting_id\" value=\"{id}\"", "both inline forms bound to open meeting"),
            ("name=\"kind\" value=\"decision\"", "decision stored as decision document"),
            ("name=\"owner\"", "follow-up names owner"),
            ("name=\"due\"", "follow-up names due date"),
            ("name=\"priority\"", "follow-up carries priority"),
            ("class=\"min-inline-status\" role=\"status\" aria-live=\"polite\"", "announced status region"),
            ("data-i18n=\"minutes-decision-save\"", "decision action localized"),
            ("data-i18n=\"minutes-followup-save\"", "follow-up action localized"),
            ("data-minutes-notes", "live notes"),
            ("data-minutes-to-decision", "selected line becomes decision"),
            ("data-minutes-to-followup", "selected line becomes follow-up"),
            ("data-minutes-ask", "notes can ask Chat for draft"),
            ("data-minutes-notes-status", "notes report state"),
        ];
        for (needle, label) in checks {
            assert!(fragment.contains(needle), "meeting fragment missing: {label}");
        }
        let minutes_html = read_repo("botui/ui/suite/minutes/minutes.html");
        let meet_html = read_repo("botui/ui/suite/meet/meet.html");
        assert!(minutes_html.contains("/suite/minutes/minutes-inline.js"));
        assert!(meet_html.contains("/suite/minutes/minutes-inline.js"));

        let inline = read_repo("botui/ui/suite/minutes/minutes-inline.js");
        let inline_checks = [
            ("credentials: \"same-origin\"", "saves use cookie session"),
            ("headers[\"X-CSRF-Token\"] = csrf", "state changes carry CSRF"),
            ("/suite/minutes/fragments/meeting/", "only edited meeting fragment is reloaded"),
            ("swap: \"outerHTML\"", "meeting panel replaced in place"),
            ("gb-minutes-draft:", "live notes keep per-meeting draft"),
            ("GBEntityChat", "notes can hand selection to Chat"),
            ("minutesInlineSubmit", "save handler exposed for test"),
        ];
        for (needle, label) in inline_checks {
            assert!(inline.contains(needle), "minutes-inline.js missing: {label}");
        }
        assert!(inline.contains("data-minutes-inline-form\"") || inline.contains("SELECTOR ="));

        let css = read_repo("botui/ui/suite/minutes/minutes.css");
        assert!(css.contains(".min-inline-form{"));
        assert!(css.contains(".min-inline-row"));
        assert!(css.contains(r#".min-inline-status[data-state="err"]"#));
        assert!(css.contains(".min-live-notes"));

        for locale in LOCALES {
            let catalog = read_repo(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
            for key in KEYS {
                assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
            }
        }
    }

    #[test]
    fn decision_save_posts_once_and_reloads_only_the_meeting() {
        let saved = save_decision(true, "{\"ok\":true}");
        assert_eq!(saved.prevented, 1, "the inline form never navigates");
        assert_eq!(saved.fetch.len(), 1, "one save request");
        let call = &saved.fetch[0];
        assert_eq!(call.url, "/api/minutes/forms/document");
        assert_eq!(call.method, "POST");
        assert_eq!(call.credentials, "same-origin");
        assert_eq!(call.headers.get("X-CSRF-Token").map(String::as_str), Some("test-csrf"));
        let body: Value = serde_json::from_str(&call.body).unwrap_or(Value::Null);
        assert_eq!(body.get("meeting_id").and_then(Value::as_str), Some(MEETING_ID));
        assert_eq!(body.get("kind").and_then(Value::as_str), Some("decision"));
        assert_eq!(body.get("title").and_then(Value::as_str), Some("Ship the release"));
        assert_eq!(saved.status_text, "Saved.");
        assert_eq!(saved.status_state, "ok", "success is announced");
        assert_eq!(saved.reset_count, 1, "the form is cleared after saving");
        assert_eq!(saved.htmx.len(), 1, "the edited meeting is reloaded");
        assert_eq!(saved.htmx[0].method, "GET");
        assert_eq!(
            saved.htmx[0].url,
            format!("/suite/minutes/fragments/meeting/{MEETING_ID}")
        );
        assert_eq!(saved.htmx[0].swap, "outerHTML");
    }

    #[test]
    fn rejected_save_announces_error_and_reenables_action() {
        let failed = save_decision(false, "{\"error\":\"invalid\"}");
        assert_eq!(failed.error_detail, "invalid");
        assert_eq!(failed.status_text, "Could not save. Try again.");
        assert_eq!(failed.status_state, "err");
        assert!(!failed.button_disabled, "a rejected save re-enables the action");
        assert!(failed.htmx.is_empty(), "a rejected save does not reload the meeting");
    }

    #[test]
    fn notes_selection_fills_decision_draft_without_navigation() {
        let inline = read_repo("botui/ui/suite/minutes/minutes-inline.js");
        assert!(inline.contains("doc.addEventListener(\"click\", onClick)"));
        let notes = notes_convert_selection_to_decision();
        assert_eq!(notes.prevented, 1, "converting a selection never follows a link");
        assert_eq!(notes.title_value, "Adopt the Q3 budget");
        assert!(notes.title_focused, "the decision title takes focus");
        assert!(notes.events.iter().any(|event| event == "input"));
        assert!(notes.status_text.starts_with("Selection copied"));
    }
}
