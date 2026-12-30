use serde_json::{json, Value};

use super::mail_smart_reply::{extract_source_id, MailEnv};
use super::support::{require_text, suite};

#[test]
fn smart_reply_static_contract() {
    let compose = suite("mail/modules/01_compose.js");
    require_text(&compose, "function resetComposeModel()", "compose model reset");
    require_text(&compose, "payload.in_reply_to = thread.value.trim();", "send payload keeps thread");
    let smart = suite("mail/modules/05a_smart_reply.js");
    require_text(&smart, "function rememberSource(source)", "source snapshot stored");
    require_text(&smart, "mail-smart-reply-stale", "stale chip message");
    require_text(&smart, "!reply.isCurrent(source)", "stale source check");
    require_text(&smart, "showSuggestions(container, prepared.suggestions, true, source)", "fallback templates");
    require_text(&smart, "/api/ai/generate-reply", "suggestions endpoint");
    require_text(&smart, "window.useSmartReply = use;", "chip handler exported");
    let reply = suite("mail/modules/05b_mail_reply.js");
    require_text(&reply, "function sourceFromView", "reply captures message snapshot");
    require_text(&reply, "function isCurrent(source)", "reply freshness check");
    require_text(&reply, "function viewSignature(view)", "reply signature check");
    require_text(&reply, "function boundTo(source)", "composer binding check");
    require_text(&reply, "mail-smart-reply-ready", "ready announcement key");
    let extras = suite("mail/modules/05_init_extras.js");
    require_text(&extras, "window.useSmartReply = useSmartReply;", "useSmartReply exported");
    require_text(&extras, "window.GBMailReply.beginFromButton(button)", "reply button delegation");
}

#[test]
fn smart_reply_context_and_stale_chips() {
    let mut env = MailEnv::boot(false);
    env.click_reply("A");
    let ordinary_account = env.fields.account.clone();
    let ordinary_to = env.fields.to.clone();
    let ordinary_subject = env.fields.subject.clone();
    let ordinary_thread = env.fields.in_reply_to.clone();
    assert_eq!(ordinary_account, "acct-1", "ordinary Reply selects sending account");
    assert_eq!(ordinary_to, "ana@example.invalid", "ordinary Reply addresses sender");
    assert_eq!(ordinary_subject, "Meeting", "ordinary Reply keeps subject");
    assert_eq!(ordinary_thread, "msg-42", "ordinary Reply keeps Message-ID");
    env.submit();
    let ordinary_payload = match env.send_calls.first() {
        Some(value) => value.clone(),
        None => {
            assert!(false, "ordinary reply submitted");
            json!({})
        }
    };
    assert_eq!(
        ordinary_payload.get("account_id").and_then(Value::as_str),
        Some("acct-1"),
        "ordinary payload account"
    );
    assert_eq!(
        ordinary_payload.get("to").and_then(Value::as_str),
        Some("ana@example.invalid"),
        "ordinary payload recipient"
    );
    assert_eq!(
        ordinary_payload.get("subject").and_then(Value::as_str),
        Some("Meeting"),
        "ordinary payload subject"
    );
    assert_eq!(
        ordinary_payload.get("in_reply_to").and_then(Value::as_str),
        Some("msg-42"),
        "ordinary payload thread"
    );

    let mut env = MailEnv::boot(false);
    env.load_smart_replies("A");
    let source_id = extract_source_id(env.smart_html("A"), "Tuesday works");
    assert!(!source_id.is_empty(), "rendered suggestion captures source message");
    env.use_smart_reply("Tuesday works", &source_id);
    assert_eq!(env.fields.account, ordinary_account, "suggestion uses same account");
    assert_eq!(env.fields.to, ordinary_to, "suggestion addresses same sender");
    assert_eq!(env.fields.subject, ordinary_subject, "suggestion keeps subject");
    assert_eq!(env.fields.in_reply_to, ordinary_thread, "suggestion keeps thread metadata");
    assert_eq!(env.body, "Tuesday works", "suggestion text placed in editor");
    assert_eq!(
        env.status, "Resposta para Ana pronta para revisar",
        "ready announcement names bound recipient"
    );
    assert_eq!(env.send_calls.len(), 0, "choosing suggestion never sends automatically");
    env.submit();
    let suggested_payload = match env.send_calls.first() {
        Some(value) => value.clone(),
        None => {
            assert!(false, "suggested reply submitted");
            json!({})
        }
    };
    assert_eq!(
        suggested_payload.get("account_id"),
        ordinary_payload.get("account_id"),
        "suggested payload account matches Reply"
    );
    assert_eq!(suggested_payload.get("to"), ordinary_payload.get("to"), "recipient matches");
    assert_eq!(
        suggested_payload.get("subject"),
        ordinary_payload.get("subject"),
        "subject matches"
    );
    assert_eq!(
        suggested_payload.get("in_reply_to"),
        ordinary_payload.get("in_reply_to"),
        "thread matches"
    );
    assert!(
        matches!(
            suggested_payload.get("body").and_then(Value::as_str),
            Some(body) if body.contains("Tuesday works")
        ),
        "submitted suggested reply includes chosen text"
    );

    let mut env = MailEnv::boot(false);
    env.reply_response.clear();
    env.fetch_ok = false;
    env.load_smart_replies("A");
    let fallback_html = env.smart_html("A").to_string();
    let fallback_id = extract_source_id(&fallback_html, "The proposed time works for me.");
    assert!(fallback_html.contains("Reply templates"), "local templates rendered as fallback");
    assert!(!fallback_id.is_empty(), "local template captures source message");
    env.use_smart_reply("The proposed time works for me.", &fallback_id);
    assert_eq!(env.fields.to, "ana@example.invalid", "local template sender");
    assert_eq!(env.fields.subject, "Meeting", "local template subject");
    assert_eq!(env.fields.in_reply_to, "msg-42", "local template thread");
    assert_eq!(env.body, "The proposed time works for me.", "local template fills editor");

    let mut env = MailEnv::boot(true);
    env.load_smart_replies("A");
    env.add_view("B", "Other", "bob@example.invalid", "msg-99");
    env.current_view = "B".to_string();
    env.fields.to = "draft@example.invalid".to_string();
    env.fields.subject = "Draft subject".to_string();
    env.body = "Keep my draft".to_string();
    env.resolve_pending();
    let stale_id = extract_source_id(env.smart_html("A"), "Tuesday works");
    assert!(!stale_id.is_empty(), "loaded suggestion references original message");
    env.use_smart_reply("Tuesday works", &stale_id);
    assert!(
        env.smart_html("A").contains("A mensagem mudou. Escolha uma resposta novamente."),
        "stale chip explains message changed"
    );
    assert_eq!(env.body, "Keep my draft", "stale chip keeps current draft body");
    assert_eq!(env.fields.to, "draft@example.invalid", "stale chip leaves draft recipient");
    assert_eq!(env.fields.subject, "Draft subject", "stale chip leaves draft subject");
    assert_eq!(env.status, "", "no ready announcement for stale chip");

    let mut env = MailEnv::boot(false);
    env.load_smart_replies("A");
    let same_view_id = extract_source_id(env.smart_html("A"), "Tuesday works");
    if let Some(view) = env.view_mut("A") {
        view.body = "The meeting moved to Wednesday.".to_string();
    }
    env.reset_fields();
    env.body = "Existing draft".to_string();
    env.use_smart_reply("Tuesday works", &same_view_id);
    assert!(
        env.smart_html("A").contains("A mensagem mudou. Escolha uma resposta novamente."),
        "body change invalidates chip"
    );
    assert_eq!(env.body, "Existing draft", "draft kept after in-place change");
}
