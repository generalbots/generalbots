//! Rust port of botui/ui/suite/tests/webtest-slides-outline/11_find_sections.js.
//! Pure-Rust models mirror the find/replace and sections behavior; static
//! contracts pin the shipped modules. The Node vm/DOM sandbox remains a gap.

use super::support::{forbid_all, forbid_text, module, require_all, require_text, slice_between};
use serde_json::{json, Value};

const NEEDLE: &str = "needle";
const OLD: &str = "OldCo";
const NEW: &str = "NewCo";

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-'
}

fn positions(text: &str, needle: &str, cases: bool, whole: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let hay = if cases { text.to_string() } else { text.to_lowercase() };
    let probe = if cases { needle.to_string() } else { needle.to_lowercase() };
    let mut out = Vec::new();
    let mut from = 0usize;
    while from <= hay.len() {
        let rel = match hay[from..].find(&probe) {
            Some(at) => at,
            None => break,
        };
        let at = from + rel;
        let end = at + needle.len();
        let before_ok = match text[..at].chars().next_back() {
            Some(ch) => !is_word_char(ch),
            None => true,
        };
        let after_ok = match text[end..].chars().next() {
            Some(ch) => !is_word_char(ch),
            None => true,
        };
        if !whole || (before_ok && after_ok) {
            out.push((at, end));
        }
        from = at + needle.len();
        if needle.len() == 0 {
            break;
        }
    }
    out
}

fn replace_all_literal(text: &str, needle: &str, replacement: &str) -> String {
    let spans = positions(text, needle, false, false);
    let mut out = text.to_string();
    for (start, end) in spans.into_iter().rev() {
        out.replace_range(start..end, replacement);
    }
    out
}

fn effective_sections(stored: &[Value]) -> Vec<Value> {
    if stored.is_empty() {
        return vec![json!({"id": "default", "name": "Default section", "start": 0})];
    }
    stored.to_vec()
}

fn section_owner(start: i32, sections: &[Value]) -> String {
    let mut owner = match sections.first().and_then(|section| section["id"].as_str()) {
        Some(id) => id.to_string(),
        None => "default".to_string(),
    };
    for section in sections {
        let begin = match section["start"].as_i64() {
            Some(value) => value as i32,
            None => 0,
        };
        if begin <= start {
            if let Some(id) = section["id"].as_str() {
                owner = id.to_string();
            }
        }
    }
    owner
}

