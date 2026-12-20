use super::notes_reminders_model::{
    build_env, input_value, new_store, reminder_store_keys, RemindersEnv, AFTER, BEFORE, DUE,
    NOW, REMINDER_KEY,
};
use super::support::{
    require_locale_key_line, require_locale_line_contains, require_text, suite,
};
use serde_json::{json, Value};

const REMINDER_KEYS: [&str; 19] = [
    "notes-remind-me",
    "notes-reminder-edit",
    "notes-reminder-set",
    "notes-reminder-due",
    "notes-reminder-save",
    "notes-reminder-snooze",
    "notes-reminder-dismiss",
    "notes-reminder-clear",
    "notes-reminder-invalid",
    "notes-reminder-failed",
    "notes-reminder-limits",
    "notes-reminder-banner",
    "notes-reminder-item",
    "notes-reminder-untitled",
    "notes-reminder-recover",
    "notes-reminder-recovered",
    "notes-reminder-dismissed",
    "notes-reminder-cleared",
    "notes-reminder-snoozed",
];

fn assert_note_intact(env: &RemindersEnv) {
    let found = env.notes_list().iter().any(|note| {
        note.get("id").and_then(Value::as_str) == Some("n2")
            && note.get("text").and_then(Value::as_str) == Some("Call the shift lead")
    });
    assert!(found, "dismissing never deletes the note");
}

#[test]
fn reminders_sources_and_catalogs_contract() {
    let reminders = suite("notes/modules/14_reminders.js");
    for needle in [
        "window.GBNotesReminders = {",
        "function reconcile(now)",
        "function prune()",
        "function snooze(key, ms, now)",
        "function recover(key)",
        "notes-reminder-failed",
        "Could not save the reminder in this browser.",
    ] {
        require_text(&reminders, needle, "reminders module contract");
    }
    let editor = suite("notes/modules/14b_reminder_editor.js");
    for needle in [
        "window.GBNotesReminderEditor = { open: openEditor, inputValue: inputValue };",
        "function openEditor(buttonNode)",
        "input.type = \"datetime-local\";",
    ] {
        require_text(&editor, needle, "reminder editor contract");
    }
    let notes = suite("notes/notes.js");
    require_text(&notes, "function syncFromServer()", "notes sync fixture exists");

    for key in REMINDER_KEYS {
        require_locale_key_line("botlib/locales/{locale}/apps.ftl", key);
    }
    for key in ["notes-reminder-set", "notes-reminder-due", "notes-reminder-snoozed"] {
        require_locale_line_contains("botlib/locales/{locale}/apps.ftl", key, "{time}");
    }
    require_locale_line_contains(
        "botlib/locales/{locale}/apps.ftl",
        "notes-reminder-item",
        "{title}",
    );
}

