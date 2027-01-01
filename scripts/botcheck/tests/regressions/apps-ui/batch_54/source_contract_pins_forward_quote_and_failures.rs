use super::forward_model::{ForwardApp, SourceMessage, DRAFT_KEY, MARKER};
use super::support::{count_occurrences, require_absent, require_match, require_text, suite};
use serde_json::Value;

fn assert_quote_once(html: &str, label: &str) {
    assert!(html.contains(MARKER), "{label}: marker present");
    assert_eq!(
        count_occurrences(html, MARKER),
        1,
        "{label}: selected body appears exactly once"
    );
}

#[test]
fn source_contract_pins_forward_quote_and_failures() {
    let source = suite("mail/modules/01c_mail_forward.js");
    require_text(&source, "function forwardQuoteHtml(message)", "quote builder");
    require_text(
        &source,
        "return text.trim() ? forwardPlainHtml(text) : \"\";",
        "empty original returns empty quote",
    );
    require_text(&source, "function forwardPlainHtml(text)", "plain text escaping");
    require_text(&source, "function forwardSourceFailed(message)", "source failure predicate");
    require_text(
        &source,
        "message.getAttribute(\"aria-busy\") === \"true\"",
        "busy message is a load failure",
    );
    require_text(
        &source,
        "function showForwardLoadFailure(button, message)",
        "failure panel builder",
    );
    require_text(
        &source,
        "panel.className = \"mail-forward-load-error\";",
        "failure class",
    );
    require_text(&source, "panel.setAttribute(\"role\", \"status\");", "failure role");
    require_text(
        &source,
        "panel.setAttribute(\"aria-live\", \"polite\");",
        "failure aria-live",
    );
    require_text(
        &source,
        "panel.setAttribute(\"data-mail-forward-load-error\", \"1\");",
        "failure marker",
    );
    require_text(
        &source,
        "retry.setAttribute(\"data-mail-forward-retry\", \"1\");",
        "retry control",
    );
    require_text(
        &source,
        "cancel.setAttribute(\"data-mail-forward-cancel\", \"1\");",
        "cancel control",
    );
    require_text(
        &source,
        "if (forwardSourceFailed(message)) {",
        "failed forward stops before openCompose",
    );
    require_text(
        &source,
        "showForwardLoadFailure(button, message);",
        "shows retry/cancel instead of empty forward",
    );
    require_text(&source, "window.openCompose();", "composer opened once for success");
    require_text(
        &source,
        "window.GBRecipientChips.setValues({ to: \"\", cc: \"\", bcc: \"\" });",
        "forward clears recipients",
    );
    require_text(&source, "subject.value = meta.subject;", "subject copied verbatim");
    require_text(&source, "thread.value = \"\";", "forward clears thread id");
    require_text(&source, "<p class=\"mail-forward-heading\">", "quote heading");
    require_text(
        &source,
        "<blockquote class=\"mail-forward-quote\">",
        "removable quote block",
    );
    require_text(&source, "data-mail-forward-empty=\"1\"", "explicit empty original block");
    require_text(
        &source,
        "mail-forward-attachments-unnamed",
        "unnamed attachment explanation",
    );
    require_text(
        &source,
        "mail-forward-attachments\", \"Attachments: {value}\"",
        "attachment filename fact",
    );
    require_text(
        &source,
        "event.stopImmediatePropagation();",
        "forward claims click before legacy handler",
    );
    require_text(&source, "event.preventDefault();", "forward prevents default");
    require_text(&source, "data-forward-attachments", "thread attachment names attr");
    require_text(
        &source,
        "data-forward-has-attachments",
        "thread attachment presence attr",
    );

    let compose = suite("mail/modules/01_compose.js");
    require_text(
        &compose,
        "\"compose-in-reply-to\", \"compose-body-hidden\"",
        "compose reset clears thread and hidden body",
    );
    require_text(&compose, "if (body) body.innerHTML = \"\";", "compose reset clears body");
    require_text(
        &compose,
        "window.GBMailDraftAttachments.reset();",
        "compose reset clears attachments",
    );
    require_text(
        &compose,
        "subject: (document.getElementById(\"compose-subject\") || {}).value || \"\",",
        "send payload includes subject",
    );
    require_text(
        &compose,
        "body: hiddenBody ? hiddenBody.value || \"\" : \"\",",
        "send payload includes hidden body",
    );
    let drafts = suite("mail/modules/02b_drafts.js");
    require_text(
        &drafts,
        "if (!result || !result.durable) return result;",
        "minimize closes only after durable save",
    );
    require_text(&drafts, "function forget()", "send clears stored draft");
    require_text(
        &drafts,
        "window.localStorage.setItem(draftKey(), JSON.stringify(data));",
        "local draft copy stored",
    );
    require_match(&drafts, r"body:\s*bodyHtml\(\)", "draft snapshot stores composer body");
}

