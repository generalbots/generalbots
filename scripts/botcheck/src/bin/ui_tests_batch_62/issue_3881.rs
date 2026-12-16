use super::insert_model::InsertHub;
use super::support::{require_absent, require_text, suite};
use serde_json::Value;

fn select_heading(hub: &mut InsertHub) {
    hub.open();
    hub.set_category("text");
    hub.select("text-heading");
}

#[test]
fn slides_insert_category_disarm_3881() {
    let fields = suite("slides/modules/11b_insert_fields.js");
    let dialog = suite("slides/modules/11_insert_dialog.js");
    let actions = suite("slides/modules/12_insert_actions.js");
    require_text(
        &fields,
        "SlidesInsertHub.reconcileSelection",
        "no selection reconciliation",
    );
    require_text(
        &fields,
        "SlidesInsertHub.clearSelection",
        "no explicit selection clear",
    );
    require_text(
        &dialog,
        "this.reconcileSelection(items)",
        "renderGrid does not reconcile",
    );
    require_text(
        &actions,
        "this.visibleItem(this.items())",
        "doInsert does not commit only the visible choice",
    );
    for (index, source) in [fields.as_str(), dialog.as_str(), actions.as_str()]
        .iter()
        .enumerate()
    {
        require_absent(
            source,
            r"(?i)<script|cdn\.|unpkg|jsdelivr|cdnjs|playwright|puppeteer",
            &format!("remote or banned asset in insert module {index}"),
        );
    }

    // Heading then Shapes disarms the hidden item before any click.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    select_heading(&mut hub);
    assert!(!hub.insert_disabled, "the Heading did not arm Insert");
    assert!(
        hub.preview_has_caption,
        "Heading preview missing"
    );
    assert_eq!(
        hub.options_children, 1,
        "Heading text field missing"
    );
    assert!(
        hub.shell_has_fields,
        "Heading fields not revealed"
    );
    hub.set_category("shapes");
    assert_eq!(hub.category, "shapes", "category did not change");
    assert!(
        hub.selected_id.is_none(),
        "the hidden Heading stayed selected"
    );
    assert_eq!(
        hub.selected_cards_join(),
        "",
        "a card is still marked selected"
    );
    assert!(
        hub.insert_disabled,
        "Insert stays enabled for the hidden Heading"
    );
    assert_eq!(
        hub.preview_children, 0,
        "the Heading preview survived the switch"
    );
    assert_eq!(
        hub.options_children, 0,
        "the Heading fields survived the switch"
    );
    assert!(
        !hub.shell_has_fields,
        "the fields pane is still revealed"
    );
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "status still announces the Heading"
    );
    assert!(
        hub.visible_item(&hub.items()).is_none(),
        "the hidden Heading is still a visible choice"
    );
    assert!(
        hub.find_item("text-heading").is_some(),
        "the catalog itself lost the Heading"
    );
    hub.close();

    // Clicking Insert after the switch inserts nothing.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    select_heading(&mut hub);
    hub.set_category("shapes");
    hub.insert_click();
    hub.do_insert();
    assert!(
        hub.fetch_calls.is_empty(),
        "a hidden Heading reached the network after the switch"
    );
    assert_ne!(
        hub.status, "<slides-insert-status-inserting>",
        "the hub claimed an insertion"
    );
    hub.close();

    // A zero-result search clears the choice and disables Insert.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    select_heading(&mut hub);
    hub.search_input("zzzz-no-match");
    assert!(
        hub.selected_id.is_none(),
        "the selection outlived the empty grid"
    );
    assert!(
        hub.insert_disabled,
        "Insert stayed enabled with no visible match"
    );
    assert_eq!(
        hub.preview_children, 0,
        "the preview outlived the empty grid"
    );
    assert_eq!(
        hub.options_children, 0,
        "the fields outlived the empty grid"
    );
    assert_eq!(
        hub.selected_cards_join(),
        "",
        "a card is still marked selected in an empty grid"
    );
    assert!(
        hub.grid_has_empty,
        "the empty-state hint is missing"
    );
    assert_eq!(
        hub.status, "<slides-insert-empty>",
        "status does not explain the empty grid"
    );
    hub.do_insert();
    assert!(
        hub.fetch_calls.is_empty(),
        "a hidden Heading reached the network from an empty search"
    );
    hub.close();

    // A search that filters the chosen item clears it; clearing does not restore it.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    select_heading(&mut hub);
    hub.search_input("body");
    assert!(
        hub.card_index("text-heading").is_none(),
        "the search did not filter the Heading out"
    );
    assert!(
        hub.card_index("text-body").is_some(),
        "the search hid the matching Body text"
    );
    assert!(
        hub.selected_id.is_none(),
        "the filtered Heading stayed selected"
    );
    assert!(
        hub.insert_disabled,
        "Insert stayed enabled for a filtered Heading"
    );
    hub.search_input("");
    assert!(
        hub.card_index("text-heading").is_some(),
        "the Heading did not come back"
    );
    assert!(
        hub.selected_id.is_none(),
        "clearing the search resurrected the old choice"
    );
    assert!(
        hub.insert_disabled,
        "clearing the search re-armed Insert"
    );
    assert_eq!(
        hub.preview_children, 0,
        "clearing the search restored the old preview"
    );
    hub.close();

    // Returning to the original category does not resurrect the choice.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    select_heading(&mut hub);
    hub.set_category("shapes");
    hub.set_category("text");
    assert!(
        hub.selected_id.is_none(),
        "the old Heading came back on its own category"
    );
    assert!(
        hub.insert_disabled,
        "Insert re-armed without a new selection"
    );
    assert_eq!(
        hub.preview_children, 0,
        "the old preview returned"
    );
    assert_eq!(
        hub.selected_cards_join(),
        "",
        "a card is marked selected without a click"
    );
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "status names an unselected item"
    );
    hub.close();

    // Enter on a visible Shape inserts only that Shape.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("text");
    hub.select("text-heading");
    hub.set_category("shapes");
    let Some(star_index) = hub.card_index("shape-star") else {
        assert!(false, "the Shape card is missing from the visible grid");
        return;
    };
    hub.on_card_key(star_index, "Enter");
    assert_eq!(
        hub.selected_id.as_deref(),
        Some("shape-star"),
        "Enter did not select the visible Shape"
    );
    assert!(
        !hub.insert_disabled,
        "the visible Shape did not arm Insert"
    );
    hub.do_insert();
    let calls = hub.insert_fetch_calls();
    assert_eq!(
        calls.len(),
        1,
        "the Shape insert posted {} elements",
        calls.len()
    );
    let body = &calls[0].body;
    assert_eq!(
        body.get("element_type").and_then(Value::as_str),
        Some("shape"),
        "posted element_type is not shape"
    );
    assert_eq!(
        body.get("shape_type").and_then(Value::as_str),
        Some("star"),
        "posted shape_type is not star"
    );
    assert!(
        body.get("font_size").is_none() && body.get("font_weight").is_none(),
        "the hidden Heading style leaked into the Shape"
    );
    let shape_text = body
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(
        !shape_text.contains("Your text here"),
        "the hidden Heading text leaked into the Shape"
    );
    drop(calls);
    hub.close();

    // A visible Heading selected again still inserts its own text.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("text");
    hub.select("text-heading");
    hub.set_category("shapes");
    hub.set_category("text");
    let Some(heading_index) = hub.card_index("text-heading") else {
        assert!(false, "the Heading card is missing after switching back");
        return;
    };
    hub.click_card(heading_index);
    assert_eq!(
        hub.selected_id.as_deref(),
        Some("text-heading"),
        "re-clicking the Heading did not select it"
    );
    assert!(
        !hub.insert_disabled,
        "the re-selected Heading did not arm Insert"
    );
    hub.do_insert();
    let calls = hub.insert_fetch_calls();
    assert_eq!(
        calls.len(),
        1,
        "the visible Heading did not insert"
    );
    let body = &calls[0].body;
    assert_eq!(
        body.get("element_type").and_then(Value::as_str),
        Some("text"),
        "the visible Heading lost its element type"
    );
    assert_eq!(
        body.get("font_size").and_then(Value::as_i64),
        Some(32),
        "the Heading fontSize was lost"
    );
    assert_eq!(
        body.get("font_weight").and_then(Value::as_str),
        Some("bold"),
        "the Heading style was lost"
    );
    drop(calls);
    hub.close();

    // A canvas drop cannot fall back to a card the grid no longer lists.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("text");
    assert!(
        hub.card_index("text-heading").is_some(),
        "the Heading card is missing before drag"
    );
    hub.drag_start("text-heading");
    assert_eq!(
        hub.drag_payload.as_ref().map(|drag| drag.id.as_str()),
        Some("text-heading"),
        "dragstart did not cache the Heading"
    );
    hub.set_category("shapes");
    assert!(
        hub.drag_payload.is_none(),
        "the stale Heading drag survived the category switch"
    );
    hub.drop_on_canvas(10.0, 20.0);
    assert!(
        hub.fetch_calls.is_empty(),
        "the canvas drop inserted the hidden Heading"
    );
    assert!(
        hub.dialog.is_some(),
        "the ignored drop closed the hub"
    );
    assert!(
        hub.card_index("shape-star").is_some(),
        "the Shape card is missing after the ignored drop"
    );
    hub.drag_start("shape-star");
    hub.drop_on_canvas(10.0, 20.0);
    let calls = hub.insert_fetch_calls();
    assert_eq!(
        calls.len(),
        1,
        "the visible Shape drop was lost"
    );
    let body = &calls[0].body;
    assert_eq!(
        body.get("element_type").and_then(Value::as_str),
        Some("shape")
    );
    assert_eq!(
        body.get("shape_type").and_then(Value::as_str),
        Some("star"),
        "the visible Shape drop posted the wrong element"
    );
    assert_eq!(body.get("x").and_then(Value::as_f64), Some(10.0));
    assert_eq!(body.get("y").and_then(Value::as_f64), Some(20.0));
    drop(calls);
}
