use crate::apps_ui::batch_55::folder_root::mail_draft_app::{
    make_failing_store, make_store, store_set, App, SharedStore, ACCOUNT, DRAFT_KEY,
};
use crate::apps_ui::batch_55::folder_root::support::{json_str, require_match, require_text, suite};
use serde_json::{json, Value};

fn seeded_draft(store: &SharedStore, value: Value) {
    store_set(store, DRAFT_KEY, &value.to_string());
}

fn boot_default() -> App {
    App::boot(make_store())
}

#[test]
fn autosave_keeps_the_address_still_being_typed_and_the_status_includes_it() {
    let mut app = boot_default();
    app.subject = "Budget".to_string();
    app.type_input("to", "bia@example.invalid");
    app.flush();
    let data = app.record().unwrap_or_else(|| { assert!(false, "the autosave wrote a snapshot"); unreachable!() });
    assert_eq!(json_str(&data, "subject"), "Budget");
    assert_eq!(data["recipients"]["to"]["pending"], "bia@example.invalid");
    assert_eq!(json_str(&data, "to"), "");
    assert_eq!(app.recips.input_value("to"), "bia@example.invalid");
    assert_eq!(app.recips.chip_count("to"), 0);
    assert_eq!(app.status_text, "Draft kept on this device");
    assert_eq!(app.status_kind, "saved");
}

#[test]
fn a_committed_address_is_always_written_to_the_snapshot() {
    let mut app = boot_default();
    app.subject = "Budget".to_string();
    app.type_input("to", "ana@example.com");
    app.press_enter("to");
    app.flush();
    let data = app.record().unwrap_or_else(|| { assert!(false, "the autosave wrote a snapshot"); unreachable!() });
    assert_eq!(json_str(&data, "to"), "ana@example.com");
    assert_eq!(data["recipients"]["to"]["pending"], "");
    assert_eq!(data["recipients"]["to"]["tokens"].as_array().map(Vec::len), Some(1));
    assert_eq!(data["recipients"]["to"]["tokens"][0]["email"], "ana@example.com");
    assert_eq!(data["recipients"]["to"]["tokens"][0]["valid"], true);
    assert_eq!(app.status_kind, "saved");
}

#[test]
fn minimize_keeps_chips_and_partial_text_and_a_fresh_page_restores_both() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "Meeting".to_string();
    first.type_input("to", "ana@example.com");
    first.press_enter("to");
    first.type_input("cc", "name@");
    let result = first.minimize();
    assert!(result.durable, "Minimize only closes with a durable copy");
    assert_eq!(first.closes, 1);
    let saved = first.record().unwrap_or_else(|| { assert!(false, "saved snapshot"); unreachable!() });
    assert_eq!(saved["recipients"]["to"]["tokens"][0]["email"], "ana@example.com");
    assert_eq!(saved["recipients"]["cc"]["pending"], "name@");
    assert_eq!(json_str(&saved, "cc"), "");

    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.input_value("to"), "");
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert_eq!(fresh.recips.chip_emails("to")[0], "ana@example.com");
    assert_eq!(fresh.recips.input_value("cc"), "name@");
    assert_eq!(fresh.recips.chip_count("cc"), 0);
    assert!(fresh.recips.row_visible("cc"));
    assert_eq!(fresh.status_text, "Draft restored");
}

#[test]
fn a_draft_made_only_of_a_pending_address_is_restorable() {
    let store = make_store();
    seeded_draft(
        &store,
        json!({
            "accountId": ACCOUNT,
            "to": "",
            "cc": "",
            "bcc": "",
            "recipients": {
                "to": {"tokens": [], "pending": "name@"},
                "cc": {"tokens": [], "pending": ""},
                "bcc": {"tokens": [], "pending": ""},
            },
            "subject": "",
            "body": "",
            "inReplyTo": "",
            "draftId": "",
            "updatedAt": "2026-12-14T00:00:00.000Z",
            "attachments": [],
        }),
    );
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.input_value("to"), "name@");
    assert_eq!(fresh.recips.chip_count("to"), 0);
    assert_eq!(fresh.status_text, "Draft restored");
}