#[test]
fn reminder_persists_and_reconciles_once_after_due() {
    let store = new_store();
    let mut env = build_env(store.clone());
    env.sync();
    assert_eq!(env.cards().len(), 2, "both fixture notes render");
    assert!(env.reminder_entry("n1").is_none(), "the first note starts without a reminder");
    assert!(env.reminder_set("n2", DUE), "a reminder is accepted for the second note");
    let saved = match env.reminder_entry("n2") {
        Some(entry) => entry,
        None => {
            assert!(false, "the reminder is persisted");
            return;
        }
    };
    assert_eq!(saved.due_at_ms, DUE, "the due instant is stored as an absolute instant");
    assert_eq!(saved.status, "scheduled", "the reminder is scheduled");
    assert_eq!(
        saved.tz_offset_min,
        env.local_offset_min(),
        "the time zone it was set in is stored"
    );
    assert!(
        !saved.tz_name.is_empty(),
        "the zone name is stored as a string"
    );
    assert!(env.reminder_entry("n1").is_none(), "the first note stays without a reminder");
    assert_eq!(
        reminder_store_keys(&store),
        vec!["n2".to_string()],
        "exactly one personal reminder exists"
    );

    assert!(
        env.reminder_overdue(BEFORE).is_empty(),
        "no early occurrence"
    );
    env.reminder_reconcile(BEFORE);
    assert!(env.banner_hidden, "the overdue banner is hidden");
    assert!(env.banner_rows.is_empty(), "the overdue list is empty");

    let mut reopened = build_env(store.clone());
    reopened.sync();
    let list = reopened.reminder_reconcile(AFTER);
    assert_eq!(list.len(), 1, "one overdue occurrence");
    assert_eq!(list[0].key, "n2", "the overdue list points at the second note");
    assert_eq!(
        list[0].note_text, "Call the shift lead",
        "the occurrence carries the real note"
    );
    assert_eq!(
        reopened.reminder_reconcile(AFTER).len(),
        1,
        "a repeated reconcile does not duplicate"
    );
    assert_eq!(
        reopened.reminder_refresh_banner(Some(AFTER)).len(),
        1,
        "a redraw does not duplicate"
    );
    assert!(!reopened.banner_hidden, "the overdue banner is shown");
    assert_eq!(reopened.banner_rows.len(), 1, "the banner renders one row");
    assert_eq!(
        reopened.banner_rows[0].key, "n2",
        "the banner row points at the second note"
    );
    assert_eq!(reopened.cards().len(), 2, "reopening never creates a duplicate note");
    let second = match reopened.card_for("n2") {
        Some(card) => card,
        None => {
            assert!(false, "second card is rendered");
            return;
        }
    };
    let first = match reopened.card_for("n1") {
        Some(card) => card,
        None => {
            assert!(false, "first card is rendered");
            return;
        }
    };
    assert_eq!(
        second.attrs.get("data-remind-due").map(String::as_str),
        Some("1"),
        "the due card is marked on the board"
    );
    assert_eq!(
        first.attrs.get("data-remind-due"),
        None,
        "the other card is not marked"
    );

    assert!(
        reopened.reminder_snooze("n2", Some(reopened.snooze_ms()), Some(AFTER)),
        "a ten-minute snooze reschedules the same occurrence"
    );
    assert!(
        reopened.reminder_overdue(AFTER + 60_000).is_empty(),
        "still snoozed one minute later"
    );
    let list = reopened.reminder_overdue(AFTER + 10 * 60 * 1000);
    assert_eq!(list.len(), 1, "the reminder resurfaces at 15:20");
    assert_eq!(list[0].key, "n2", "the same card resurfaces");
    let snoozed = match reopened.reminder_entry("n2") {
        Some(entry) => entry,
        None => {
            assert!(false, "snoozed reminder entry exists");
            return;
        }
    };
    assert_eq!(
        snoozed.due_at_ms,
        AFTER + 10 * 60 * 1000,
        "the snooze keeps one entry, not a second one"
    );

    reopened.reminder_reconcile(AFTER + 10 * 60 * 1000);
    let has_clear = reopened
        .banner_rows
        .first()
        .map(|row| row.buttons.iter().any(|button| button.action == "clear"))
        .unwrap_or(false);
    assert!(has_clear, "the overdue row offers Clear");
    assert!(reopened.click_banner_action(0, "clear"), "Clear button applies");
    assert!(
        reminder_store_keys(&store).is_empty(),
        "the personal reminder is gone"
    );
    assert!(
        reopened.reminder_overdue(AFTER + 10 * 60 * 1000).is_empty(),
        "nothing remains overdue"
    );
    assert!(reopened.banner_hidden, "the banner hides again");
    let note = reopened
        .notes_list()
        .into_iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some("n2"));
    assert!(note.is_some(), "the note itself still exists");
    if let Some(note) = note {
        assert_eq!(
            note.get("text").and_then(Value::as_str),
            Some("Call the shift lead"),
            "the note text is preserved"
        );
    }

    let cards = reopened.cards();
    assert!(
        cards
            .iter()
            .any(|card| card.attrs.get("data-key").map(String::as_str) == Some("n2")),
        "the reminder target card is present"
    );
    assert!(reopened.editor_open("n2"), "the Remind me action opens a panel on the card");
    assert!(
        reopened.editor_panel_attached("n2"),
        "the panel is attached to the chosen card"
    );
    let minute = (DUE / 60_000) * 60_000;
    let value = input_value(minute);
    reopened.editor_set_input(&value);
    reopened.editor_save_click();
    let saved = match reopened.reminder_entry("n2") {
        Some(entry) => entry,
        None => {
            assert!(false, "Save stores the reminder");
            return;
        }
    };
    assert_eq!(saved.due_at_ms, minute, "the input date/time is parsed in local time");
    assert!(reopened.reminder_entry("n1").is_none(), "the other note is untouched");
    assert!(reopened.panel_parent_none(), "the panel closes after saving");
    assert!(reopened.reminder_clear("n2"), "cleanup");

    assert!(reopened.reminder_set("n2", DUE), "fixture reminder is stored");
    reopened.reminder_reconcile(AFTER);
    let has_recover = reopened
        .banner_rows
        .first()
        .map(|row| row.buttons.iter().any(|button| button.action == "recover"))
        .unwrap_or(false);
    assert!(has_recover, "the overdue row offers Recover");
    assert!(reopened.click_banner_action(0, "recover"), "Recover applies");
    assert!(reopened.reminder_entry("n2").is_none(), "the occurrence is cleared");
    assert!(
        reopened.reminder_overdue(AFTER).is_empty(),
        "it is not listed again"
    );
    let focused = match reopened.card_for("n2") {
        Some(card) => card.editor_focused,
        None => false,
    };
    assert!(focused, "recover focuses the correct card");

    assert!(reopened.reminder_set("n2", DUE), "fixture reminder is stored again");
    reopened.reminder_reconcile(AFTER);
    assert!(reopened.reminder_dismiss("n2"), "Dismiss applies");
    assert!(reopened.reminder_entry("n2").is_none(), "the reminder is dismissed");
    assert!(
        reminder_store_keys(&store).is_empty(),
        "no stale reminder is stored"
    );
    assert_note_intact(&reopened);
    assert!(
        reopened.reminder_overdue(AFTER).is_empty(),
        "dismissing never resurfaces"
    );
}

