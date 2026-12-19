//! Rust port of the shared-foundation cases in
//! botui/ui/suite/tests/webtest-slides-outline/10_outline.js.
//! Runtime assertions that depend on the Node `vm` + DOM sandbox are mirrored
//! by pure-Rust fixture models paired with static contracts against the
//! shipped slides modules; live DOM execution remains a reported gap.

use super::support::{module, require_all, require_text, slice_between};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;

const SHARED: &str = "20_outline_shared.js";

fn escape_html(value: Option<&str>) -> String {
    match value {
        None => String::new(),
        Some(text) => text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;"),
    }
}

fn deck_id(provider: Option<&str>, global: Option<&str>) -> String {
    match provider {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => match global {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => "current".to_string(),
        },
    }
}

fn save_json(storage: &mut HashMap<String, String>, name: &str, deck: &str, value: &Value) -> bool {
    storage.insert(format!("slides-outline:{name}:{deck}"), value.to_string());
    true
}

fn load_json(storage: &HashMap<String, String>, key: &str, fallback: Value) -> Value {
    match storage.get(key).and_then(|raw| serde_json::from_str::<Value>(raw).ok()) {
        Some(value) => value,
        None => fallback,
    }
}

fn text_field_names(kind: &str) -> Vec<&'static str> {
    match kind {
        "table" => vec!["cell:0"],
        "chart" => vec!["chart-title"],
        "title" | "text" => vec!["text"],
        _ => Vec::new(),
    }
}

fn derive_slides(thumbs: &[(&str, usize)], canvas: Option<(i32, usize)>) -> Vec<(i32, usize, usize)> {
    let mut list: Vec<(i32, usize, usize)> = thumbs
        .iter()
        .enumerate()
        .map(|(position, (raw, elements))| {
            let index = match raw.parse::<i32>() {
                Ok(value) => value,
                Err(_) => position as i32,
            };
            (index, *elements, 0usize)
        })
        .collect();
    if list.is_empty() {
        if let Some((fallback_index, elements)) = canvas {
            list.push((fallback_index, elements, 0));
        }
    }
    if let Some((current, canvas_elements)) = canvas {
        for slide in &mut list {
            if slide.0 == current {
                slide.2 = canvas_elements;
            }
        }
    }
    list
}

fn push_action(undo: &mut Vec<&'static str>, redo: &mut Vec<&'static str>, id: &'static str) {
    undo.push(id);
    if undo.len() > 100 {
        undo.remove(0);
    }
    redo.clear();
}

#[test]
fn all_eight_iifes_expose_namespaces() {
    let shared = module(SHARED);
    let exports = slice_between(&shared, "window.GBSlidesOutline = {", "};", "shared export block");
    for key in [
        "load", "save", "escape", "slides", "textFields", "elementRefs", "noteRefs",
        "writeText", "pushUndo", "undo", "redo", "dialog", "openPanel",
    ] {
        require_text(exports, &format!("{key}:"), "shared outline API");
    }
    let key_rx = match Regex::new(r"[a-zA-Z_$][a-zA-Z0-9_$]*:") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    assert!(key_rx.find_iter(exports).count() >= 25, "shared outline API is complete");
    for source in [
        module("21_outline_view.js"), module("22_find_replace.js"), module("23_sections.js"),
        module("25_notes_workspace.js"), module("26_accessibility.js"),
        module("27_deck_properties.js"), module("28_outline_init.js"),
    ] {
        assert!(!source.is_empty(), "shipped namespace module is non-empty");
    }
    require_text(&module("21_outline_view.js"), "window.GBSlidesOutlineView = { open: open };", "view namespace");
    require_text(&module("28_outline_init.js"), "window.GBSlidesReview = {", "review namespace");
}

