use super::notes_groups_stub::{
    build_env, seed_store, seed_values, Env, Group, A, B, SEED_TS,
};
use super::support::{
    require_locale_key_line, require_locale_line_contains, require_text,
};
use serde_json::Value;

const GROUP_KEYS: [&str; 33] = [
    "notes-count",
    "notes-count-one",
    "notes-count-filtered",
    "notes-groups-filter",
    "notes-groups-all",
    "notes-groups-ungrouped",
    "notes-groups-option",
    "notes-groups-count",
    "notes-groups-count-one",
    "notes-groups-manage",
    "notes-groups-panel",
    "notes-groups-new",
    "notes-groups-create",
    "notes-groups-rename",
    "notes-groups-rename-name",
    "notes-groups-save",
    "notes-groups-cancel",
    "notes-groups-dissolve",
    "notes-groups-dissolve-name",
    "notes-groups-dissolve-confirm",
    "notes-groups-empty-title",
    "notes-groups-empty-desc",
    "notes-groups-empty-action",
    "notes-groups-none-yet",
    "notes-groups-invalid",
    "notes-groups-duplicate",
    "notes-groups-created",
    "notes-groups-renamed",
    "notes-groups-dissolved",
    "notes-groups-moved",
    "notes-groups-failed",
    "notes-groups-retry",
    "notes-groups-move-note",
];

fn key(index: usize) -> String {
    SEED_TS[index].to_string()
}

fn group_named(env: &Env, name: &str) -> Option<Group> {
    env.groups_list()
        .into_iter()
        .find(|group| group.name == name)
}

fn seed_count(env: &Env) -> usize {
    env.notes_list().len()
}