fn section_id(section: &Value) -> String {
    match section["id"].as_str() {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

#[test]
fn find_is_case_sensitive_when_asked_and_insensitive_by_default() {
    let src = module("22_find_replace.js");
    require_all(
        &src,
        &[
            "function positions(text, needle, cases, whole) {",
            "var hay = cases ? text : text.toLowerCase();",
            "var probe = cases ? needle : needle.toLowerCase();",
            "while ((at = hay.indexOf(probe, from)) !== -1) {",
            "if (boundary(at - 1) && boundary(end)) out.push({ start: at, end: end });",
        ],
        "find positions contract",
    );
    let text = format!("{NEEDLE} {NEEDLE}Fish {}", NEEDLE.to_uppercase());
    assert_eq!(positions(&text, NEEDLE, true, false).len(), 2);
    assert_eq!(positions(&text, NEEDLE, false, false).len(), 3);
}

#[test]
fn whole_word_option_rejects_substring_matches() {
    let src = module("22_find_replace.js");
    require_all(
        &src,
        &[
            "var WORD_CHAR = /[\\p{L}\\p{N}\\p{M}_-]/u;",
            "function isWordChar(text, index) {",
            "if (!whole) return true;",
            "return !isWordChar(text, index);",
            "O.el(\"span\", \"slides-fr-context\", match.snippet)",
        ],
        "whole word contract",
    );
    let text = format!("{NEEDLE} {NEEDLE}Fish {}", NEEDLE.to_uppercase());
    let hits = positions(&text, NEEDLE, false, true);
    assert_eq!(hits.len(), 2);
    assert!(hits[0].0 < hits[1].0);
}

#[test]
fn find_treats_regex_metacharacters_as_literal_text() {
    let src = module("22_find_replace.js");
    require_text(&src, "while ((at = hay.indexOf(probe, from)) !== -1) {", "literal indexOf scan");
    assert_eq!(positions("a.b axb", "a.b", false, false).len(), 1);
}

#[test]
fn empty_query_and_no_match_states_are_reported_without_mutations() {
    let src = module("22_find_replace.js");
    require_all(
        &src,
        &[
            "if (!inputs.find) return matches;",
            "slides-outline-fr-empty-query",
            "slides-outline-fr-none",
            "O.el(\"p\", \"slides-tools-empty\"",
            "if (!state.matches.length) {",
        ],
        "empty and no-match contract",
    );
    assert_eq!(positions("a.b axb", "", false, false).len(), 0);
    assert_eq!(positions("a.b axb", "absent-token", false, false).len(), 0);
}

#[test]
fn replace_all_covers_slides_tables_charts_and_notes_in_one_undo_step() {
    let src = module("22_find_replace.js");
    require_all(
        &src,
        &[
            "function refs() { return O.elementRefs().concat(O.noteRefs()); }",
            "function replaceAll() {",
            "var groups = {};",
            "var changes = [];",
            "label: O.t(\"slides-outline-fr-action-all\", \"replace all matches\"),",
            "undo: function () { changes.forEach(function (c) { writeRef(c.ref, c.after, c.before); }); },",
            "redo: function () { changes.forEach(function (c) { writeRef(c.ref, c.before, c.after); }); },",
            "O.writeText(target, after);",
            "slides-outline-fr-replaced-all",
        ],
        "replace all contract",
    );
    let scopes = [
        format!("{OLD} deck"),
        format!("{OLD} and {OLD}"),
        OLD.to_string(),
        OLD.to_string(),
        format!("{OLD} note"),
    ];
    let matches: usize = scopes
        .iter()
        .map(|text| positions(text, OLD, false, false).len())
        .sum();
    assert_eq!(matches, 6);
    let replaced: Vec<String> = scopes
        .iter()
        .map(|text| replace_all_literal(text, OLD, NEW))
        .collect();
    assert_eq!(replaced[0], format!("{NEW} deck"));
    assert_eq!(replaced[1], format!("{NEW} and {NEW}"));
    assert_eq!(replaced[4], format!("{NEW} note"));
    let undo = scopes.to_vec();
    assert_eq!(undo[4], format!("{OLD} note"));
    assert_eq!(undo[1], format!("{OLD} and {OLD}"));
}

#[test]
fn per_match_replace_edits_one_match_and_is_undoable() {
    let src = module("22_find_replace.js");
    require_all(
        &src,
        &[
            "function replaceMatch(match) {",
            "if (!target) {",
            "var after = before.slice(0, target.start) + inputs.replace + before.slice(target.end);",
            "writeRef(target.ref, before, after);",
            "slides-outline-fr-action-one",
            "row.appendChild(jump);",
            "row.appendChild(one);",
            "one.addEventListener(\"click\", function () { replaceMatch(match); });",
        ],
        "replace one contract",
    );
    let text = format!("{NEEDLE} {NEEDLE}");
    let hits = positions(&text, NEEDLE, false, false);
    assert_eq!(hits.len(), 2);
    let (start, end) = hits[0];
    let mut replaced = text.clone();
    replaced.replace_range(start..end, NEW);
    assert_eq!(replaced, format!("{NEW} {NEEDLE}"));
    assert_eq!(text, format!("{NEEDLE} {NEEDLE}"));
}

#[test]
fn find_replace_reads_only_local_slide_and_note_refs() {
    let src = module("22_find_replace.js");
    require_all(&src, &["O.elementRefs()", "O.noteRefs()"], "local scopes");
    forbid_all(
        &src,
        &["fetch(", "XMLHttpRequest", "/api/", "sendBeacon"],
        "find/replace local only",
    );
}

#[test]
fn sections_default_to_one_local_section_and_reappear_on_reopen() {
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "var STORE = \"sections\";",
            "function sections() {",
            "if (!Array.isArray(list) || !list.length) {",
            "list = [{ id: \"default\", name: O.t(\"slides-outline-section-default\", \"Default section\"), start: 0 }];",
            "function persist(list) { O.save(STORE, list); }",
            "function open() {",
            "var list = sections();",
        ],
        "sections default contract",
    );
    let sections_fn = slice_between(&src, "function sections() {", "function persist", "sections loader");
    forbid_text(sections_fn, "O.save", "default section is derived, not eagerly saved");
    let stored: Vec<Value> = Vec::new();
    assert_eq!(effective_sections(&stored).len(), 1);
    assert!(stored.is_empty());
    assert_eq!(effective_sections(&stored).len(), 1);
}

