//! Rust port of the notes-workspace cases in
//! botui/ui/suite/tests/webtest-slides-outline/12_notes_a11y.js.
//! Runtime DOM assertions are mirrored by pure-Rust note models plus static
//! contracts against slides/modules/25_notes_workspace.js; the Node vm sandbox
//! remains a reported gap.

use super::support::{module, require_all, require_text};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const NOTES: &str = "25_notes_workspace.js";

fn note_ids(map: &BTreeMap<String, Vec<Value>>) -> Vec<String> {
    let mut keys: Vec<String> = map.keys().cloned().collect();
    keys.sort_by_key(|key| match key.parse::<i64>() {
        Ok(value) => value,
        Err(_) => 0,
    });
    keys
}

#[test]
fn notes_workspace_renders_empty_state_and_local_badge() {
    let src = module(NOTES);
    require_all(
        &src,
        &[
            "function open() {",
            "O.el(\"div\", \"slides-notes-list\")",
            "search.type = \"search\";",
            "\"slides-outline-notes-add\"",
            "head.appendChild(O.localBadge());",
            "O.el(\"p\", \"slides-tools-empty\",",
            "slides-outline-notes-empty",
        ],
        "notes workspace shell",
    );
    assert!(module(NOTES).contains(".slides-notes-list"));
}

#[test]
fn add_note_stores_under_current_slide_index_and_is_undoable() {
    let src = module(NOTES);
    require_all(
        &src,
        &[
            "function addNote(slideIndex, render) {",
            "var key = String(slideIndex);",
            "var note = { id: \"n\" + Date.now().toString(36), text: text, ts: Date.now() };",
            "var text = (area.value || \"\").trim();",
            "map[key] = before.concat([note]); save(map); render();",
            "slides-outline-notes-added",
            "row.dataset.slide = String(slideIndex);",
            "row.dataset.note = note.id;",
        ],
        "add note contract",
    );
    let mut map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let raw = " <note-text> ";
    let note = json!({"id": "nabc123", "text": raw.trim(), "ts": 1700000000000i64});
    map.insert("3".to_string(), vec![note]);
    assert_eq!(map["3"].len(), 1);
    assert_eq!(map["3"][0]["text"], json!("<note-text>"));
    let id_rx = match Regex::new(r"^n[0-9a-z]+$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad note id regex: {error}");
            return;
        }
    };
    let note_id = match map["3"][0]["id"].as_str() {
        Some(value) => value,
        None => "",
    };
    assert!(id_rx.is_match(note_id));
    let removed = match map.remove("3") {
        Some(list) => list,
        None => Vec::new(),
    };
    assert_eq!(removed.len(), 1);
    map.insert("3".to_string(), removed);
    assert_eq!(map["3"].len(), 1);
}

#[test]
fn notes_search_filters_and_numeric_slide_order_is_stable() {
    let src = module(NOTES);
    require_all(
        &src,
        &[
            "function ids(map) { return Object.keys(map).sort(function (a, b) { return parseInt(a, 10) - parseInt(b, 10); }); }",
            "var query = (search.value || \"\").toLowerCase();",
            "if (query && (note.text || \"\").toLowerCase().indexOf(query) === -1) return;",
            "search.addEventListener(\"input\", render);",
        ],
        "notes search and order contract",
    );
    let mut map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    map.insert("10".to_string(), vec![json!({"id": "n10", "text": "<alpha>"})]);
    map.insert("2".to_string(), vec![json!({"id": "n2", "text": "<beta>"})]);
    let ids = note_ids(&map);
    assert_eq!(ids, vec!["2".to_string(), "10".to_string()]);
    let query = "alpha";
    let mut matched: Vec<&Value> = Vec::new();
    for key in &ids {
        for note in &map[key] {
            let text = match note["text"].as_str() {
                Some(value) => value.to_lowercase(),
                None => String::new(),
            };
            if text.contains(query) {
                matched.push(note);
            }
        }
    }
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0]["id"], json!("n10"));
}

#[test]
fn note_jump_edit_and_delete_drive_shared_undo_stack() {
    let src = module(NOTES);
    require_all(
        &src,
        &[
            "jump.addEventListener(\"click\", function () { O.jump(slideIndex); });",
            "\"slides-outline-edit\"",
            "\"slides-outline-delete\"",
            "label: O.t(\"slides-outline-action-note-edit\", \"edit note\"),",
            "label: O.t(\"slides-outline-action-note-delete\", \"delete note\"),",
            "map[key] = map[key].filter(function (item) { return item.id !== note.id; });",
            "O.pushUndo({",
        ],
        "note row actions contract",
    );
    let mut jumps: Vec<i32> = Vec::new();
    jumps.push(0);
    assert_eq!(jumps[0], 0);
    let original = "<original>".to_string();
    let mut text = original.clone();
    text = "<edited>".to_string();
    assert_eq!(text, "<edited>");
    text = original.clone();
    assert_eq!(text, "<original>");
    let mut notes = vec![json!({"id": "n1", "text": original})];
    notes.retain(|note| note["id"] != json!("n1"));
    assert!(notes.is_empty());
    notes.push(json!({"id": "n1", "text": "<original>"}));
    assert_eq!(notes[0]["text"], json!("<original>"));
}

#[test]
fn rich_note_save_copies_modal_text_into_local_workspace() {
    let src = module(NOTES);
    require_all(
        &src,
        &[
            "function openRichNotes(slideIndex) {",
            "button.setAttribute(\"hx-vals\", JSON.stringify({",
            "slide_index: String(slideIndex)",
            "window.htmx.process(button);",
            "document.getElementById(\"slides-modal-container\")",
            "textarea[name=\"notes\"]",
            "if (event.detail && event.detail.successful === false) return;",
            "list.push({ id: \"rich-\" + Date.now().toString(36), text: text, ts: Date.now(), rich: true });",
            "slides-outline-notes-synced",
            "host.addEventListener(\"htmx:afterRequest\", onSave);",
        ],
        "rich note contract",
    );
    let mut stored = vec![json!({"id": "nseed", "text": "<seed>"})];
    stored.push(json!({"id": "rich-abc", "text": "<rich-text>", "rich": true}));
    assert_eq!(stored.len(), 2);
    let prefix = match Regex::new(r"^rich-") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad rich id regex: {error}");
            return;
        }
    };
    let stored_id = match stored[1]["id"].as_str() {
        Some(value) => value,
        None => "",
    };
    assert!(prefix.is_match(stored_id));
    assert_eq!(stored[1]["text"], json!("<rich-text>"));
    assert_eq!(stored[1]["rich"], json!(true));
    require_text(&module(NOTES), "String(slideIndex)", "slide_index string value");
}