#[test]
fn notes_groups_acceptance_journey() {
    let source = super::support::suite("notes/modules/18_groups.js");
    require_text(&source, "window.GBNotesGroups = {", "group store is exported");
    require_text(&source, "function dissolve(id)", "group dissolve exists");
    require_text(
        &source,
        "Filtering never rewrites coordinates or text",
        "filtering contract is documented in the module",
    );
    let editor_source = super::support::suite("notes/modules/18b_group_editor.js");
    require_text(
        &editor_source,
        "window.GBNotesGroupEditor = {",
        "group editor is exported",
    );

    let store = seed_store();
    let mut env = build_env(store.clone(), false);
    assert_eq!(env.cards().len(), 6, "all six synthetic cards render");
    assert!(env.groups_list().is_empty(), "no project exists yet");
    assert_eq!(env.groups_selected(), "all", "All is selected");
    let totals = env.groups_count(&env.notes_list());
    assert_eq!(totals.all, 6);
    assert_eq!(totals.ungrouped, 6, "every older note migrated to Ungrouped");
    assert_eq!(env.group_of(&key(0)), None);

    let a = match env.group_create(A) {
        Some(group) => group,
        None => {
            assert!(false, "project A is created");
            return;
        }
    };
    let b = match env.group_create(B) {
        Some(group) => group,
        None => {
            assert!(false, "project B is created");
            return;
        }
    };
    assert_eq!(env.group_create(A), None, "a duplicate name is refused");
    assert_eq!(env.groups_list().len(), 2, "the duplicate was not stored");
    assert_eq!(env.groups_selected(), b.id, "a new project becomes the filter");
    assert!(env.group_rename(&a.id, "Project Alpha"), "rename applies");
    let names = env
        .groups_list()
        .into_iter()
        .map(|group| group.name)
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["Project Alpha".to_string(), B.to_string()]);
    assert!(
        !env.group_rename(&b.id, "project alpha"),
        "rename rejects a duplicate"
    );
    assert!(env.group_rename(&a.id, A), "the fixture name is restored");

    let groups = env.groups_list();
    let a = match groups.iter().find(|group| group.name == A) {
        Some(group) => group.clone(),
        None => {
            assert!(false, "project A exists after rename restoration");
            return;
        }
    };
    let b = match groups.iter().find(|group| group.name == B) {
        Some(group) => group.clone(),
        None => {
            assert!(false, "project B exists");
            return;
        }
    };
    for index in [0, 1, 2] {
        assert!(
            env.group_move(&key(index), Some(&a.id)),
            "seed card moves into A"
        );
    }
    assert!(
        env.group_move(&key(3), Some(&b.id)),
        "different card moves into B"
    );
    assert_eq!(env.group_of(&key(0)), Some(a.id.clone()), "first identical card is in A");
    assert_eq!(
        env.group_of(&key(1)),
        Some(a.id.clone()),
        "second identical card is in A independently"
    );
    assert_eq!(env.group_of(&key(3)), Some(b.id.clone()), "a different card is in B");
    env.group_set_selected(&a.id);
    assert_eq!(
        env.filtered_keys(),
        vec![key(0), key(1), key(2)],
        "A shows exactly three cards"
    );
    let count = env.groups_count(&env.notes_list());
    assert_eq!(count.groups.get(&a.id).copied(), Some(3), "A counts three notes");
    assert_eq!(count.ungrouped, 2, "remaining notes stay Ungrouped");

    let own_store = seed_store();
    let mut own = build_env(own_store, false);
    let group = match own.group_create("New work") {
        Some(value) => value,
        None => {
            assert!(false, "project is created for fresh note");
            return;
        }
    };
    own.group_set_selected(&group.id);
    let ts = match own.notes_add("Fresh card") {
        Some(value) => value,
        None => {
            assert!(false, "local note is created");
            return;
        }
    };
    assert_eq!(
        own.group_of(&ts.to_string()),
        Some(group.id.clone()),
        "the new card joins the selected project"
    );
    assert_eq!(own.cards().len(), 1, "the filtered board shows only the new card");

    env.group_set_selected("all");
    let before = env.coords();
    let groups = env.groups_list();
    let a_id = match groups.iter().find(|group| group.name == A) {
        Some(group) => group.id.clone(),
        None => String::new(),
    };
    let b_id = match groups.iter().find(|group| group.name == B) {
        Some(group) => group.id.clone(),
        None => String::new(),
    };
    for selection in [a_id.clone(), b_id, "ungrouped".to_string(), a_id.clone(), "all".to_string()] {
        env.group_set_selected(&selection);
        let now = env.coords();
        for (card_key, position) in &now {
            assert_eq!(
                before.get(card_key),
                Some(position),
                "card {card_key} moved while filtering {selection}"
            );
        }
    }
    assert_eq!(env.coords().len(), 6, "All restores every card");
    let stored = match env.stored_notes_value() {
        Some(value) => value,
        None => {
            assert!(false, "stored notes remain readable");
            return;
        }
    };
    for (index, note) in seed_values().iter().enumerate() {
        let ts = note.get("ts").and_then(Value::as_i64);
        let saved = match stored.as_array().and_then(|items| {
            items.iter().find(|item| item.get("ts").and_then(Value::as_i64) == ts)
        }) {
            Some(item) => item.clone(),
            None => {
                assert!(false, "stored note {} exists", SEED_TS[index]);
                continue;
            }
        };
        assert_eq!(
            saved.get("x").and_then(Value::as_i64),
            note.get("x").and_then(Value::as_i64),
            "filtering never rewrites x of {}",
            SEED_TS[index]
        );
        assert_eq!(
            saved.get("y").and_then(Value::as_i64),
            note.get("y").and_then(Value::as_i64),
            "filtering never rewrites y of {}",
            SEED_TS[index]
        );
    }
    env.group_set_selected(&a_id);

    let reopened = build_env(store.clone(), false);
    let groups = reopened.groups_list();
    let a_id = match groups.iter().find(|group| group.name == A) {
        Some(group) => group.id.clone(),
        None => String::new(),
    };
    assert_eq!(reopened.groups_selected(), a_id, "selected project is remembered");
    assert_eq!(
        reopened.filtered_keys(),
        vec![key(0), key(1), key(2)],
        "the group shows the same three cards on reopen"
    );
    assert_eq!(reopened.cards().len(), 3, "board view renders three cards");
    let board_coords = reopened.coords();
    let mut list = build_env(store.clone(), true);
    assert_eq!(
        list.filtered_keys(),
        vec![key(0), key(1), key(2)],
        "list view shows the same three cards"
    );
    list.group_set_selected("all");
    assert_eq!(list.cards().len(), 6, "list view still holds every note");
    list.group_set_selected(&a_id);
    assert_eq!(list.cards().len(), 3, "list view filters to the same group");
    assert_eq!(
        reopened.coords(),
        board_coords,
        "board coordinates are unchanged after reopening"
    );

    env.group_set_selected("all");
    let before = env.coords();
    let before_count = seed_count(&env);
    env.group_set_selected(&a_id);
    assert!(env.group_dissolve(&a_id), "dissolve applies");
    assert!(
        !env.groups_list().iter().any(|group| group.id == a_id),
        "the project is gone"
    );
    assert_eq!(env.groups_selected(), "ungrouped", "filter returns to Ungrouped");
    assert_eq!(env.notes_list().len(), before_count, "dissolve never deletes a note");
    for index in [0, 1, 2] {
        assert!(
            env.notes_list()
                .iter()
                .any(|item| Env::key_of(item) == key(index)),
            "the note survives"
        );
        assert_eq!(env.group_of(&key(index)), None, "card is Ungrouped again");
    }
    env.group_set_selected("all");
    let after = env.coords();
    for (card_key, position) in &after {
        assert_eq!(
            before.get(card_key),
            Some(position),
            "dissolve never moves card {card_key}"
        );
    }
    assert_eq!(
        env.stored_notes_value(),
        Some(Value::Array(seed_values())),
        "the notes are not rewritten"
    );

    assert!(env.undo(), "Undo applies");
    let restored = match group_named(&env, A) {
        Some(group) => group,
        None => {
            assert!(false, "the project is back");
            return;
        }
    };
    assert_eq!(env.groups_selected(), restored.id, "its filter is restored");
    assert_eq!(
        env.filtered_keys(),
        vec![key(0), key(1), key(2)],
        "the three memberships are restored"
    );
    let stored = match env.stored_notes_value() {
        Some(value) => value,
        None => {
            assert!(false, "stored notes remain readable after undo");
            return;
        }
    };
    for (index, note) in seed_values().iter().enumerate() {
        let ts = note.get("ts").and_then(Value::as_i64);
        let saved = match stored.as_array().and_then(|items| {
            items.iter().find(|item| item.get("ts").and_then(Value::as_i64) == ts)
        }) {
            Some(item) => item.clone(),
            None => {
                assert!(false, "stored note {} exists after undo", SEED_TS[index]);
                continue;
            }
        };
        assert_eq!(
            saved.get("x").and_then(Value::as_i64),
            note.get("x").and_then(Value::as_i64),
            "Undo keeps x of {}",
            SEED_TS[index]
        );
        assert_eq!(
            saved.get("y").and_then(Value::as_i64),
            note.get("y").and_then(Value::as_i64),
            "Undo keeps y of {}",
            SEED_TS[index]
        );
    }

    let failed_store = seed_store();
    let mut failed = build_env(failed_store, false);
    failed.storage_fail(true);
    assert_eq!(failed.group_create("Broken"), None, "the write reports failure");
    assert!(!failed.retry_hidden, "a Retry action is offered");
    assert!(
        failed.groups_status_text.starts_with("Could not save"),
        "the failure is announced: {}",
        failed.groups_status_text
    );
    let phantom = failed
        .stored_groups_value()
        .and_then(|value| value.get("groups").cloned());
    assert_eq!(phantom, None, "nothing phantom was stored");
    failed.storage_fail(false);
    assert!(failed.group_retry(), "Retry saves the pending preference");
    let names = failed
        .groups_list()
        .into_iter()
        .map(|group| group.name)
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["Broken".to_string()]);
    assert!(failed.retry_hidden, "Retry hides after success");

    let mut menu = build_env(store.clone(), false);
    menu.group_set_selected("all");
    let groups = menu.groups_list();
    let a_id = match groups.iter().find(|group| group.name == A) {
        Some(group) => group.id.clone(),
        None => String::new(),
    };
    let card = match menu.card_for(&key(4)) {
        Some(card) => card,
        None => {
            assert!(false, "card renders a group menu");
            return;
        }
    };
    let labels = card.options.iter().map(|option| option.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels.first().map(String::as_str), Some("Ungrouped"), "Ungrouped is the first choice");
    assert!(labels.iter().any(|label| label == B), "project B is offered");
    assert!(labels.iter().any(|label| label == A), "project A is offered");
    assert!(menu.select_card_group(&key(4), &a_id), "change moves the note");
    assert_eq!(menu.group_of(&key(4)), Some(a_id.clone()), "the change moves the note");
    let again = match menu.card_for(&key(4)) {
        Some(card) => card,
        None => {
            assert!(false, "moved card is rendered again");
            return;
        }
    };
    assert_eq!(again.select_value, a_id, "the menu reflects the new project");

    let mut panel = build_env(store.clone(), false);
    assert!(panel.editor_toggle(), "Groups opens the panel");
    assert!(!panel.panel_hidden, "the panel is visible");
    panel.set_group_name("Panel project");
    panel.editor_create_click();
    let created = match group_named(&panel, "Panel project") {
        Some(group) => group,
        None => {
            assert!(false, "Create adds the group");
            return;
        }
    };
    assert_eq!(panel.group_name_value, "", "the field resets");
    let row = match panel.rows.iter().find(|row| row.group_id == created.id) {
        Some(row) => row,
        None => {
            assert!(false, "the panel lists the new group");
            return;
        }
    };
    assert!(
        row.count_text.contains("0 notes"),
        "it shows the note count: {}",
        row.count_text
    );
    assert!(
        panel.click_row_button(&created.id, "Rename"),
        "Rename button is bound"
    );
    assert_eq!(panel.editor_editing(), created.id, "Rename enters edit mode");
    assert_eq!(panel.group_name_value, "Panel project", "the field is prefilled");
    panel.set_group_name("Renamed project");
    panel.editor_create_click();
    assert!(
        panel
            .groups_list()
            .iter()
            .any(|group| group.name == "Renamed project"),
        "the rename is saved"
    );
    assert!(
        panel.rows.iter().any(|row| row.group_id == created.id),
        "renamed group stays listed"
    );
    assert!(
        panel.click_row_button(&created.id, "Dissolve"),
        "Dissolve button is bound"
    );
    assert_eq!(panel.confirmations.len(), 1, "dissolve asks before removing");
    assert!(
        !panel.groups_list().iter().any(|group| group.id == created.id),
        "the group is gone"
    );
    assert_eq!(panel.notes_list().len(), 6, "no note was deleted");

    let empty_store = seed_store();
    let mut empty = build_env(empty_store, false);
    let group = match empty.group_create("Nobody here") {
        Some(value) => value,
        None => {
            assert!(false, "empty-group fixture is created");
            return;
        }
    };
    empty.group_set_selected(&group.id);
    assert_eq!(empty.cards().len(), 0, "the board has no cards");
    assert_eq!(empty.notes_count, "0 of 6 notes", "the count explains the filter");
    assert!(
        empty
            .board_children
            .iter()
            .any(|child| child.text == "No notes in this group"),
        "the empty state is specific to the group"
    );
    assert!(
        empty
            .board_children
            .iter()
            .any(|child| child.text == "Show all notes"),
        "there is a clear filter action"
    );
    assert!(
        empty.click_board_child("Show all notes"),
        "empty-state action clears the filter"
    );
    assert_eq!(empty.groups_selected(), "all", "the action clears the filter");
    assert_eq!(empty.cards().len(), 6, "every card is back");

    for key_name in GROUP_KEYS {
        require_locale_key_line("botlib/locales/{locale}/apps.ftl", key_name);
    }
    for key_name in ["notes-count", "notes-groups-count", "notes-groups-option"] {
        require_locale_line_contains(
            "botlib/locales/{locale}/apps.ftl",
            key_name,
            "{count}",
        );
    }
    require_locale_line_contains(
        "botlib/locales/{locale}/apps.ftl",
        "notes-groups-option",
        "{name}",
    );
    require_locale_line_contains(
        "botlib/locales/{locale}/apps.ftl",
        "notes-groups-move-note",
        "{title}",
    );
}
