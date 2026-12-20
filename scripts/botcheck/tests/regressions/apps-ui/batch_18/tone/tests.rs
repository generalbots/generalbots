use super::super::support::{compiled_regex, load};
use super::*;
use serde_json::{json, Value};

fn sensitive_capabilities() -> Capabilities {
    Capabilities { tone_edits: false, tracking: false, notifications: false }
}

#[test]
fn tone_hidden_and_tracking_off_when_capability_missing() {
    let ui = ToneUi::boot(ToneOptions {
        capabilities_status: 403,
        capabilities: sensitive_capabilities(),
        ..ToneOptions::default()
    });
    assert!(ui.tone_bar_hidden, "the tone bar is hidden without the capability");
    assert!(ui.track_disabled && !ui.track_checked, "tracking is disabled and off");
    assert!(ui.disclosure_disabled, "the disclosure is disabled");
    assert!(ui.notify_disabled, "notifications are disabled");
}

#[test]
fn tracking_notifications_stay_off_until_sender_opts_in() {
    let mut ui = ToneUi::boot(ToneOptions::default());
    assert!(!ui.tone_bar_hidden, "the tone bar is shown when tone edits are permitted");
    assert!(!ui.track_disabled, "tracking is permitted");
    assert!(!ui.track_checked, "tracking is off by default");
    assert!(ui.disclosure_disabled, "the disclosure waits for tracking");
    assert!(ui.notify_disabled, "notifications wait for tracking");
    ui.set_tracking_checked(true);
    assert!(!ui.disclosure_disabled, "the disclosure follows tracking");
    assert!(!ui.notify_disabled, "notifications follow tracking");
    ui.set_tracking_checked(false);
    assert!(ui.notify_disabled, "turning tracking off disables notifications again");
    assert!(!ui.notify_checked, "turning tracking off unchecks notifications");
    assert!(ui.disclosure_disabled, "turning tracking off disables the disclosure again");
    assert!(!ui.disclosure_checked, "turning tracking off unchecks the disclosure");
}

#[test]
fn rewrite_is_reviewable_diff_only_apply_writes_and_undo_reverts() {
    let mut ui = ToneUi::boot(ToneOptions {
        refine_body: Some(json!({
            "after": "<p>Hi <team> &amp; all</p>",
            "diff": [
                { "kind": "delete", "text": "Hello" },
                { "kind": "insert", "text": "Hi <team>" },
            ],
            "protected": [{ "kind": "link", "count": 1 }],
            "used_ai": false,
        })),
        ..ToneOptions::default()
    });
    ui.body_html = "<p>Hello team</p>".to_string();
    ui.review();
    assert_eq!(ui.body_html, "<p>Hello team</p>", "review never changes the draft");
    assert_eq!(ui.modal_opened, 1, "the comparison opens for review");
    assert!(ui.before_html.contains("<del>Hello</del>"), "the before side marks the removal");
    assert!(ui.after_html.contains("<ins>Hi &lt;team&gt;</ins>"),
        "the after side is escaped and marked");
    assert!(!ui.after_html.contains("<team>"), "model markup is not inserted as HTML");
    assert!(ui.protected_text.contains("link ×1"), "protected values are listed");
    assert!(ui.source_text.contains("without an AI provider"),
        "the offline source is named honestly");
    assert!(ui.statuses.is_empty(), "rendering a comparison reports no success");
    ui.apply();
    assert_eq!(ui.body_html, "<p>Hi <team> &amp; all</p>", "Apply writes the reviewed text");
    assert_eq!(ui.modal_closed, 1, "Apply closes the comparison modal");
    assert_eq!(ui.statuses.len(), 1);
    assert!(ui.statuses[0].contains("Rewrite applied"), "Apply says what happened");
    assert!(!ui.undo_disabled, "Undo is offered after Apply");
    ui.undo();
    assert_eq!(ui.body_html, "<p>Hello team</p>", "Undo restores the previous text");
    assert!(ui.undo_disabled, "Undo is disabled after restoring");
}