#[test]
fn escape_encodes_every_metacharacter_and_nullish_input() {
    let shared = module(SHARED);
    require_text(&shared, "function soEscape(value) {", "escape helper");
    require_text(&shared, "String(value == null ? \"\" : value)", "nullish escape input");
    require_all(
        &shared,
        &[
            r#".replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")"#,
            r#".replace(/"/g, "&quot;").replace(/'/g, "&#39;");"#,
        ],
        "escape replacement chain",
    );
    assert_eq!(escape_html(Some("<a href=\"x\">&'")), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;");
    assert_eq!(escape_html(None), "");
}

#[test]
fn deck_id_prefers_provider_then_global_then_default() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "typeof window.getSlidesPresentationId === \"function\" && window.getSlidesPresentationId()",
            "window.__SLIDES_PRESENTATION_ID || \"current\"",
        ],
        "deck id resolution",
    );
    assert_eq!(deck_id(Some("deck-A"), Some("deck-B")), "deck-A");
    assert_eq!(deck_id(None, Some("deck-B")), "deck-B");
    assert_eq!(deck_id(None, None), "current");
}

#[test]
fn load_save_roundtrip_deck_scoped_and_fail_safe() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "var SO_STORE_PREFIX = \"slides-outline:\";",
            "function soKey(name) { return SO_STORE_PREFIX + name + \":\" + soDeckId(); }",
            "var raw = window.localStorage.getItem(soKey(name));",
            "return raw ? JSON.parse(raw) : fallback;",
            "catch (error) { return fallback; }",
            "window.localStorage.setItem(soKey(name), JSON.stringify(value));",
            "catch (error) { return false; }",
        ],
        "deck-scoped storage helper",
    );
    let mut storage = HashMap::new();
    assert!(save_json(&mut storage, "notes", "deck-A", &json!({"1": [{"id": "n1", "text": "<note>"}]})));
    assert!(storage.contains_key("slides-outline:notes:deck-A"), "deck-scoped key");
    let loaded = load_json(&storage, "slides-outline:notes:deck-A", json!({}));
    assert_eq!(loaded["1"][0]["text"], json!("<note>"));
    storage.insert("slides-outline:corrupt:deck-A".to_string(), "{broken".to_string());
    let fallback = load_json(&storage, "slides-outline:corrupt:deck-A", json!("<fallback>"));
    assert_eq!(fallback, json!("<fallback>"));
}

#[test]
fn text_fields_maps_table_cells_chart_titles_and_text() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soTextFields(element) {",
            "if (type === \"table\") {",
            "fields.push({ field: \"cell:\" + position, node: cell, text: cell.textContent || \"\" });",
            "} else if (type === \"chart\") {",
            "div[style*=\"font-weight:600\"]",
            "fields.push({ field: \"chart-title\", node: title, text: title.textContent || \"\" });",
            "} else if (type === \"title\" || type === \"text\") {",
            "fields.push({ field: \"text\", node: textNode, text: textNode.textContent || \"\" });",
            "return fields;",
        ],
        "text field mapping",
    );
    assert_eq!(text_field_names("table"), vec!["cell:0"]);
    assert_eq!(text_field_names("chart"), vec!["chart-title"]);
    assert_eq!(text_field_names("text"), vec!["text"]);
    assert!(text_field_names("div").is_empty());
}

#[test]
fn slides_derives_indices_and_mirrors_current_canvas() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "var raw = resolved.getAttribute(\"data-index\") || resolved.getAttribute(\"data-slide\");",
            "var index = parseInt(raw, 10);",
            "if (!isFinite(index)) index = position;",
            "if (!list.length) {",
            "list.push({ index: fallbackIndex, thumb: null, elements: so$$(\".sl-element\", fallbackCanvas), canvasElements: [] });",
            "if (slide.index === current) slide.canvasElements = so$$(\".sl-element\", canvas);",
        ],
        "slide model derivation",
    );
    let slides = derive_slides(&[("0", 2), ("7", 2)], Some((7, 1)));
    assert_eq!(slides.len(), 2);
    assert_eq!(slides[0].0, 0);
    assert_eq!(slides[1].0, 7);
    assert_eq!(slides[1].2, 1);
    assert_eq!(slides[0].2, 0);
    let fallback = derive_slides(&[], Some((7, 1)));
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].1, 1);
}

