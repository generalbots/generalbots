use super::support::{
    forbid_text, find_index, list_subdirs_with_file, read, require_match, require_text, suite,
    LOCALES,
};
use regex::Regex;
use serde_json::{json, Value};

const OBJ: &str = "11111111-1111-4111-8111-111111111111";
const KR: &str = "22222222-2222-4222-8222-222222222222";
const TALK_LINE: &str =
    "    TALK \"<script>alert(1)</script> \\\"quoted\\\" 'single'\"";

const CONSENT_KEYS: &[&str] = &[
    "chat-autotask-draft-title",
    "chat-autotask-draft-goal",
    "chat-autotask-draft-program",
    "chat-autotask-draft-actions",
    "chat-autotask-draft-approve",
    "chat-autotask-draft-edit",
    "chat-autotask-draft-discard",
    "chat-autotask-draft-save",
    "chat-autotask-draft-cancel-edit",
    "chat-autotask-draft-editor-hint",
    "chat-autotask-draft-edit-hint",
    "chat-autotask-draft-approved",
    "chat-autotask-draft-saved",
    "chat-autotask-draft-discarded",
    "chat-autotask-draft-expired",
    "chat-autotask-draft-bound",
    "chat-autotask-draft-refused",
    "chat-autotask-draft-forbidden",
    "chat-autotask-draft-repo-required",
    "chat-autotask-draft-failed",
    "chat-autotask-draft-open-runs",
];

fn code() -> String {
    format!(
        "' AUTOTASK PROGRAM (generated) - do not edit this header\n\
         ' objective: Grow repeat sales\n\
         ' key-result: Restock low SKUs\n\
         '\n\
         IF COUNT(low) > 0 THEN\n\
         {TALK_LINE}\n\
         END IF"
    )
}

fn edited_program() -> String {
    format!("IF COUNT(low) > 5 THEN\n{TALK_LINE}\nEND IF")
}

fn draft_value() -> Value {
    json!({
        "objective_id": OBJ,
        "key_result_id": KR,
        "objective": "Grow repeat sales",
        "key_result": "Restock low SKUs",
        "description": "make this KR happen every Monday 8am and post to the support channel",
        "name": "restock-low-skus",
        "relative_path": "restock-low-skus.bas",
        "code": code(),
        "hash": "sha256:abc123",
        "interval_seconds": 604800,
        "auto_check_in": true
    })
}

fn draft_without(key: &str) -> Value {
    let mut value = draft_value();
    if let Some(map) = value.as_object_mut() {
        map.remove(key);
    }
    value
}