#[test]
fn reader_forward_quotes_selected_message_into_draft_and_send() {
    let mut app = ForwardApp::new(SourceMessage::default_thread());
    app.to = "stale@example.com".to_string();
    app.cc = "stale-cc@example.com".to_string();
    app.bcc = "stale-bcc@example.com".to_string();
    app.subject = "Old draft".to_string();
    app.thread = "<old@example.com>".to_string();
    app.body = "<p>old draft body</p>".to_string();
    let before = app.source.snapshot();
    let event = app.forward();
    assert_eq!(event.prevented, 1, "Forward is claimed before legacy handler");
    assert!(event.stopped, "legacy forward handler cannot reopen empty composer");
    assert_eq!(app.legacy_calls, 0, "no second forward handler runs");
    assert_eq!(app.shows, 1, "composer opens once");
    assert_eq!(app.subject, "Budget", "subject carried verbatim");
    let html = app.body.clone();
    assert_quote_once(&html, "reader forward");
    require_text(&html, "mail-forward-quote", "original is removable quote block");
    require_text(&html, "Forwarded message", "quote identifies forwarded message");
    require_text(&html, "ana@example.com", "quote names original sender");
    require_text(&html, "Dec 14, 2026 10:24", "quote carries original date");
    require_text(&html, "Subject: Budget", "quote carries original subject");
    require_absent(&html, r"old draft body", "previous draft body is gone");
    assert!(
        app.to.is_empty() && app.cc.is_empty() && app.bcc.is_empty(),
        "To/Cc/Bcc start empty"
    );
    assert!(app.thread.is_empty(), "forward does not keep original Message-ID");
    assert!(
        app.pending_attachments.is_empty(),
        "previous draft attachments not forwarded"
    );
    assert_eq!(app.source.snapshot(), before, "building quote does not mutate source");

    app.to = "new@example.com".to_string();
    app.save_draft();
    assert_eq!(app.saves.len(), 1, "one draft save");
    let draft = app.saves[0].clone();
    assert_eq!(draft["subject"], "Budget");
    let draft_body = draft["body"].as_str().unwrap_or("");
    assert_quote_once(draft_body, "saved draft");
    require_text(draft_body, "mail-forward-quote", "saved draft keeps quote block");
    require_text(draft_body, "Forwarded message", "saved draft keeps quote heading");
    assert!(
        draft["attachments"]
            .as_array()
            .map(|items| items.is_empty())
            .unwrap_or(false),
        "draft carries no inherited file"
    );
    assert_eq!(draft_body, app.body.as_str(), "saved draft snapshot is composer body");
    assert_eq!(app.store.len(), 1, "one local draft key");
    if let Some(raw) = app.store.get(DRAFT_KEY) {
        let parsed: Value = serde_json::from_str(raw).unwrap_or_else(|error| { assert!(false, "local draft json: {error:?}"); unreachable!() });
        assert_eq!(parsed["body"].as_str(), Some(draft_body));
    }
    app.submit();
    assert_eq!(app.sends.len(), 1, "one send request");
    let payload = app.sends[0].clone();
    assert_eq!(payload["subject"], "Budget");
    let payload_body = payload["body"].as_str().unwrap_or("");
    assert_quote_once(payload_body, "send payload");
    require_text(payload_body, "Forwarded message", "request carries quoted block");
    assert_eq!(app.source.snapshot(), before, "sending does not mutate source either");
}