#[test]
fn failed_write_and_removed_note_leave_no_phantom_reminder() {
    let failed_store = new_store();
    let mut failed = build_env(failed_store.clone());
    failed.sync();
    failed.storage_fail(true);
    assert!(!failed.reminder_set("n2", DUE), "the write reports failure");
    assert!(failed.reminder_entry("n2").is_none(), "nothing is stored");
    assert!(
        !reminder_store_keys(&failed_store).contains(&"n2".to_string()),
        "no phantom entry exists"
    );
    assert!(
        failed.status_text.starts_with("Could not save"),
        "the failure is announced: {}",
        failed.status_text
    );
    failed.storage_fail(false);

    let pruned_store = new_store();
    let mut pruned = build_env(pruned_store.clone());
    pruned.sync();
    assert!(pruned.reminder_set("n2", DUE), "fixture reminder is persisted");
    let raw = match pruned_store.borrow().map.get(REMINDER_KEY) {
        Some(text) => text.clone(),
        None => "{}".to_string(),
    };
    let mut object = match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Object(value)) => value,
        _ => serde_json::Map::new(),
    };
    object.insert(
        "gone".to_string(),
        json!({"dueAtMs": DUE, "status": "scheduled"}),
    );
    if let Ok(text) = serde_json::to_string(&Value::Object(object)) {
        pruned_store
            .borrow_mut()
            .map
            .insert(REMINDER_KEY.to_string(), text);
    }
    pruned.reminder_reconcile(BEFORE);
    assert_eq!(
        reminder_store_keys(&pruned_store),
        vec!["n2".to_string()],
        "unknown note keys are pruned"
    );
    assert!(
        pruned.reminder_entry("gone").is_none(),
        "the stale entry is not readable"
    );

    let _ = NOW;
}