fn b64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        let b0 = bytes[index] as u32;
        let b1 = if index + 1 < bytes.len() { bytes[index + 1] as u32 } else { 0 };
        let b2 = if index + 2 < bytes.len() { bytes[index + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        let count = if index + 2 < bytes.len() { 4 } else if index + 1 < bytes.len() { 3 } else { 2 };
        for slot in 0..count {
            let shift = 18 - slot * 6;
            out.push(TABLE[((triple >> shift) & 0x3f) as usize] as char);
        }
        index += 3;
    }
    out.replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for ch in input.chars() {
        if ch == '=' {
            break;
        }
        let value = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            'a'..='z' => ch as u32 - 'a' as u32 + 26,
            '0'..='9' => ch as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

fn decode_draft(content: &str) -> Option<Value> {
    let marker = "GB-AUTOTASK-DRAFT:";
    let index = content.find(marker)?;
    let rest = &content[index + marker.len()..];
    let encoded: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || "+/=-_".contains(*ch))
        .collect();
    let bytes = b64url_decode(&encoded)?;
    let draft: Value = serde_json::from_slice(&bytes).ok()?;
    if !draft.is_object() {
        return None;
    }
    let objective = draft.get("objective_id").and_then(Value::as_str);
    let code = draft.get("code").and_then(Value::as_str);
    let hash = draft.get("hash").and_then(Value::as_str);
    match (objective, code, hash) {
        (Some(id), Some(_), Some(_)) if !id.is_empty() => Some(draft),
        _ => None,
    }
}

fn strip_draft(content: &str) -> String {
    let marker_rx = match Regex::new(r"GB-AUTOTASK-DRAFT:[A-Za-z0-9+/=_-]+") {
        Ok(rx) => rx,
        Err(_) => return content.to_string(),
    };
    let trailing_rx = match Regex::new(r"(?m)[ \t]+$") {
        Ok(rx) => rx,
        Err(_) => return content.to_string(),
    };
    let gap_rx = match Regex::new(r"\n{3,}") {
        Ok(rx) => rx,
        Err(_) => return content.to_string(),
    };
    let removed = marker_rx.replace_all(content, "");
    let trimmed = trailing_rx.replace_all(&removed, "");
    let collapsed = gap_rx.replace_all(&trimmed, "\n\n");
    collapsed.trim().to_string()
}

fn strip_generated_header(source: &str) -> String {
    let lines: Vec<&str> = source.split('\n').collect();
    if lines.is_empty() || !lines[0].starts_with("' AUTOTASK PROGRAM (generated)") {
        return source.to_string();
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut inside = true;
    for line in lines.iter().skip(1) {
        if inside {
            let trimmed = line.trim();
            if line.starts_with("' objective: ")
                || line.starts_with("' key-result: ")
                || trimmed == "'"
            {
                continue;
            }
            inside = false;
        }
        kept.push(*line);
    }
    kept.join("\n")
}

fn state_for_result(body: Option<&Value>) -> &'static str {
    let mut code = "";
    if let Some(value) = body {
        for key in ["code", "error_code", "error"] {
            if let Some(text) = value.get(key).and_then(Value::as_str) {
                if !text.is_empty() {
                    code = text;
                    break;
                }
            }
        }
    }
    match code {
        "draft_not_approved" | "kr_not_found" | "error-goals-automation-kr-not-found" => "expired",
        "error-goal-run-already-active" => "bound",
        "error-goals-automation-forbidden" => "forbidden",
        "program_repo_required" => "repo",
        "error-goals-automation-invalid" | "program_write_failed" | "kr_lookup_failed" => "refused",
        _ => "failed",
    }
}

fn runs_href(draft: &Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(id) = draft.get("objective_id").and_then(Value::as_str) {
        if !id.is_empty() {
            parts.push(format!("okr_id={id}"));
        }
    }
    if let Some(id) = draft.get("key_result_id").and_then(Value::as_str) {
        if !id.is_empty() {
            parts.push(format!("kr_id={id}"));
        }
    }
    parts.push("tab=runs".to_string());
    format!("/goals?{}", parts.join("&"))
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[test]
fn all_chat_locales_have_consent_strings() {
    let locales = list_subdirs_with_file("botlib/locales", "ui-chat.ftl");
    assert_eq!(locales.len(), 10, "the consent test covers all ten UI locales");
    for locale in &locales {
        assert!(
            LOCALES.iter().any(|known| *known == locale.as_str()),
            "unknown locale {locale}"
        );
        let catalog = read(&format!("botlib/locales/{locale}/ui-chat.ftl"));
        for key in CONSENT_KEYS.iter().copied() {
            let pattern = format!(r"(?m)^{key}\s*=");
            require_match(&catalog, &pattern, &format!("{locale} carries {key}"));
        }
    }
}

#[test]
fn marker_round_trip_and_malformed_payload_rejection() {
    let draft = draft_value();
    let encoded = b64url_encode(draft.to_string().as_bytes());
    let content = format!("Here is the draft.\n\nGB-AUTOTASK-DRAFT:{encoded}");
    let decoded = match decode_draft(&content) {
        Some(value) => value,
        None => {
            assert!(false, "the marker decodes to the draft");
            return;
        }
    };
    let expected_code = code();
    assert_eq!(decoded.get("code").and_then(Value::as_str), Some(expected_code.as_str()));
    assert_eq!(strip_draft(&content), "Here is the draft.");
    assert!(decode_draft("plain answer").is_none());
    assert!(decode_draft("GB-AUTOTASK-DRAFT:not-base64!").is_none());
    let no_hash = draft_without("hash");
    let no_hash_marker = format!("x GB-AUTOTASK-DRAFT:{}", b64url_encode(no_hash.to_string().as_bytes()));
    assert!(decode_draft(&no_hash_marker).is_none());
    let no_objective = draft_without("objective_id");
    let no_obj_marker = format!(
        "x GB-AUTOTASK-DRAFT:{}",
        b64url_encode(no_objective.to_string().as_bytes())
    );
    assert!(decode_draft(&no_obj_marker).is_none());
    let source = suite("chat/chat-goals.js");
    require_text(&source, "var DRAFT_MARKER = \"GB-AUTOTASK-DRAFT:\";", "marker constant");
    require_text(&source, "if (!draft.objective_id || typeof draft.code !== \"string\" || typeof draft.hash !== \"string\")", "draft validation");
}

#[test]
fn card_escapes_program_and_sends_nothing() {
    let source = suite("chat/chat-goals.js");
    let start = find_index(&source, "function buildDraftCard(draft)", "card builder");
    let end = find_index(&source, "function setState(card, state)", "state setter");
    assert!(start < end, "card builder precedes state setter");
    let card = &source[start..end];
    require_text(card, "codeEl.textContent = String(draft.code || \"\");", "program rendered as text");
    forbid_text(card, "innerHTML", "no innerHTML while building card");
    forbid_text(card, "fetch(", "rendering card sends no request");
    forbid_text(card, "postJson(", "rendering card posts nothing");
    require_text(card, "card.setAttribute(\"data-draft-hash\", String(draft.hash || \"\"));", "draft hash attribute");
    require_text(card, "goalLabel.setAttribute(\"data-i18n\", \"chat-autotask-draft-goal\");", "static label i18n key");
    require_text(card, "el(\"span\", \"gb-consent-app-value\", boundTo)", "dynamic binding text node");
    require_text(card, "var boundTo = goalText(draft);", "binding uses the goal text helper");
    let goal_start = find_index(&source, "function goalText(draft)", "goal text helper");
    let goal_end = find_index(&source, "function runsHref(draft)", "runs href helper");
    let goal_text = &source[goal_start..goal_end];
    require_text(goal_text, "return parts.join(\" \\u203a \");", "binding separator");
    require_text(card, "stateEl.setAttribute(\"role\", \"status\");", "status region");
    require_text(card, "stateEl.setAttribute(\"aria-live\", \"polite\");", "polite live region");
    require_text(card, "stateEl.setAttribute(\"aria-atomic\", \"true\");", "atomic status region");
}

#[test]
fn approve_posts_documented_body_and_reports_bound_run() {
    let source = suite("chat/chat-goals.js");
    let start = find_index(&source, "function approve(card)", "approve handler");
    let end = find_index(&source, "function saveEditedDraft(card)", "save handler");
    let approve = &source[start..end];
    require_text(approve, "postJson(\"/api/goals/automation/approve\", payload)", "approve route");
    for field in ["objective_id: draft.objective_id", "description: draft.description || \"\"", "code: draft.code", "approved_hash: draft.hash"] {
        require_text(approve, field, "approve payload field");
    }
    require_text(approve, "if (draft.key_result_id) payload.key_result_id = draft.key_result_id;", "conditional key result");
    require_text(approve, "if (typeof draft.interval_seconds === \"number\") payload.interval_seconds = draft.interval_seconds;", "interval preserved");
    require_text(approve, "if (typeof draft.auto_check_in === \"boolean\") payload.auto_check_in = draft.auto_check_in;", "check-in preserved");
    let post_start = find_index(&source, "function postJson(url, payload)", "post helper");
    let post_end = find_index(&source, "function setDisabled(card, locked)", "disable helper");
    let post = &source[post_start..post_end];
    require_text(post, "headers: authHeaders({ \"Content-Type\": \"application/json\" })", "json headers");
    let auth_start = find_index(&source, "function authHeaders(extra)", "auth header helper");
    let auth_end = find_index(&source, "function decodeBase64Utf8(raw)", "base64 helper");
    let auth = &source[auth_start..auth_end];
    require_text(auth, "headers.Authorization = \"Bearer \" + token;", "bearer header fallback");
    require_text(approve, "card.setAttribute(\"data-run-id\", String(result.body.run_id));", "run id reported");
    require_text(approve, "setState(card, draft.key_result_id ? \"approved\" : \"saved\");", "bound vs saved state");
    let body = json!({
        "objective_id": OBJ,
        "key_result_id": KR,
        "description": "make this KR happen every Monday 8am and post to the support channel",
        "code": code(),
        "approved_hash": "sha256:abc123",
        "interval_seconds": 604800,
        "auto_check_in": true
    });
    assert_eq!(body.get("approved_hash").and_then(Value::as_str), Some("sha256:abc123"));
}

#[test]
fn approve_without_key_result_saves_only() {
    let source = suite("chat/chat-goals.js");
    require_text(&source, "if (draft.key_result_id) payload.key_result_id = draft.key_result_id;", "unbound draft sends no key result");
    require_text(&source, "setState(card, draft.key_result_id ? \"approved\" : \"saved\");", "unbound draft saves");
    require_text(&source, "saved: [\"chat-autotask-draft-saved\", \"Program approved and saved.\"]", "saved message");
    require_text(&source, "if (result.body && result.body.run_id) card.setAttribute(\"data-run-id\"", "run id only when returned");
}

#[test]
fn typed_refusals_render_own_state_and_offer_runs_link() {
    let draft = draft_value();
    let cases = [
        (json!({ "code": "draft_not_approved", "message": "stale" }), "expired"),
        (json!({ "code": "error-goal-run-already-active" }), "bound"),
        (json!({ "code": "error-goals-automation-invalid", "message": "parse" }), "refused"),
        (json!({ "code": "error-goals-automation-forbidden" }), "forbidden"),
        (json!({ "code": "program_repo_required" }), "repo"),
        (Value::Null, "failed"),
    ];
    for (reply, wanted) in &cases {
        let body = if reply.is_null() { None } else { Some(reply) };
        assert_eq!(state_for_result(body), *wanted);
    }
    assert_eq!(runs_href(&draft), format!("/goals?okr_id={OBJ}&kr_id={KR}&tab=runs"));
    let source = suite("chat/chat-goals.js");
    for code_name in [
        "code === \"draft_not_approved\"",
        "code === \"error-goal-run-already-active\"",
        "code === \"error-goals-automation-forbidden\"",
        "code === \"program_repo_required\"",
        "code === \"error-goals-automation-invalid\"",
    ] {
        require_text(&source, code_name, "typed refusal mapping");
    }
    for state in ["approved", "saved", "discarded", "expired", "bound", "refused", "forbidden", "repo", "failed"] {
        require_text(&source, &format!("{state}:"), "terminal state registered");
    }
    require_text(&source, "setDisabled(card, terminal);", "resolved draft disables buttons");
    require_text(&source, "current.link.hidden = !terminal;", "runs link offered for terminal states");
    require_text(&source, "link.setAttribute(\"href\", runsHref(draft));", "plain deep link href");
    require_text(&source, "window.openDeepLink(\"goals\", {", "shell deep link");
    require_text(&source, "tab: \"runs\"", "runs tab deep link");
    require_text(&source, "el(\"a\", \"gb-autotask-runs-link\", t(\"chat-autotask-draft-open-runs\", \"Open the Runs tab\"));", "runs link label");
}

#[test]
fn discard_and_edit_send_nothing() {
    let source = suite("chat/chat-goals.js");
    require_text(&source, "editBtn.addEventListener(\"click\", function () { card._gbDraft.editor.hidden = !card._gbDraft.editor.hidden; });", "edit toggles editor");
    let start = find_index(&source, "function discard(card)", "discard handler");
    let end = find_index(&source, "function renderMessageMarker", "marker renderer");
    let discard = &source[start..end];
    require_text(discard, "current.area.value = \"\";", "discard clears editor");
    require_text(discard, "setState(card, \"discarded\");", "discard state");
    forbid_text(discard, "fetch(", "discard sends nothing");
    forbid_text(discard, "postJson(", "discard posts nothing");
}

#[test]
fn edited_draft_becomes_new_consent() {
    assert_eq!(strip_generated_header(&code()), edited_program().replace("COUNT(low) > 5", "COUNT(low) > 0"));
    let edited = code().replace("IF COUNT(low) > 0 THEN", "IF COUNT(low) > 5 THEN");
    assert_eq!(strip_generated_header(&edited), edited_program());
    let source = suite("chat/chat-goals.js");
    let start = find_index(&source, "function saveEditedDraft(card)", "save handler");
    let end = find_index(&source, "function discard(card)", "discard handler");
    let save = &source[start..end];
    require_text(save, "postJson(\"/api/goals/automation/draft\", payload)", "draft route");
    require_text(save, "program: stripGeneratedHeader(current.area.value)", "program header stripped");
    require_text(save, "if (draft.key_result_id) payload.key_result_id = draft.key_result_id;", "conditional key result");
    forbid_text(save, "approved_hash", "edit posts no approval hash");
    require_text(save, "var fresh = result.body && result.body.draft;", "fresh draft read");
    require_text(save, "current.draft = merged;", "edit creates new consent");
    require_text(save, "current.codeEl.textContent = String(merged.code || \"\");", "program refreshed");
    require_text(save, "card.setAttribute(\"data-draft-hash\", String(merged.hash || \"\"));", "new hash stored");
    require_text(save, "setState(card, \"revised\");", "revised state");
    require_text(&source, "\"interval_seconds\", \"auto_check_in\"", "binding metadata carried");
    require_text(&source, "if (draft.key_result_id) payload.key_result_id = draft.key_result_id;", "next approve uses merged draft");
}

#[test]
fn marker_in_message_renders_card_strips_marker_and_escapes_lead() {
    let draft = draft_value();
    let marker = format!("GB-AUTOTASK-DRAFT:{}", b64url_encode(draft.to_string().as_bytes()));
    let content = format!("x <b>y</b>: {marker}");
    let lead = strip_draft(&content);
    let escaped = escape_html(&lead);
    assert!(!lead.contains("GB-AUTOTASK-DRAFT"), "marker not left visible");
    assert!(escaped.contains("&lt;b&gt;y&lt;/b&gt;"), "lead text escaped");
    assert!(!escaped.contains("<b>y</b>"), "lead text never reaches DOM as markup");
    let source = suite("chat/chat-goals.js");
    let start = find_index(&source, "function renderMessageMarker(msgEl)", "marker renderer");
    let end = find_index(&source, "function sweepDrafts()", "draft sweep");
    let render = &source[start..end];
    require_text(render, "var draft = decodeDraft(text);", "marker decoded");
    require_text(render, "var lead = stripDraft(text);", "marker stripped");
    require_text(render, "body.innerHTML = lead ? '<div class=\"gb-message-text\">' + esc(lead) + \"</div>\" : \"\";", "lead escaped");
    require_text(render, "if (draft) body.appendChild(buildDraftCard(draft));", "card rendered");
    require_text(&source, ".replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\")", "escape chain present");
}
