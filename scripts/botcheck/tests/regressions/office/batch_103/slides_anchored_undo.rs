use serde_json::{json, Value};

use super::slides_anchored_model::SlideModel;
use super::slides_anchored_registry::Style;
use super::support::{
    find_index, locale_catalog, read, require_match, require_text, LOCALES,
};

const SLIDES_ANCHORS: &str = "botui/ui/suite/slides/modules/09_undo_anchors.js";
const SLIDES_UNDO: &str = "botui/ui/suite/slides/modules/09_undo.js";
const SLIDES_PAYLOAD: &str = "botui/ui/suite/slides/modules/09b_undo_payload.js";
const SLIDES_DELTA: &str = "botui/ui/suite/slides/modules/13_delta.js";
const SLIDES_PLACE: &str = "botui/ui/suite/slides/modules/13_insert_place.js";
const SLIDES_HTML: &str = "botui/ui/suite/slides/slides.html";

fn bold() -> Style {
    SlideModel::style(&[("font_weight", "bold")])
}

fn plain() -> Style {
    SlideModel::style(&[("font_weight", "normal")])
}

#[test]
fn slides_clean_undo_reverts_style_and_redo_reapplies() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    assert_eq!(run.depth().0, 1, "the edit became one undo step");
    assert!(run.undo(), "the author's own edit is undoable");
    assert_eq!(
        run.element_style("el1"),
        Some("normal".to_string()),
        "the element is reverted locally"
    );
    assert_eq!(run.writes.len(), 1, "exactly one inverse write");
    assert_eq!(run.writes[0].url, "/api/slides/element/update");
    assert_eq!(
        run.writes[0].body.get("presentation_id"),
        Some(&json!("deck-A"))
    );
    assert_eq!(run.writes[0].body.get("slide_index"), Some(&json!(0)));
    assert_eq!(
        run.writes[0].body.get("element_id"),
        Some(&json!("el1"))
    );
    assert_eq!(
        run.writes[0].body.get("style").and_then(|s| s.get("font_weight")),
        Some(&json!("normal"))
    );
    assert!(run.redo(), "redo re-applies the recorded style");
    assert_eq!(run.element_style("el1"), Some("bold".to_string()));
    assert_eq!(run.writes[1].body.get("slide_index"), Some(&json!(0)));
}

#[test]
fn slides_undo_from_other_deck_is_dropped() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    run.show("deck-B", 0, Some(&[("el1", "normal")]));
    assert!(!run.undo(), "deck-B has nothing to undo");
    assert_eq!(run.writes.len(), 0, "inverse never written into deck-B");
    assert_eq!(run.element_style("el1"), Some("normal".to_string()));
    assert_eq!(run.depth().0, 0, "deck-A history not offered on deck-B");
    assert_eq!(run.bound_deck(), Some("deck-B".to_string()));
}

#[test]
fn slides_undo_refuses_peer_deleted_element_as_orphaned() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    run.remove_element("el1");
    assert!(!run.undo(), "there is no element left to revert");
    assert_eq!(run.writes.len(), 0, "no inverse for a deleted element");
    assert_eq!(run.depth().0, 1, "the step is kept, not silently consumed");
    assert!(!run.toasts.is_empty(), "the refusal is surfaced");
    let message = run.toasts[0].to_lowercase();
    assert!(
        message.contains("gone") || message.contains("no longer"),
        "toast explains the element is gone: {message}"
    );
}

#[test]
fn slides_peer_styled_element_refuses_undo() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    if let Some(element) = run.elements.get_mut("el1") {
        element.insert("fontWeight".to_string(), "italic".to_string());
    }
    assert!(!run.undo(), "the peer's value wins");
    assert_eq!(run.writes.len(), 0, "no blind write reached the transport");
    assert_eq!(run.element_style("el1"), Some("italic".to_string()));
    let message = run.toasts[0].to_lowercase();
    assert!(
        message.contains("collaborator") || message.contains("changed"),
        "skip names collaborator: {message}"
    );
}