#[test]
fn inbox_and_thread_forwards_name_original_attachments() {
    let mut inbox = SourceMessage::default_thread();
    inbox.view = "inbox";
    inbox.from = "ana@example.com".to_string();
    inbox.inbox_attachments = vec!["report.pdf".to_string(), "budget.xlsx".to_string()];
    let mut app = ForwardApp::new(inbox);
    let before = app.source.snapshot();
    app.forward();
    assert_eq!(app.subject, "Budget");
    assert_quote_once(&app.body, "inbox forward");
    require_text(
        &app.body,
        "Attachments: report.pdf, budget.xlsx",
        "single message names files",
    );
    assert!(app.to.is_empty() && app.cc.is_empty() && app.bcc.is_empty());
    assert_eq!(app.source.snapshot(), before, "inbox view not mutated");
    app.to = "new@example.com".to_string();
    app.submit();
    let payload = &app.sends[0];
    assert_eq!(payload["subject"], "Budget");
    let body = payload["body"].as_str().unwrap_or("");
    assert_quote_once(body, "inbox send");
    require_text(body, "mail-forward-quote", "inbox request carries quote block");

    let mut thread = SourceMessage::default_thread();
    thread.thread_attachments = Some(vec!["report.pdf".to_string(), "budget.xlsx".to_string()]);
    thread.thread_has_attachments = true;
    let mut app = ForwardApp::new(thread);
    app.forward();
    require_text(
        &app.body,
        "Attachments: report.pdf, budget.xlsx",
        "thread names server-rendered files",
    );
    assert!(
        !app.body.contains("old-draft.pdf"),
        "previous draft file not named"
    );
    assert_quote_once(&app.body, "thread attachment forward");
    app.to = "new@example.com".to_string();
    app.submit();
    let body = app.sends[0]["body"].as_str().unwrap_or("");
    require_text(
        body,
        "Attachments: report.pdf, budget.xlsx",
        "outgoing thread forward lists files",
    );
    assert!(!body.contains("old-draft.pdf"));

    let mut unnamed = SourceMessage::default_thread();
    unnamed.thread_has_attachments = true;
    let mut app = ForwardApp::new(unnamed);
    app.forward();
    require_text(
        &app.body,
        "Attachments: included (file names unavailable)",
        "unnamed thread attachment stated",
    );
    assert!(!app.body.contains("mail-forward-attachments"));
}

#[test]
fn middle_message_empty_plain_subject_and_formatted_originals() {
    let mut middle = SourceMessage::default_thread();
    middle.adjacent = vec![
        "OLDER-ADJACENT old decision".to_string(),
        "NEWER-ADJACENT later reply".to_string(),
    ];
    let mut app = ForwardApp::new(middle);
    app.forward();
    assert_quote_once(&app.body, "middle message");
    assert!(!app.body.contains("OLDER-ADJACENT") && !app.body.contains("NEWER-ADJACENT"));

    let mut empty = SourceMessage::default_thread();
    empty.subject = String::new();
    empty.body_text = String::new();
    let mut app = ForwardApp::new(empty);
    app.forward();
    assert_eq!(app.subject, "", "empty subject stays empty verbatim");
    require_text(&app.body, "data-mail-forward-empty", "empty original marked");
    require_text(&app.body, "no text body", "empty explanation visible");
    assert_eq!(app.shows, 1, "genuinely empty original not a load failure");

    let mut whitespace = SourceMessage::default_thread();
    whitespace.body_text = "   \n\t ".to_string();
    let mut app = ForwardApp::new(whitespace);
    app.forward();
    require_text(&app.body, "data-mail-forward-empty", "whitespace-only treated empty");

    let mut literal = SourceMessage::default_thread();
    literal.body_text = "Use <b>care</b> and <img src=x onerror=alert(1)>".to_string();
    let mut app = ForwardApp::new(literal);
    app.forward();
    require_text(&app.body, "&lt;b&gt;care&lt;/b&gt;", "literal tags escaped");
    assert!(!app.body.contains("<b>care"), "no injected emphasis");
    assert!(!app.body.contains("<img"), "no injected image");

    for subject in ["Fwd: Budget", "AW: Budget"] {
        let mut prefixed = SourceMessage::default_thread();
        prefixed.subject = subject.to_string();
        let mut app = ForwardApp::new(prefixed);
        app.forward();
        assert_eq!(app.subject, subject, "existing prefix preserved verbatim");
        assert_quote_once(&app.body, "prefixed subject");
    }

    let mut formatted = SourceMessage::default_thread();
    formatted.plain = false;
    formatted.body_text = String::new();
    formatted.body_html = format!("<p>{MARKER} approved</p><script>alert(1)</script>");
    let mut app = ForwardApp::new(formatted);
    app.forward();
    assert_quote_once(&app.body, "formatted original");
    require_text(&app.body, "approved", "formatted text survives");
    assert!(!app.body.contains("<script"), "quote is text not executable markup");
}

