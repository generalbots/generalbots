use super::notes_groups_stub::{
    build_env, seed_store, seed_values, Env, A, B, SEED_TS,
};
use super::support::{require_text, suite};

#[test]
fn notes_groups_stub_dom_harness_contract() {
    let scripts = [
        ("notes/notes.js", "window.GBNotes = {"),
        ("notes/modules/18_groups.js", "window.GBNotesGroups = {"),
        ("notes/modules/18b_group_editor.js", "window.GBNotesGroupEditor = {"),
        ("notes/modules/11_render.js", "window.GBNotesRender = {"),
        ("notes/modules/16_placement.js", "window.GBNotesPlacement = {"),
        ("notes/modules/20_arrange.js", "window.GBNotesArrange = {"),
        ("notes/modules/30_recover.js", "window.GBNotesRecover = {"),
    ];
    for (path, marker) in scripts {
        let source = suite(path);
        require_text(&source, marker, "stub harness module exists");
    }

    let store = seed_store();
    let mut env = build_env(store.clone(), false);
    assert_eq!(env.cards().len(), 6, "all six fixture cards render");
    assert_eq!(env.filtered_keys().len(), 6, "every fixture key is listed");
    let expected_keys = SEED_TS
        .iter()
        .map(|ts| ts.to_string())
        .collect::<Vec<_>>();
    assert_eq!(env.filtered_keys(), expected_keys, "seed keys are stable timestamps");

    let first = match env.card_for(&SEED_TS[0].to_string()) {
        Some(card) => card,
        None => {
            assert!(false, "first seed card exists");
            return;
        }
    };
    assert_eq!(first.left, "16px", "saved x coordinate is preserved");
    assert_eq!(first.top, "16px", "saved y coordinate is preserved");

    let last = match env.card_for(&SEED_TS[5].to_string()) {
        Some(card) => card,
        None => {
            assert!(false, "coordinate-less seed card receives a slot");
            return;
        }
    };
    // The 220px card at x=496 reaches x=716, so the grid column at x=712 is
    // blocked; the first free slot is the next column at x=944.
    assert_eq!(last.left, "944px", "free slot respects saved card bounds");
    assert_eq!(last.top, "16px", "free slot starts on the first row");

    let coords = env.coords();
    assert_eq!(coords.len(), 6, "coords helper covers every card");
    assert_eq!(
        seed_values().len(),
        6,
        "seed fixture has all six synthetic notes"
    );

    let list = build_env(store, true);
    assert_eq!(list.cards().len(), 6, "list view renders every card");
    let list_coords = list.coords();
    assert!(
        list_coords.values().all(|position| position == ","),
        "list view cards carry no board coordinates"
    );

    let group = match env.group_create(A) {
        Some(value) => value,
        None => {
            assert!(false, "group creation works in the harness");
            return;
        }
    };
    assert_eq!(
        env.select_card_group(&SEED_TS[0].to_string(), &group.id),
        true,
        "card menu can move a card"
    );
    assert_eq!(
        env.card_for(&SEED_TS[0].to_string()).map(|card| card.select_value.clone()),
        Some(group.id.clone()),
        "card menu reflects the selected group"
    );

    let other = match env.group_create(B) {
        Some(value) => value,
        None => {
            assert!(false, "second group creation works");
            return;
        }
    };
    env.editor_toggle();
    env.set_group_name("Harness");
    env.editor_create_click();
    let has_button = env.rows.iter().any(|row| {
        row.group_id != group.id
            && row.group_id != other.id
            && row.buttons.iter().any(|button| button.aria_label.starts_with("Rename"))
    });
    assert!(has_button, "rowButton helper finds the labelled action");
    assert!(Env::key_of(&seed_values()[0]) == SEED_TS[0].to_string());
}