#[test]
fn discard_keeps_draft_and_changed_draft_is_never_overwritten() {
    let mut ui = ToneUi::boot(ToneOptions::default());
    ui.body_html = "<p>Hello team</p>".to_string();
    ui.review();
    ui.discard();
    assert_eq!(ui.body_html, "<p>Hello team</p>", "Discard leaves the draft alone");
    assert!(ui.statuses.last().map(|line| line.contains("discarded")).unwrap_or(false),
        "Discard says the draft is unchanged");
    ui.body_html = "<p>Hello team</p>".to_string();
    ui.review();
    ui.body_html = "<p>A newer sentence</p>".to_string();
    ui.apply();
    assert_eq!(ui.body_html, "<p>A newer sentence</p>", "the newer draft survives a late Apply");
    assert!(ui.notice_text.contains("draft changed"),
        "the sender is told the draft changed: {}", ui.notice_text);
    assert_eq!(ui.notice_children.len(), 1, "a fresh comparison is offered");
    assert!(
        ui.statuses.is_empty()
            || !ui.statuses.last().map(|line| line.contains("applied")).unwrap_or(false),
        "no success status is shown for the refused Apply"
    );
}

#[test]
fn sensitive_disabled_and_offline_leave_draft_untouched() {
    let mut sensitive = ToneUi::boot(ToneOptions {
        refine_status: 422,
        refine_body: Some(json!({})),
        ..ToneOptions::default()
    });
    sensitive.body_html = "<p>Card 4111 1111 1111 1111</p>".to_string();
    sensitive.review();
    assert!(!sensitive.confirm_hidden, "sensitive material asks for confirmation");
    assert!(sensitive.notice_text.contains("sensitive"), "the reason is explained");
    assert!(sensitive.body_html.contains("4111"), "the draft is untouched");
    assert!(sensitive.statuses.is_empty(), "no success status is shown");

    let mut disabled = ToneUi::boot(ToneOptions {
        refine_status: 403,
        refine_body: Some(json!({})),
        ..ToneOptions::default()
    });
    disabled.body_html = "<p>Hello</p>".to_string();
    disabled.review();
    assert!(disabled.notice_text.contains("switched off"),
        "a policy refusal names the organisation rule");
    assert_eq!(disabled.body_html, "<p>Hello</p>", "the draft is untouched");
    assert!(disabled.statuses.is_empty(), "no success status is shown");

    let mut offline = ToneUi::boot(ToneOptions { reject: true, ..ToneOptions::default() });
    offline.body_html = "<p>Hello</p>".to_string();
    offline.review();
    assert!(offline.notice_text.contains("could not be prepared"),
        "an offline answer explains itself");
    assert_eq!(offline.body_html, "<p>Hello</p>", "the draft is untouched");
    assert!(offline.statuses.is_empty(), "no success status is shown");
}

#[test]
fn tone_review_never_sends_mail() {
    let mut ui = ToneUi::boot(ToneOptions::default());
    ui.body_html = "<p>Hello</p>".to_string();
    ui.review();
    ui.apply();
    let Some(refine) = ui
        .seen
        .iter()
        .find(|entry| entry.url.contains("/refine-draft"))
    else {
        assert!(false, "refine request");
        return;
    };
    assert_eq!(refine.method, "POST", "the rewrite request is a POST");
    let Some(body) = refine.body.as_ref() else {
        assert!(false, "rewrite body");
        return;
    };
    assert_eq!(body.get("tone").and_then(Value::as_str), Some("warm"),
        "the selected tone is carried");
    assert_eq!(body.get("scope").and_then(Value::as_str), Some("newest"),
        "the rewrite scope is carried");
    assert_eq!(body.get("confirm_sensitive").and_then(Value::as_bool), Some(false),
        "confirmation starts false");
    let send = compiled_regex(r"/(send|submit|smtp)\b", "send route regex");
    let urls: Vec<String> = ui.seen.iter().map(|entry| entry.url.clone()).collect();
    assert!(!urls.iter().any(|url| send.is_match(url)),
        "no send route is called: {}", urls.join(", "));
    let source = load("botui/ui/suite/mail/modules/08_tone_review.js");
    assert!(
        !source.contains("send") || !source.contains("/api/email/send"),
        "the module has no send path"
    );
    assert!(source.contains("/api/email/refine-draft"), "module uses refine-draft");
    assert!(source.contains("syncTrackingFollowers"), "module owns tracking follower sync");
}