#[test]
fn slides_undo_refuses_entry_on_another_slide() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "bold")]);
    run.style_edit("el1", &plain(), &bold());
    run.show("deck-A", 1, Some(&[("el1", "bold")]));
    assert!(!run.undo(), "undo refuses across slides");
    assert_eq!(run.writes.len(), 0, "nothing written for visible slide");
    assert_eq!(run.element_style("el1"), Some("bold".to_string()));
    assert_eq!(run.depth().0, 1, "the step stays for its own slide");
    assert!(run.toasts[0].to_lowercase().contains("another slide"));
}

#[test]
fn slides_inserted_slide_move_keeps_undo_with_element() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "bold")]);
    run.style_edit("el1", &plain(), &bold());
    assert!(run.shift("insertSpace", 0));
    run.show("deck-A", 1, None);
    assert!(run.undo(), "step still undoable on its new index");
    assert_eq!(run.writes.len(), 1, "exactly one inverse write");
    assert_eq!(run.writes[0].body.get("slide_index"), Some(&json!(1)));
    assert_eq!(run.writes[0].body.get("element_id"), Some(&json!("el1")));
}

#[test]
fn slides_deleted_slide_orphans_entries() {
    let mut run = SlideModel::boot("deck-A", 2, &[("el1", "bold")]);
    run.style_edit("el1", &plain(), &bold());
    assert!(run.shift("deleteSpace", 2));
    run.show("deck-A", 1, None);
    assert!(!run.undo(), "there is nothing left to revert");
    assert_eq!(run.writes.len(), 0, "deleted slide not recreated elsewhere");
    let message = run.toasts[0].to_lowercase();
    assert!(message.contains("gone") || message.contains("no longer"));
}

fn body_json(write_body: &Value, key: &str) -> Value {
    match write_body.get(key) {
        Some(value) => value.clone(),
        None => Value::Null,
    }
}

#[test]
fn slides_undo_delete_restores_on_anchor_slide() {
    let mut run = SlideModel::boot("deck-A", 3, &[("el1", "normal")]);
    run.record_delete("el1", 3);
    run.remove_element("el1");
    assert!(run.shift("insertSpace", 0));
    run.show("deck-A", 4, None);
    assert!(run.undo(), "the delete is undoable");
    let add = match run
        .writes
        .iter()
        .find(|write| write.url.contains("/element/add"))
    {
        Some(found) => found,
        None => {
            assert!(false, "the element is restored through add endpoint");
            return;
        }
    };
    assert_eq!(
        body_json(&add.body, "presentation_id"),
        json!("deck-A"),
        "restored into its own deck"
    );
    assert_eq!(
        body_json(&add.body, "slide_index"),
        json!(4),
        "restored onto anchor's slide"
    );
    assert_eq!(body_json(&add.body, "element_id"), json!("el1"));
    assert!(run.redo(), "redo deletes it again");
    let del = match run
        .writes
        .iter()
        .find(|write| write.url.contains("/element/delete"))
    {
        Some(found) => found,
        None => {
            assert!(false, "redo writes delete endpoint");
            return;
        }
    };
    assert_eq!(
        body_json(&del.body, "slide_index"),
        json!(4),
        "redo targets same slide"
    );
}

#[test]
fn slides_rebound_anchor_still_rewrites_visible_element() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    run.restore_anchors_empty();
    assert!(run.undo(), "the entry is still usable");
    assert_eq!(run.writes.len(), 1, "one inverse write");
    assert_eq!(
        body_json(&run.writes[0].body, "presentation_id"),
        json!("deck-A")
    );
    assert_eq!(body_json(&run.writes[0].body, "slide_index"), json!(0));
    assert_eq!(run.element_style("el1"), Some("normal".to_string()));
}

