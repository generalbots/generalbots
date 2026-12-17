use super::attachment_model::MailComposer;
use super::support::{base64_encode, require_match, require_text, suite};
use serde_json::Value;

const ORIGINAL_BYTES: &[u8] = b"SYNTHETIC-ORIGINAL";
const REPLY_BYTES: &[u8] = b"SYNTHETIC-REPLY";

fn attachment_names(payload: &Value) -> Vec<String> {
    payload
        .get("attachments")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("filename").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn compose_then_minimize(app: &mut MailComposer) {
    app.start_message(
        "test@example.invalid",
        "Original",
        "",
        "<p>Original body</p>",
    );
    app.pick("original.txt", ORIGINAL_BYTES);
    assert_eq!(app.files.len(), 1, "A receives original.txt");
    assert!(app.chips.iter().any(|chip| chip == "original.txt"));
    app.minimize();
    assert!(!app.modal_open, "Minimize closes A after durable save");
    assert!(app.draft_snapshot().is_some(), "A keeps a local draft snapshot");
}

#[test]
fn source_contract_pins_session_and_conversation_ownership() {
    let compose = suite("mail/modules/01_compose.js");
    require_text(&compose, "resetComposeModel();", "openCompose resets composer model");
    require_text(
        &compose,
        "window.GBMailDraftAttachments.reset();",
        "composer reset replaces attachment session",
    );
    require_text(
        &compose,
        "window.__mailPendingAttachments = [];",
        "fallback pending list cleared",
    );
    require_text(
        &compose,
        "var files = window.GBMailDraftAttachments &&",
        "send reads attachment module",
    );
    require_text(
        &compose,
        "window.GBMailDraftAttachments.claim()",
        "send claims active session files",
    );
    require_text(
        &compose,
        "if (attachments.length) payload.attachments = attachments;",
        "empty attachment list omitted",
    );

    let attachments = suite("mail/modules/02a_drafts_attachments.js");
    require_text(
        &attachments,
        "var SESSION_GLOBAL = \"__mailAttachmentSession\";",
        "session global named",
    );
    require_text(&attachments, "function conversationId()", "conversation identity helper");
    require_text(
        &attachments,
        "file.__mailAttachmentSession = session.id;",
        "file stamped with session",
    );
    require_text(
        &attachments,
        "file.__mailConversation = conversation",
        "file stamped with conversation",
    );
    require_text(
        &attachments,
        "if (owner && owner !== session.id)",
        "foreign session dropped",
    );
    require_text(
        &attachments,
        "if (source !== undefined && String(source) !== conversation)",
        "foreign conversation dropped",
    );
    require_text(
        &attachments,
        "A file from another conversation was not added.",
        "drop message explains why",
    );
    require_text(
        &attachments,
        "if (item.conversation !== undefined &&",
        "restore checks conversation metadata",
    );
    require_text(
        &attachments,
        "dropped.push(String(item.name));",
        "foreign restore recorded",
    );
    require_text(
        &attachments,
        "if (dropped.length) announce(dropMessage(dropped));",
        "foreign restore announces",
    );
    require_text(
        &attachments,
        "if (window.__mailPendingAttachments !== session.files)",
        "detached list replaced",
    );
    require_text(&attachments, "function resetAttachments()", "reset replaces composer session");
    require_text(&attachments, "makeSession([]);", "reset starts a fresh empty session");
    require_text(
        &attachments,
        "item.conversation = file.__mailConversation !== undefined",
        "snapshot records conversation",
    );
    require_match(
        &attachments,
        r"function stamp\(file, session, conversation\)",
        "stamp helper exists",
    );

    let panels = suite("mail/modules/02_panels_compose.js");
    require_text(
        &panels,
        "window.GBMailDraftAttachments.add(files);",
        "picker adds into active session",
    );
    require_text(
        &panels,
        "return window.GBMailDraftAttachments.files();",
        "chip list uses active session",
    );

    let drafts = suite("mail/modules/02b_drafts.js");
    require_text(
        &drafts,
        "window.GBMailDraftAttachments.restore(data.attachments);",
        "draft apply restores attachments",
    );
    require_text(&drafts, "GBMailDraftAttachments.reset", "draft apply resets stale attachments first");
    require_text(
        &drafts,
        "if (!result || !result.durable) return result;",
        "Minimize closes only when durable",
    );
}

#[test]
fn reply_b_starts_empty_and_sends_only_its_own_file() {
    let mut app = MailComposer::new();
    app.start_message(
        "test@example.invalid",
        "Original",
        "",
        "<p>Original body</p>",
    );
    app.pick("original.txt", ORIGINAL_BYTES);
    assert_eq!(app.files.len(), 1);
    assert!(app.chips.iter().any(|chip| chip == "original.txt"));
    app.minimize();
    assert!(!app.modal_open);
    assert!(app.draft_snapshot().is_some());

    app.start_message(
        "qa@example.invalid",
        "Budget",
        "message-B",
        "<p>My reply</p>",
    );
    assert!(app.files.is_empty(), "Reply B inherits no pending attachments");
    assert!(app.chips.is_empty(), "Reply B inherits no attachment chips");
    app.pick("B.pdf", REPLY_BYTES);
    assert_eq!(app.files.len(), 1);
    assert_eq!(app.files[0].name, "B.pdf");
    app.submit();
    assert_eq!(app.sends.len(), 1, "Reply B sent once");
    let payload = app.sends[0].clone();
    assert_eq!(payload["subject"], "Budget");
    let names = attachment_names(&payload);
    assert_eq!(names, vec!["B.pdf".to_string()], "only B.pdf reaches outgoing request");
    let encoded = payload["attachments"][0]["content_base64"]
        .as_str()
        .unwrap_or("");
    assert_eq!(encoded, base64_encode(REPLY_BYTES), "reply carries B.pdf bytes");
}

#[test]
fn reply_all_and_forward_b_start_empty() {
    let mut app = MailComposer::new();
    compose_then_minimize(&mut app);
    app.start_message(
        "qa@example.invalid, team@example.invalid",
        "Budget",
        "message-B",
        "<p>Reply all</p>",
    );
    assert!(app.files.is_empty(), "Reply all inherits no pending attachments");
    assert!(app.chips.is_empty(), "Reply all inherits no attachment chips");
    app.submit();
    assert_eq!(app.sends.len(), 1);
    assert!(app.sends[0]["attachments"]
        .as_array()
        .map(|items| items.is_empty())
        .unwrap_or(true));

    app.start_message("", "Fwd: Budget", "", "<p>Forwarded body</p>");
    assert!(app.files.is_empty(), "Forward inherits no pending attachments");
    assert!(app.chips.is_empty(), "Forward inherits no attachment chips");
}

#[test]
fn restoring_a_separately_rehydrates_original_once() {
    let mut app = MailComposer::new();
    compose_then_minimize(&mut app);
    app.start_message(
        "qa@example.invalid",
        "Budget",
        "message-B",
        "<p>My reply</p>",
    );
    assert!(app.files.is_empty(), "B is clean before restoring A");
    app.open_compose();
    app.pump();
    assert_eq!(app.files.len(), 1, "A restored with original.txt once");
    assert_eq!(app.files[0].name, "original.txt");
    assert_eq!(
        app.chips.iter().filter(|chip| *chip == "original.txt").count(),
        1,
        "exactly one chip shown"
    );
    assert_eq!(app.files[0].bytes.len(), ORIGINAL_BYTES.len());
    app.submit();
    let payload = &app.sends[0];
    let names = attachment_names(payload);
    assert_eq!(names, vec!["original.txt".to_string()]);
    assert_eq!(
        payload["attachments"][0]["content_base64"].as_str().unwrap_or(""),
        base64_encode(ORIGINAL_BYTES)
    );
}

#[test]
fn restoring_a_into_reply_b_drops_file_with_message() {
    let mut app = MailComposer::new();
    compose_then_minimize(&mut app);
    let snapshot = app.draft_snapshot().unwrap_or_else(|| { assert!(false, "A snapshot"); unreachable!() });
    assert_eq!(
        snapshot["attachments"]
            .as_array()
            .map(|items| items.len())
            .unwrap_or(0),
        1,
        "A snapshot kept original.txt"
    );
    app.start_message(
        "qa@example.invalid",
        "Budget",
        "message-B",
        "<p>My reply</p>",
    );
    let attachments = snapshot["attachments"].clone();
    app.restore_attachments(&attachments);
    assert!(app.files.is_empty(), "foreign file not added in B");
    assert!(app.chips.is_empty(), "no chip appears for foreign file");
    assert!(
        app.draft_state.contains("another conversation"),
        "reader told why file was not added: {}",
        app.draft_state
    );
    app.pick("B.pdf", REPLY_BYTES);
    app.submit();
    assert_eq!(attachment_names(&app.sends[0]), vec!["B.pdf".to_string()]);
}

#[test]
fn late_read_from_session_a_cannot_enter_b_payload() {
    let mut app = MailComposer::new();
    app.start_message(
        "test@example.invalid",
        "Original",
        "",
        "<p>Original body</p>",
    );
    let old_session = app.session_id.clone();
    app.pick("original.txt", ORIGINAL_BYTES);
    app.minimize();
    app.start_message(
        "qa@example.invalid",
        "Budget",
        "message-B",
        "<p>My reply</p>",
    );
    app.push_late("original.txt", ORIGINAL_BYTES, &old_session, "");
    app.submit();
    let payload = &app.sends[0];
    assert!(
        payload["attachments"]
            .as_array()
            .map(|items| items.is_empty())
            .unwrap_or(true),
        "late A file dropped from B payload"
    );
    assert!(
        app.notices.iter().any(|notice| {
            notice.message.contains("another conversation") && notice.kind == "warning"
        }),
        "drop names why late file was not sent"
    );
}