#[test]
fn explicit_save_keeps_pending_text_out_of_the_server_payload() {
    let mut app = boot_default();
    app.subject = "Plan".to_string();
    app.type_input("to", "ana@example.com");
    app.press_enter("to");
    app.type_input("to", "bia@");
    app.type_input("cc", "cc@");
    app.type_input("bcc", "carol@example.com");
    app.press_enter("bcc");
    assert!(app.save(true), "the draft reached the server");
    let data = app.record().unwrap_or_else(|| { assert!(false, "saved snapshot"); unreachable!() });
    assert_eq!(data["recipients"]["to"]["pending"], "bia@");
    assert_eq!(data["recipients"]["cc"]["pending"], "cc@");
    assert_eq!(json_str(&data, "to"), "ana@example.com");
    assert_eq!(json_str(&data, "cc"), "");
    assert_eq!(json_str(&data, "bcc"), "carol@example.com");
    let post = app
        .calls
        .iter()
        .find(|call| call.url.starts_with("/api/email/draft/auto"))
        .unwrap_or_else(|| { assert!(false, "the draft was posted"); unreachable!() });
    assert_eq!(json_str(&post.body, "to"), "ana@example.com");
    assert_eq!(json_str(&post.body, "bcc"), "carol@example.com");
    assert!(!post.body.get("cc").map(|value| !value.is_null()).unwrap_or(false));
    let payload = post.body.to_string();
    assert!(!payload.contains("bia@"));
    assert!(!payload.contains("cc@"));
    assert_eq!(app.status_text, "Draft saved");
}

#[test]
fn an_invalid_committed_chip_survives_minimize_and_still_blocks_send() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "Correction".to_string();
    first.type_input("to", "broken@");
    first.press_enter("to");
    assert_eq!(first.recips.chip_count("to"), 1);
    assert!(first.recips.chip_invalid("to"));
    let _ = first.minimize();
    let saved = first.record().unwrap_or_else(|| { assert!(false, "saved snapshot"); unreachable!() });
    assert_eq!(saved["recipients"]["to"]["tokens"][0]["valid"], false);
    assert_eq!(json_str(&saved, "to"), "");
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert!(fresh.recips.chip_invalid("to"));
    assert_eq!(fresh.recips.has_invalid().len(), 1);
}

#[test]
fn legacy_snapshots_without_editable_recipient_state_stay_readable() {
    let store = make_store();
    seeded_draft(
        &store,
        json!({
            "accountId": ACCOUNT,
            "to": "old@example.com",
            "cc": "",
            "bcc": "",
            "subject": "Legacy",
            "body": "",
            "inReplyTo": "",
            "draftId": "",
            "updatedAt": "2026-12-13T00:00:00.000Z",
            "attachments": [],
        }),
    );
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert_eq!(fresh.recips.chip_emails("to")[0], "old@example.com");
    assert_eq!(fresh.recips.input_value("to"), "");
    assert_eq!(fresh.status_text, "Draft restored");
}

#[test]
fn to_cc_and_bcc_partial_addresses_survive_minimize_and_a_reload() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "Mixed".to_string();
    first.type_input("to", "ana@example.com");
    first.press_enter("to");
    first.type_input("to", "bia@");
    first.type_input("cc", "cc@");
    first.type_input("bcc", "carol@");
    let result = first.minimize();
    assert!(result.durable);
    let saved = first.record().unwrap_or_else(|| { assert!(false, "saved snapshot"); unreachable!() });
    assert_eq!(saved["recipients"]["to"]["pending"], "bia@");
    assert_eq!(saved["recipients"]["cc"]["pending"], "cc@");
    assert_eq!(saved["recipients"]["bcc"]["pending"], "carol@");
    assert_eq!(json_str(&saved, "to"), "ana@example.com");

    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.input_value("to"), "bia@");
    assert_eq!(fresh.recips.input_value("cc"), "cc@");
    assert_eq!(fresh.recips.input_value("bcc"), "carol@");
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert_eq!(fresh.recips.chip_emails("to")[0], "ana@example.com");
    assert_eq!(fresh.recips.chip_count("cc"), 0);
    assert_eq!(fresh.recips.chip_count("bcc"), 0);
    assert_eq!(fresh.recips.value_for("cc"), "");
    assert_eq!(fresh.recips.value_for("bcc"), "");
    assert!(fresh.recips.row_visible("bcc"));
}