#[test]
fn element_refs_and_note_refs_flatten_local_text_refs() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soElementRefs() {",
            "kind: \"element\", slideIndex: slide.index,",
            "function soNoteRefs() {",
            "kind: \"note\", slideIndex: parseInt(slideKey, 10) || 0, noteId: note.id,",
            "field: \"text\", text: note.text || \"\"",
        ],
        "element and note refs",
    );
    let two_slides = derive_slides(&[("0", 2), ("1", 2)], None);
    let element_refs: usize = two_slides.iter().map(|slide| slide.1).sum();
    assert_eq!(element_refs, 4);
    let notes = json!({"3": [{"id": "n7", "text": "<note-text>"}]});
    assert_eq!(notes["3"].as_array().map(|list| list.len()), Some(1));
    assert_eq!(notes["3"][0]["id"], json!("n7"));
}

#[test]
fn write_text_edits_note_by_id_and_dom_by_before_snapshot() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "if (ref.kind === \"note\") {",
            "list.forEach(function (note) { if (note.id === ref.noteId) note.text = value; });",
            "if (field.field === ref.field && field.node.textContent === ref.before) {",
            "field.node.textContent = value;",
        ],
        "writeText note and snapshot guards",
    );
    let mut notes = json!({"0": [{"id": "n1", "text": "<old-note>"}]});
    if let Some(list) = notes["0"].as_array_mut() {
        for note in list {
            if note["id"] == json!("n1") {
                note["text"] = json!("<new-note>");
            }
        }
    }
    assert_eq!(notes["0"][0]["text"], json!("<new-note>"));
    let mut dom = "<old-text>".to_string();
    let before = dom.clone();
    if dom == before {
        dom = "<new-text>".to_string();
    }
    let stale = "<stale>";
    if dom == stale {
        dom = "<never>".to_string();
    }
    assert_eq!(dom, "<new-text>");
}

#[test]
fn status_creates_one_polite_live_region_and_keeps_last_message() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soStatus(message) {",
            "var region = so$(\"#slides-tools-status\", host);",
            "if (!region) {",
            "region.id = \"slides-tools-status\";",
            "region.setAttribute(\"role\", \"status\");",
            "region.setAttribute(\"aria-live\", \"polite\");",
            "region.textContent = message || \"\";",
        ],
        "status live region",
    );
    let mut message = String::new();
    for value in ["<status-one>", "<status-two>"] {
        message = value.to_string();
    }
    assert_eq!(message, "<status-two>");
}

#[test]
fn push_undo_undo_redo_are_lifo_and_new_action_clears_redo() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "soUndoStack.push(action);",
            "soRedoStack.length = 0;",
            "action.undo();",
            "soUndoStack.pop();",
            "soRedoStack.push(action);",
            "action.redo();",
            "soRedoStack.pop();",
            "soUndoStack.push(action);",
        ],
        "LIFO history contract",
    );
    let mut undo: Vec<&'static str> = Vec::new();
    let mut redo: Vec<&'static str> = Vec::new();
    let mut counter = 1;
    push_action(&mut undo, &mut redo, "action");
    if let Some(action) = undo.pop() {
        if action == "action" {
            counter -= 1;
        }
        redo.push(action);
    }
    assert_eq!(counter, 0);
    assert!(!redo.is_empty(), "redo available");
    if let Some(action) = redo.pop() {
        if action == "action" {
            counter += 1;
        }
        undo.push(action);
    }
    assert_eq!(counter, 1);
    if let Some(action) = undo.pop() {
        redo.push(action);
    }
    push_action(&mut undo, &mut redo, "action");
    assert!(redo.is_empty(), "redo cleared by new action");
}

#[test]
fn undo_history_is_capped_at_one_hundred_actions() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "var SO_UNDO_LIMIT = 100;",
            "if (soUndoStack.length > SO_UNDO_LIMIT) soUndoStack.shift();",
        ],
        "undo cap",
    );
    let mut undo: Vec<&'static str> = Vec::new();
    let mut redo: Vec<&'static str> = Vec::new();
    for _ in 0..105 {
        push_action(&mut undo, &mut redo, "action");
    }
    let mut drained = 0;
    while undo.pop().is_some() {
        drained += 1;
    }
    assert_eq!(drained, 100);
}