#[test]
fn slides_anchors_are_stored_per_deck_without_foreign_anchors() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    let foreign = run.create_foreign_anchor(7, 4, 4);
    assert!(run.persist(), "the slides registry is persisted");
    let key = "gb-undo-anchors:slides:deck-A";
    let raw = match run.stored.get(key) {
        Some(value) => value.clone(),
        None => {
            assert!(false, "stored under the deck's own key");
            return;
        }
    };
    let saved: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "saved anchors parse: {error}");
            return;
        }
    };
    let mut refs: Vec<String> = Vec::new();
    if let Some(anchors) = saved.get("anchors").and_then(|value| value.as_object()) {
        for anchor in anchors.values() {
            if let Some(reference) = anchor.get("ref").and_then(|value| value.as_str()) {
                refs.push(reference.to_string());
            }
        }
    }
    assert_eq!(refs.len(), 1, "only this app's anchored elements stored");
    assert_eq!(refs[0], "el1", "element id travels with the anchor");
    assert!(
        run.registry.resolve_anchor(foreign).is_some(),
        "a foreign anchor is left alone"
    );
}

#[test]
fn slides_anchor_row_does_not_collide_with_worksheet_cell() {
    let mut run = SlideModel::boot("deck-A", 0, &[("el1", "normal")]);
    run.style_edit("el1", &plain(), &bold());
    let mine: Vec<u32> = run.registry.anchors.keys().cloned().collect();
    assert_eq!(mine.len(), 1, "one anchor created for edited element");
    let anchor = match run.registry.anchors.get(&mine[0]) {
        Some(found) => found,
        None => {
            assert!(false, "anchor exists");
            return;
        }
    };
    assert_eq!(anchor.row, -1, "it sits on a row no worksheet has");
    let sheet_anchor = run.registry.anchor_at(0, 0, 0);
    assert_ne!(
        sheet_anchor.to_string(),
        mine[0].to_string(),
        "the sheet gets an anchor of its own"
    );
    let resolved = match run.registry.resolve_anchor(sheet_anchor) {
        Some(point) => point,
        None => {
            assert!(false, "sheet anchor resolves");
            return;
        }
    };
    assert_eq!(resolved.1, 0, "the sheet's anchor keeps its cell");
}

#[test]
fn slides_static_module_order_and_contracts() {
    let html = read(SLIDES_HTML);
    let anchors_at = find_index(
        &html,
        "/suite/slides/modules/09_undo_anchors.js",
        "anchor module loaded",
    );
    let payload_at = find_index(
        &html,
        "/suite/slides/modules/09b_undo_payload.js",
        "payload module loaded",
    );
    let undo_at = find_index(
        &html,
        "/suite/slides/modules/09_undo.js",
        "history module loaded",
    );
    assert!(
        anchors_at < undo_at && payload_at < undo_at,
        "both load before history"
    );
    let source = read(SLIDES_UNDO);
    require_text(&source, "function bindDeck()", "history scoped to deck");
    require_text(&source, "deck: getDeckId()", "every entry records deck");
    require_text(&source, "anchor: anchor,", "every entry records anchor");
    require_text(
        &source,
        "function targetSlide(action)",
        "writes resolve anchor slide",
    );
    require_text(
        &source,
        "function blockedReason(action)",
        "foreign entries detected",
    );
    require_text(
        &source,
        "function refuse(action, stack, reason)",
        "refusal keeps step",
    );
    assert!(
        !source.contains("slide_index: getSlideIndex()"),
        "no undo write resolves visible slide at undo time"
    );
    require_text(
        &read(SLIDES_ANCHORS),
        "function blockedReason(action, exists)",
        "anchor module decides other/orphaned",
    );
    require_text(
        &read(SLIDES_DELTA),
        r#"shift("insertSpace", item.position)"#,
        "delta-driven addSlide shifts registry",
    );
    require_text(
        &read(SLIDES_PLACE),
        r#"shift("insertSpace", at)"#,
        "inserting a layout shifts registry",
    );
    require_text(
        &read(SLIDES_PAYLOAD),
        "function build(el, slideIndex, deckId)",
        "delete payload records deck",
    );
}

#[test]
fn slides_locales_explain_refusals() {
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in [
            "collab-undo-other-slide",
            "collab-undo-element-gone",
            "collab-undo-other-deck",
        ] {
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*=\s*\S"),
                &format!("{locale} must define {key}"),
            );
        }
    }
}