#[test]
fn blur_stores_the_exact_partial_token_exactly_once() {
    let store = make_store();
    let mut app = App::boot(store.clone());
    app.subject = "Blur".to_string();
    app.type_input("to", "bia@exa");
    app.blur("to");
    let data = app.record().unwrap_or_else(|| { assert!(false, "leaving the field wrote the draft"); unreachable!() });
    assert_eq!(data["recipients"]["to"]["tokens"].as_array().map(Vec::len), Some(1));
    assert_eq!(data["recipients"]["to"]["tokens"][0]["email"], "bia@exa");
    assert_eq!(data["recipients"]["to"]["tokens"][0]["valid"], false);
    assert_eq!(data["recipients"]["to"]["pending"], "");
    assert_eq!(json_str(&data, "to"), "");
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert_eq!(fresh.recips.chip_emails("to")[0], "bia@exa");
    assert_eq!(fresh.recips.input_value("to"), "");
    assert_eq!(fresh.recips.has_invalid().len(), 1);
}

#[test]
fn an_ime_composition_is_kept_as_text_and_never_becomes_a_chip() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "IME".to_string();
    first.compose_start("to");
    first.type_input("to", "b");
    first.press_enter("to");
    first.blur("to");
    first.compose_end("to", "bia@exa");
    first.flush();
    let data = first.record().unwrap_or_else(|| { assert!(false, "the draft was written"); unreachable!() });
    assert_eq!(data["recipients"]["to"]["tokens"].as_array().map(Vec::len), Some(0));
    assert_eq!(data["recipients"]["to"]["pending"], "bia@exa");
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.chip_count("to"), 0);
    assert_eq!(fresh.recips.input_value("to"), "bia@exa");
}

#[test]
fn rotation_and_a_backgrounded_app_keep_mixed_partials() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "Rotate".to_string();
    first.type_input("to", "ana@example.com");
    first.press_enter("to");
    first.type_input("to", "bia@");
    first.type_input("cc", "cc@");
    first.type_input("bcc", "car");
    first.rotate();
    let data = first.record().unwrap_or_else(|| { assert!(false, "rotation wrote a snapshot"); unreachable!() });
    assert_eq!(data["recipients"]["to"]["pending"], "bia@");
    assert_eq!(data["recipients"]["cc"]["pending"], "cc@");
    assert_eq!(data["recipients"]["bcc"]["pending"], "car");
    first.type_input("bcc", "carol@");
    first.interrupt();
    let data = first.record().unwrap_or_else(|| { assert!(false, "hide wrote a snapshot"); unreachable!() });
    assert_eq!(data["recipients"]["bcc"]["pending"], "carol@");
    assert_eq!(data["recipients"]["to"]["tokens"].as_array().map(Vec::len), Some(1));
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.input_value("to"), "bia@");
    assert_eq!(fresh.recips.input_value("cc"), "cc@");
    assert_eq!(fresh.recips.input_value("bcc"), "carol@");
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert!(fresh.recips.row_visible("cc"));
    assert!(fresh.recips.row_visible("bcc"));
}