#[test]
fn load_failure_offers_retry_or_cancel_and_reply_is_untouched() {
    let mut missing = SourceMessage::default_thread();
    missing.has_body = false;
    missing.body_text = String::new();
    let mut app = ForwardApp::new(missing);
    app.forward();
    assert_eq!(app.shows, 0, "no composer opens with empty forward");
    assert!(app.sends.is_empty(), "nothing sent");
    let panel = app.failure.clone().unwrap_or_else(|| { assert!(false, "failure panel exists"); unreachable!() });
    assert_eq!(panel.role, "status");
    assert_eq!(panel.aria_live, "polite");
    assert_eq!(panel.load_error, "1");
    assert!(panel.class.contains("mail-forward-load-error"));
    assert!(!panel.text.is_empty());
    assert!(panel.retry && panel.cancel, "both Retry and Cancel offered");
    app.retry_click();
    assert_eq!(app.shows, 0, "failed Retry still does not open composer");
    assert!(app.failure.is_some(), "failure stays for another Retry or Cancel");
    app.restore_body();
    app.retry_click();
    assert_eq!(app.shows, 1, "Retry opens composer once body exists");
    assert_quote_once(&app.body, "retry forward");
    assert!(app.failure.is_none(), "successful Retry clears failure panel");

    let mut missing = SourceMessage::default_thread();
    missing.has_body = false;
    let mut app = ForwardApp::new(missing);
    app.forward();
    app.cancel_click();
    assert_eq!(app.shows, 0, "Cancel leaves composer closed");
    assert!(app.sends.is_empty(), "Cancel sends nothing");
    assert!(app.failure.is_none(), "Cancel removes failure panel");

    let mut busy = SourceMessage::default_thread();
    busy.has_body = false;
    busy.aria_busy = true;
    let mut app = ForwardApp::new(busy);
    app.forward();
    assert_eq!(app.shows, 0, "aria-busy message does not open composer");
    assert!(app.failure.is_some(), "busy message shows Retry/Cancel state");

    let mut app = ForwardApp::new(SourceMessage::default_thread());
    app.to = "ana@example.com".to_string();
    app.subject = "Re: Budget".to_string();
    app.body = "<p>reply text</p>".to_string();
    let event = app.click_reply();
    assert_eq!(event.prevented, 0, "forward handler leaves Reply to reply handler");
    assert!(!event.stopped, "forward handler does not swallow Reply");
    assert_eq!(app.legacy_calls, 1, "reply handler still receives click");
    assert_eq!(app.subject, "Re: Budget", "Reply keeps subject");
    assert_eq!(app.body, "<p>reply text</p>", "Reply keeps body");
    assert_eq!(app.shows, 0, "forward handler did not open composer");
}
