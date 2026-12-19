use crate::apps_ui::batch_55::folder_root::draft_restore_app::{make_store, open_offer, seed_draft, DraftApp};
use crate::apps_ui::batch_55::folder_root::support::{
    json_str, locale_catalog, read, require_absent, require_before, require_match, require_text,
    suite, LOCALES,
};
use serde_json::json;

#[test]
fn the_confirmation_waits_before_replacing_the_live_reply() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = open_offer(store);
    app.body = "<p>Beta reply in progress</p>".to_string();
    app.click_offer();
    assert_eq!(app.modal_calls.len(), 1, "one explicit confirmation is asked");
    let call = &app.modal_calls[0];
    assert!(call.message.contains("Original"));
    assert_eq!(call.options.title, "Replace the reply you are writing?");
    assert_eq!(call.options.confirm_label, "Replace with draft");
    assert_eq!(call.options.cancel_label, "Keep writing reply");
    assert!(call.options.destructive);
    assert!(app.body.contains("Beta reply in progress"));
    assert_eq!(app.subject, "Re: Invoice 4471");
    assert_eq!(app.thread, "<message-4471@example>");
    assert!(!app.draft_state_text.contains("Draft restored"));
}

#[test]
fn declining_keeps_the_reply_and_the_offer_then_accepting_restores_once() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = open_offer(store);
    app.body = "<p>Beta reply in progress</p>".to_string();
    app.click_offer();
    app.resolve_modal(false);
    assert!(app.body.contains("Beta reply in progress"));
    assert_eq!(app.subject, "Re: Invoice 4471");
    assert_eq!(app.thread, "<message-4471@example>");
    assert_eq!(app.recips.value_for("to"), "");
    assert!(app.offer_button);
    assert!(!app.draft_state_text.contains("Draft restored"));

    app.click_offer();
    assert_eq!(app.modal_calls.len(), 2, "a second tap asks again");
    app.resolve_modal(true);
    assert_eq!(app.body, "<p>Alpha</p>");
    assert_eq!(app.subject, "Original");
    assert_eq!(app.thread, "");
    assert_eq!(app.draft_state_text, "Draft restored");
}

#[test]
fn a_composer_emptied_after_the_offer_restores_without_a_dialog() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = open_offer(store);
    app.clear_composer();
    app.click_offer();
    assert_eq!(app.modal_calls.len(), 0);
    assert_eq!(app.body, "<p>Alpha</p>");
    assert_eq!(app.subject, "Original");
}

#[test]
fn a_composer_empty_at_page_open_restores_without_a_dialog() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = DraftApp::boot(store, true, "", "", "", Vec::new());
    app.begin();
    app.flush();
    assert_eq!(app.modal_calls.len(), 0);
    assert_eq!(app.body, "<p>Alpha</p>");
    assert_eq!(app.draft_state_text, "Draft restored");
}

#[test]
fn without_gbmodal_the_reply_is_kept_instead_of_replaced() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = DraftApp::boot(
        store,
        false,
        "Re: Contract",
        "<p>Draft answer</p>",
        "<contract@example>",
        Vec::new(),
    );
    app.begin();
    app.flush();
    assert!(app.offer_button);
    app.click_offer();
    assert!(app.body.contains("Draft answer"));
    assert_eq!(app.subject, "Re: Contract");
    assert_eq!(app.native_confirm, 0);
}

#[test]
fn an_attachment_in_the_reply_also_requires_the_confirmation() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = DraftApp::boot(
        store,
        true,
        "Re: Files",
        "<p>See attached</p>",
        "<files@example>",
        vec![json!({"name": "quote.pdf", "type": "application/pdf", "size": 12})],
    );
    app.begin();
    app.flush();
    app.clear_composer();
    app.pending_attachments = vec![json!({"name": "quote.pdf", "type": "application/pdf", "size": 12})];
    app.click_offer();
    assert_eq!(app.modal_calls.len(), 1);
    app.resolve_modal(false);
    assert_eq!(app.pending_attachments.len(), 1);
    assert_eq!(app.body, "");
}

#[test]
fn an_autosave_queued_while_the_composer_opens_cannot_overwrite_the_offered_draft() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = DraftApp::boot(store, true, "", "", "", Vec::new());
    app.autosave();
    app.begin();
    app.subject = "Re: Invoice 4471".to_string();
    app.thread = "<message-4471@example>".to_string();
    app.body = "<p>Beta reply in progress</p>".to_string();
    app.flush();
    assert!(app.offer_button);
    let record = app.record().unwrap_or_else(|| { assert!(false, "draft record"); unreachable!() });
    assert_eq!(json_str(&record, "subject"), "Original");
    assert!(!app.draft_state_text.contains("Draft restored"));
}

#[test]
fn the_restore_offer_survives_the_autosave_timer_without_overwriting_the_stored_draft() {
    let store = make_store();
    seed_draft(&store, "Original", "<p>Alpha</p>");
    let mut app = open_offer(store);
    app.body = "<p>Beta reply in progress</p>".to_string();
    app.autosave();
    app.flush();
    let record = app.record().unwrap_or_else(|| { assert!(false, "offered draft is still stored"); unreachable!() });
    assert_eq!(json_str(&record, "subject"), "Original");
    assert!(app.offer_button);
    assert_eq!(app.offer_text, "Restore draft");
    assert!(!app.draft_state_text.contains("Draft restored"));
}

#[test]
fn the_restore_decision_ships_with_the_composer_and_all_locale_catalogs() {
    let html = suite("mail/mail.html");
    require_text(&html, "02b_drafts_restore.js", "composer loads decision module");
    require_text(&html, "02b_drafts.js?v=7", "draft module cache-busted");
    require_text(&html, "gb-modal.js", "confirmation dialog loaded");
    require_before(&html, "02b_drafts.js", "02b_drafts_restore.js", "draft module precedes decision");
    require_before(&html, "gb-modal.js", "02b_drafts_restore.js", "dialog precedes decision");
    let keys = [
        "mail-draft-replace-title",
        "mail-draft-replace-message",
        "mail-draft-replace-confirm",
        "mail-draft-replace-cancel",
    ];
    for &locale in LOCALES {
        let catalog = locale_catalog(locale);
        for key in keys {
            assert!(
                catalog.get(key).map(|value| !value.is_empty()).unwrap_or(false),
                "{locale} carries {key}"
            );
        }
        let email = read(&format!("botlib/locales/{locale}/email.ftl"));
        for key in keys {
            assert!(email.contains(&format!("{key} =")), "{locale} email.ftl carries {key}");
        }
    }
    let source = suite("mail/modules/02b_drafts.js");
    require_match(&source, r"window\.GBMailDraftRestore", "delegates to restore module");
    require_text(&source, "restore.request(data, function ()", "click-time decision");
    require_absent(
        &source,
        r#"button\.addEventListener\("click", function \(\) \{\s*apply\(data\);"#,
        "offer button no longer applies directly",
    );
    let restore = suite("mail/modules/02b_drafts_restore.js");
    require_text(&restore, "destructive: true", "reply-safe default");
    require_text(&restore, "\"Replace the reply you are writing?\"", "dialog title");
    require_text(&restore, "\"Replace with draft\"", "accept label");
    require_text(&restore, "\"Keep writing reply\"", "cancel label");
}