#[test]
fn mixed_chips_and_partials_survive_blur_ime_and_rotation() {
    let store = make_store();
    let mut first = App::boot(store.clone());
    first.subject = "Mixed lifecycle".to_string();
    first.type_input("to", "ana@example.com");
    first.press_enter("to");
    first.type_input("to", "bia@exa");
    first.type_input("cc", "cc@example.com");
    first.press_enter("cc");
    first.compose_start("cc");
    first.type_input("cc", "cc@");
    first.blur("cc");
    first.compose_end("cc", "cc@partial");
    first.type_input("bcc", "carl@");
    first.rotate();
    let saved = first.record().unwrap_or_else(|| { assert!(false, "snapshot"); unreachable!() });
    assert_eq!(saved["recipients"]["to"]["pending"], "bia@exa");
    assert_eq!(saved["recipients"]["to"]["tokens"][0]["email"], "ana@example.com");
    assert_eq!(saved["recipients"]["cc"]["pending"], "cc@partial");
    assert_eq!(saved["recipients"]["cc"]["tokens"][0]["email"], "cc@example.com");
    assert_eq!(saved["recipients"]["bcc"]["pending"], "carl@");
    assert_eq!(json_str(&saved, "to"), "ana@example.com");
    assert_eq!(json_str(&saved, "cc"), "cc@example.com");
    assert_eq!(json_str(&saved, "bcc"), "");
    let mut fresh = App::boot(store);
    fresh.begin();
    fresh.flush();
    assert_eq!(fresh.recips.input_value("to"), "bia@exa");
    assert_eq!(fresh.recips.input_value("cc"), "cc@partial");
    assert_eq!(fresh.recips.input_value("bcc"), "carl@");
    assert_eq!(fresh.recips.chip_count("to"), 1);
    assert_eq!(fresh.recips.chip_count("cc"), 1);
    assert_eq!(fresh.recips.chip_count("bcc"), 0);
    let delivery = format!(
        "{}|{}|{}",
        fresh.recips.value_for("to"),
        fresh.recips.value_for("cc"),
        fresh.recips.value_for("bcc")
    );
    assert_eq!(delivery, "ana@example.com|cc@example.com|");
}

#[test]
fn an_autosave_that_cannot_write_the_device_copy_never_claims_success() {
    let mut app = App::boot(make_failing_store());
    app.subject = "Quota".to_string();
    app.type_input("to", "bia@example.invalid");
    app.flush();
    assert!(app.record().is_none());
    assert_eq!(app.status_kind, "error");
    assert!(!app.status_text.contains("Draft kept on this device"));
    assert!(app.status_text.contains("not kept"));
    assert_eq!(app.recips.input_value("to"), "bia@example.invalid");
    assert!(app.retry_offered);
}

#[test]
fn minimize_does_not_close_when_the_typed_address_has_no_durable_copy() {
    let mut app = App::boot(make_failing_store());
    app.subject = "Meeting".to_string();
    app.type_input("to", "name@");
    let result = app.minimize();
    assert!(result.server_saved);
    assert!(!result.durable);
    assert_eq!(app.closes, 0);
    assert_eq!(app.recips.input_value("to"), "name@");
    assert_eq!(app.status_kind, "error");
}

#[test]
fn a_composer_holding_only_a_typed_address_is_still_snapshotted() {
    let mut app = boot_default();
    app.type_input("to", "bia@");
    app.flush();
    let data = app.record().unwrap_or_else(|| { assert!(false, "a partial address alone counts as draft work"); unreachable!() });
    assert_eq!(data["recipients"]["to"]["pending"], "bia@");
    assert_eq!(json_str(&data, "to"), "");
    assert_eq!(app.status_kind, "saved");
}

#[test]
fn shipped_draft_modules_keep_the_recipient_and_ime_contracts() {
    let drafts = suite("mail/modules/02b_drafts.js");
    require_text(&drafts, "window.GBMailDraftRecipients.capture()", "snapshot captures recipients");
    require_text(&drafts, "window.GBMailDraftRecipients.project(draft)", "snapshot projects recipients");
    require_match(&drafts, r"pendingOffer = null;", "offer state cleared on apply");
    require_text(&drafts, "\"Draft kept on this device\"", "kept status");
    require_text(&drafts, "data-mail-draft-retry", "retry action");
    let recipients = suite("mail/modules/02e_drafts_recipients.js");
    require_text(&recipients, "function dedupeEntry(entry)", "duplicate pending dedupe");
    require_text(&recipients, "function capture()", "capture exported");
    require_text(&recipients, "function restore(data)", "restore exported");
    let chips = suite("mail/modules/06b_recipient_chips.js");
    require_text(&chips, "compositionstart", "IME start tracked");
    require_text(&chips, "compositionend", "IME end tracked");
    require_text(&chips, "if (composing[field]) {", "IME commit guard");
}
