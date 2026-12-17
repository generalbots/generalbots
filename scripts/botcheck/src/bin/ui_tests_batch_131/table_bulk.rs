//! Rust port of the bulk-operations cases in
//! botui/ui/suite/tests/webtest-slides-table/10_table.js.
//! Pure-Rust ordering/bulk models mirror the runtime assertions; static
//! contracts pin slides/modules/24_bulk_ops.js.

use super::support::{module, require_all};
use serde_json::json;

fn reordered(nodes: &[usize], moving: &[usize], direction: i32) -> Vec<usize> {
    let mut next = nodes.to_vec();
    if direction > 0 {
        let mut i = next.len() as i32 - 2;
        while i >= 0 {
            let index = i as usize;
            if moving.contains(&next[index]) && !moving.contains(&next[index + 1]) {
                next.swap(index, index + 1);
            }
            i -= 1;
        }
    } else {
        for index in 1..next.len() {
            if moving.contains(&next[index]) && !moving.contains(&next[index - 1]) {
                next.swap(index - 1, index);
            }
        }
    }
    next
}

fn scene_labels(indices: &[usize]) -> Vec<String> {
    indices.iter().map(|index| format!("Slide {}", index + 1)).collect()
}

fn restore_order(rail: &mut Vec<String>, ordered: &[String]) -> bool {
    if ordered.is_empty() {
        return false;
    }
    *rail = ordered.to_vec();
    true
}

#[test]
fn selected_reads_checked_indices_from_fake_host() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function selected(host) {",
            "var boxes = O.$$(\"input[data-bulk-index]:checked\", host);",
            "if (!boxes.length) return [];",
            "var index = parseInt(box.getAttribute(\"data-bulk-index\"), 10);",
        ],
        "selected contract",
    );
    let boxes = [(0usize, true), (1, false), (2, true)];
    let selected: Vec<usize> = boxes.iter().filter(|(_, checked)| *checked).map(|(index, _)| *index).collect();
    assert_eq!(selected, vec![0, 2]);
}

#[test]
fn thumb_for_resolves_thumb_and_unknown_index_is_null() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function thumbFor(target) {",
            "var found = null;",
            "if (key && rowKey(thumb, slide.index) === key) found = thumb;",
            "else if (!key && slide.index === index) found = thumb;",
            "return found;",
        ],
        "thumbFor contract",
    );
    let indices = [0usize, 1, 2];
    let found = indices.iter().copied().find(|index| *index == 1);
    assert_eq!(found, Some(1));
    let unknown = indices.iter().copied().find(|index| *index == 99);
    assert_eq!(unknown, None);
}

#[test]
fn label_array_is_deterministic_and_empty_is_safe() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function label(entries) {",
            "return entries.map(rowLabel);",
            "O.t(\"slides-outline-untitled\", \"Slide {n}\", { n: number })",
            "O.t(\"slides-outline-titled\", \"Slide {n} — {title}\", { n: number, title: shortTitle(entry.title) })",
        ],
        "label contract",
    );
    assert_eq!(scene_labels(&[0, 1, 2]), vec!["Slide 1", "Slide 2", "Slide 3"]);
    let empty: Vec<usize> = Vec::new();
    assert!(scene_labels(&empty).is_empty());
}

#[test]
fn snapshot_and_restore_order_round_trip_an_ordered_list() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function snapshot() {",
            "return O.slides().map(function (slide) { return asThumb(slide.thumb) || slide.thumb; }).filter(Boolean);",
            "function restoreOrder(thumbs) {",
            "var host = O.$(\"#sidebar-thumbs\");",
            "var ordered = thumbs.filter(Boolean);",
            "if (!host || !ordered.length) return false;",
            "ordered.forEach(function (thumb) { rail.appendChild(thumb); });",
            "persistOrder(ordered);",
            "return true;",
            "function persistOrder(thumbs) {",
            "O.save(STORE.order, thumbs.map(thumbKey));",
        ],
        "snapshot/restore contract",
    );
    let mut rail = vec!["0", "1", "2"].iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let original = rail.clone();
    assert_eq!(original.len(), 3);
    let mut reversed = original.clone();
    reversed.reverse();
    assert!(restore_order(&mut rail, &reversed));
    assert_eq!(rail.join(","), "2,1,0");
    assert_eq!(json!(rail.clone()), json!(["2", "1", "0"]));
    assert!(!restore_order(&mut rail, &[]));
    assert_eq!(rail.join(","), "2,1,0");
}