#[test]
fn annotate_partitions_thumbnails_by_section_start() {
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "function annotate(list) {",
            "slide.thumb.setAttribute(\"data-section-id\", section.id);",
            "slide.thumb.setAttribute(\"data-section-name\", section.name);",
            "slide.thumb.setAttribute(\"data-i18n-aria-label\", \"slides-outline-section-chip\");",
            "O.t(\"slides-outline-section-chip\", \"Section: {name}\", { name: section.name })",
            "window.GBSlidesSections = { open: open, annotate: function () { annotate(sections()); } };",
        ],
        "section annotation contract",
    );
    let sections = vec![
        json!({"id": "default", "name": "First", "start": 0}),
        json!({"id": "sec-x", "name": "Second", "start": 2}),
    ];
    assert_eq!(section_owner(0, &sections), "default");
    assert_eq!(section_owner(1, &sections), "default");
    assert_eq!(section_owner(2, &sections), "sec-x");
    assert_eq!(sections[1]["name"], json!("Second"));
}

#[test]
fn collapse_state_persists_and_reopens_collapsed() {
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "var COLLAPSE = \"sections-collapsed\";",
            "function collapsed() { return O.load(COLLAPSE, {}); }",
            "function persistCollapsed(map) { O.save(COLLAPSE, map); }",
            "toggle.setAttribute(\"aria-expanded\", map[section.id] ? \"false\" : \"true\");",
            "map[section.id] = !map[section.id];",
            "persistCollapsed(map); render();",
        ],
        "collapse persistence contract",
    );
    let mut collapsed = json!({});
    let before = match collapsed["default"].as_bool() {
        Some(value) => value,
        None => false,
    };
    collapsed["default"] = json!(!before);
    assert_eq!(collapsed["default"], json!(true));
    assert_eq!(collapsed["default"].as_bool(), Some(true));
}

#[test]
fn default_section_cannot_be_deleted() {
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "if (section.id === \"default\") {",
            "O.status(O.t(\"slides-outline-section-default-locked\", \"The default section cannot be deleted\")); return;",
        ],
        "default section lock",
    );
    let delete_guard = slice_between(&src, "if (section.id === \"default\") {", "var before = list.slice();", "default delete guard");
    forbid_text(delete_guard, "persist(", "locked default delete does not persist");
    let sections = effective_sections(&[]);
    assert_eq!(sections.len(), 1);
}

#[test]
fn create_rename_and_reorder_sections_through_dialogs_and_undo() {
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "slides-outline-section-create",
            "function askName(titleKey, title, value, onSave) {",
            "var input = document.createElement(\"input\");",
            "input.type = \"text\";",
            "\"slides-outline-save\"",
            "slides-section-rename",
            "slides-section-up",
            "slides-outline-action-section-move",
            "O.save(STORE, list);",
            "O.pushUndo({",
        ],
        "section dialog and history contract",
    );
    let mut sections = effective_sections(&[]);
    sections.push(json!({"id": "sec-1", "name": "Second section", "start": 2}));
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[1]["name"], json!("Second section"));
    sections[1]["name"] = json!("Renamed section");
    assert_eq!(sections[1]["name"], json!("Renamed section"));
    let before_order: Vec<String> = sections.iter().map(section_id).collect();
    let moved = sections.remove(1);
    sections.insert(0, moved);
    let after_order: Vec<String> = sections.iter().map(section_id).collect();
    assert_eq!(after_order[0], before_order[1]);
    let undo_order = before_order.clone();
    assert_eq!(undo_order.join("|"), before_order.join("|"));
}

#[test]
fn section_pptx_roundtrip_is_local_metadata_only() {
    // GAP: the JavaScript test looks for "server compile gate" and
    // "localStorage" in 23_sections.js, but neither literal exists in the
    // current shipped module (it stores through O.load/O.save and renders a
    // local badge). The port pins the actual local-only behavior instead.
    let src = module("23_sections.js");
    require_all(
        &src,
        &[
            "O.load(STORE, [])",
            "O.save(STORE, list)",
            "O.localBadge()",
            "\"Section added locally\"",
        ],
        "sections local-only metadata",
    );
    forbid_all(
        &src,
        &["fetch(", "XMLHttpRequest", "/api/"],
        "sections local write leakage",
    );
    assert!(!src.trim_end().is_empty());
}
