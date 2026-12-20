use super::insert_catalog::{si_fill, si_t_fallback, InsertItem};
use super::insert_model::InsertHub;
use super::support::{index_of, require_text, suite};

fn reuse_item(slide: usize, element: usize) -> InsertItem {
    InsertItem {
        id: format!("reuse-{slide}-{element}"),
        category: "reuse".to_string(),
        kind: "reuse".to_string(),
        key: "slides-insert-reuse-item".to_string(),
        fallback: "Reuse element".to_string(),
        keywords: "reuse copy text".to_string(),
        shape_type: None,
        font_size: None,
        weight: None,
        options: Vec::new(),
        media_source: None,
        layout: None,
        label_suffix: "<slides-insert-reuse-slide>".to_string(),
    }
}

#[test]
fn slides_reuse_stale_3882() {
    let catalog_source = suite("slides/modules/10_insert_catalog.js");
    require_text(
        &catalog_source,
        "function siFill(text, params)",
        "fallback interpolation helper exists",
    );
    require_text(
        &catalog_source,
        "value = value.split(\"{\" + name + \"}\").join(token);",
        "plain token form is filled",
    );
    require_text(
        &catalog_source,
        "value = value.split(\"{$\" + name + \"}\").join(token);",
        "Fluent compact token form is filled",
    );
    require_text(
        &catalog_source,
        "value = value.split(\"{ $\" + name + \" }\").join(token);",
        "Fluent spaced token form is filled",
    );

    // The no-provider fallback interpolates the deck error.
    let plain = si_t_fallback(
        "slides-insert-reuse-failed",
        "Deck unavailable: {error}",
        &[("error", "HTTP 404")],
    );
    assert_eq!(
        plain, "Deck unavailable: HTTP 404",
        "fallback leaked a token: {plain}"
    );
    let fluent = si_fill(
        "Deck unavailable: { $error }",
        &[("error", "HTTP 404")],
    );
    assert_eq!(
        fluent, "Deck unavailable: HTTP 404",
        "Fluent token was not filled: {fluent}"
    );

    // The reuse module ships after the dialog module.
    let html = suite("slides/slides.html");
    let reuse = index_of(&html, "11a_insert_reuse.js", "reuse module script");
    let dialog = index_of(&html, "11_insert_dialog.js", "dialog module script");
    let fields = index_of(&html, "11b_insert_fields.js", "fields module script");
    assert!(
        reuse > dialog,
        "the reuse module is not loaded after the dialog"
    );
    assert!(
        reuse < fields,
        "the reuse module is not loaded before the fields module"
    );

    // A delayed Reuse failure stays in the Reuse tab.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("reuse");
    let Some(request) = hub.reuse_request else {
        assert!(false, "Reuse did not request the deck");
        return;
    };
    assert_eq!(
        hub.deck_load_calls().len(),
        1,
        "Reuse did not request the deck"
    );
    assert_eq!(
        hub.status, "<slides-insert-reuse-loading>",
        "Reuse did not announce the load"
    );
    hub.set_category("text");
    let text_cards = hub.card_ids_join();
    assert!(
        text_cards.contains("text-body"),
        "Text did not render its items"
    );
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "Text inherited the Reuse status"
    );
    hub.finish_reuse_error(request, "HTTP 404");
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "a late Reuse failure wrote the Text status"
    );
    assert_eq!(
        hub.card_ids_join(),
        text_cards,
        "a late Reuse failure re-rendered the Text grid"
    );
    assert_eq!(
        hub.reuse_status, "error",
        "Reuse did not retain its failure"
    );
    assert_eq!(
        hub.reuse_error, "HTTP 404",
        "Reuse did not retain its failure message"
    );
    hub.set_category("reuse");
    assert_eq!(
        hub.status, "<slides-insert-reuse-failed>",
        "Reuse lost its failure message"
    );
    assert!(
        hub.grid_has_retry,
        "Reuse failure has no retry"
    );
    hub.close();

    // A reply for a closed hub is ignored.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("reuse");
    let Some(request) = hub.reuse_request else {
        assert!(false, "Reuse did not request the deck");
        return;
    };
    hub.close();
    hub.open();
    let recent_cards = hub.card_ids_join();
    hub.finish_reuse_error(request, "HTTP 404");
    assert_eq!(
        hub.reuse_status, "idle",
        "a stale reply changed the new hub"
    );
    assert_eq!(hub.reuse_error, "", "a stale reply stored an error");
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "a stale reply wrote the new status"
    );
    assert_eq!(
        hub.card_ids_join(),
        recent_cards,
        "a stale reply re-rendered the new grid"
    );
    hub.close();

    // A delayed Reuse success does not repaint another tab.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("reuse");
    let Some(request) = hub.reuse_request else {
        assert!(false, "Reuse did not request the deck");
        return;
    };
    hub.set_category("media");
    let media_cards = hub.card_ids_join();
    assert!(
        media_cards.contains("media-image"),
        "Media did not render its items"
    );
    hub.finish_reuse_success(request, vec![reuse_item(0, 0)]);
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "a late Reuse success wrote the Media status"
    );
    assert_eq!(
        hub.card_ids_join(),
        media_cards,
        "a late Reuse success re-rendered Media"
    );
    assert_eq!(
        hub.reuse_status, "ready",
        "Reuse did not adopt the deck"
    );
    assert_eq!(
        hub.reuse_items.len(),
        1,
        "Reuse adopted the wrong number of items"
    );
    hub.set_category("reuse");
    assert_eq!(
        hub.card_ids_join(),
        "reuse-0-0",
        "Reuse did not render its items"
    );
    assert_eq!(
        hub.status, "<slides-insert-status-ready>",
        "Reuse did not resume its ready status"
    );
    hub.close();

    // Reuse recovery retries and an empty deck is not unavailable.
    let mut hub = InsertHub::new();
    hub.reset_for_test();
    hub.open();
    hub.set_category("reuse");
    let Some(request) = hub.reuse_request else {
        assert!(false, "Reuse did not request the deck");
        return;
    };
    hub.finish_reuse_error(request, "HTTP 503");
    assert_eq!(
        hub.reuse_status, "error",
        "the deck failure was not stored"
    );
    assert_eq!(
        hub.status, "<slides-insert-reuse-failed>",
        "the failure is not Reuse-specific"
    );
    assert!(
        hub.grid_has_retry,
        "the deck failure offered no retry"
    );
    let Some(retry_request) = hub.retry_reuse() else {
        assert!(false, "retry did not start a new deck load");
        return;
    };
    assert_eq!(
        hub.deck_load_calls().len(),
        2,
        "retry did not reload the deck"
    );
    hub.finish_reuse_success(retry_request, Vec::new());
    assert_eq!(
        hub.reuse_status, "empty",
        "an empty deck is not reported as empty"
    );
    assert_eq!(
        hub.status, "<slides-insert-reuse-empty>",
        "the empty status is wrong"
    );
    assert!(
        !hub.grid_has_retry,
        "an empty deck offered retry"
    );
    hub.close();
}