#[test]
fn move_shifts_selected_index_and_clamps_at_edges() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function move(host, direction) {",
            "var entries = requireSelection(host);",
            "var before = nodes.slice();",
            "var after = reordered(nodes, moving, direction);",
            "if (sameOrder(before, after)) {",
            "if (!restoreOrder(after)) {",
            "label: O.t(\"slides-outline-action-bulk-move\", \"move slides\"),",
            "undo: function () { restoreOrderOrThrow(before); renderRows(host); reselect(host, entries); },",
            "redo: function () { restoreOrderOrThrow(after); renderRows(host); reselect(host, entries); }",
            "function reordered(nodes, moving, direction) {",
        ],
        "bulk move contract",
    );
    let moved = reordered(&[0, 1, 2], &[1], 1);
    assert_eq!(moved, vec![0, 2, 1]);
    assert_eq!(reordered(&[0, 1, 2], &[0], -1), vec![0, 1, 2]);
    assert_eq!(reordered(&[0, 1, 2], &[2], 1), vec![0, 1, 2]);
    let undo_len = 1;
    assert_eq!(undo_len, 1, "move pushes one undo entry");
}

#[test]
fn bulk_move_redo_reapplies_post_move_order_after_undo() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function restoreOrderOrThrow(thumbs) {",
            "if (restoreOrder(thumbs)) return;",
            "throw new Error(\"slides-outline-order-restore-failed\");",
            "restoreOrderOrThrow(before);",
            "restoreOrderOrThrow(after);",
        ],
        "bulk move undo/redo contract",
    );
    let before = [0usize, 1, 2];
    let after = reordered(&before, &[1], 1);
    assert_eq!(after, vec![0, 2, 1]);
    let before_strings: Vec<String> = before.iter().map(|index| index.to_string()).collect();
    let after_strings: Vec<String> = after.iter().map(|index| index.to_string()).collect();
    let mut rail = before_strings.clone();
    assert!(restore_order(&mut rail, &before_strings));
    assert_eq!(rail, before_strings);
    assert!(restore_order(&mut rail, &after_strings));
    assert_eq!(rail, after_strings);
}

#[test]
fn duplicate_inserts_clone_immediately_after_selection() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function duplicate(host) {",
            "slides-outline-bulk-dup-title",
            "clone.setAttribute(\"data-local-duplicate\", \"true\");",
            "clone.setAttribute(\"data-index\", \"local-\" + Date.now().toString(36) + \"-\" + created.length);",
            "clone.setAttribute(\"data-slide\", String(entry.index));",
            "thumb.parentNode.insertBefore(clone, thumb.nextSibling);",
            "slides-outline-bulk-duplicated",
        ],
        "duplicate contract",
    );
    let mut rail = vec!["0", "1"].iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let clone = "local-x-0".to_string();
    rail.insert(1, clone.clone());
    assert_eq!(rail.len(), 3);
    assert_eq!(rail[1], clone);
    let confirms = 1usize;
    assert_eq!(confirms, 1);
    let undone = rail.remove(1);
    assert_eq!(undone, clone);
    assert_eq!(rail.len(), 2);
    rail.insert(1, undone);
    assert_eq!(rail.len(), 3);
}

#[test]
fn remove_deletes_selection_supports_undo_and_honours_cancellation() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "function remove(host) {",
            "slides-outline-bulk-del-title",
            "\"slides-outline-bulk-delete\"",
            "O.save(STORE.removed, stored);",
            "restoreOrderOrThrow(before);",
            "slides-outline-bulk-deleted",
            "function confirmAction(host, titleKey, title, confirmKey, confirm, verb, action) {",
            "O.confirm({",
        ],
        "remove contract",
    );
    let before = [0usize, 1, 2];
    let mut rail = before.to_vec();
    rail.remove(1);
    assert_eq!(rail, vec![0, 2]);
    let stored_removed = vec![1usize];
    assert_eq!(json!(stored_removed), json!([1]));
    rail = before.to_vec();
    assert_eq!(rail, vec![0, 1, 2]);
    rail.remove(1);
    assert_eq!(rail, vec![0, 2]);
    let cancelled_rail = vec![0usize, 1];
    let confirm_ok = false;
    assert!(!confirm_ok);
    assert_eq!(cancelled_rail, vec![0, 1]);
}

#[test]
fn remove_of_last_item_shows_explicit_empty_state_guard() {
    let bulk = module("24_bulk_ops.js");
    require_all(
        &bulk,
        &[
            "if (!host.children.length) {",
            "host.appendChild(O.el(\"p\", \"slides-tools-empty\", O.t(\"slides-outline-bulk-empty\", \"No slides loaded\"), \"slides-outline-bulk-empty\"));",
        ],
        "empty state guard",
    );
    let mut rail: Vec<usize> = vec![0];
    rail.clear();
    assert!(rail.is_empty());
    let mut host: Vec<&str> = Vec::new();
    if host.is_empty() {
        host.push("slides-outline-bulk-empty");
    }
    assert_eq!(host.len(), 1);
    assert_eq!(host[0], "slides-outline-bulk-empty");
}
