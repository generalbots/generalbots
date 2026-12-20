//! Rust port of botui/ui/suite/tests/webtest-slides-delivery/10_delivery.js
//! (custom shows and sections assertions), mirrored as a pure Rust model and
//! pinned to the shipped modules.

use super::delivery_core_model::{js_string, module};
use super::delivery_shows_model::{
    active_show, parse_order, section_deck, Model,
};
use super::support::{require_all, require_text};
use serde_json::{json, Value};

#[test]
fn parse_order_preserves_explicit_slide_subset_order() {
    let (order, invalid) = parse_order("3, 1; 5", 6);
    assert!(!invalid, "valid order rejected");
    let joined: Vec<String> = order.iter().map(|n| n.to_string()).collect();
    assert_eq!(joined.join(","), "2,0,4", "order not preserved");
    let (newline, _) = parse_order("2\n4", 6);
    let joined: Vec<String> = newline.iter().map(|n| n.to_string()).collect();
    assert_eq!(joined.join(","), "1,3", "newline separator");
    require_all(
        &module("53_delivery_shows.js"),
        &[
            ".split(/[\\s,;]+/).filter(function (part) { return part.length > 0; });",
            "if (!/^\\d+$/.test(parts[i])) return { order: [], invalid: true };",
            "var index = number - 1;",
        ],
        "parseOrder source contract",
    );
}

#[test]
fn parse_order_rejects_out_of_range_duplicate_and_non_numeric_entries() {
    for text in ["7", "2, 2", "abc", "", "0"] {
        let (order, invalid) = parse_order(text, 6);
        assert!(invalid && order.is_empty(), "accepted {text:?}");
    }
}

#[test]
fn create_find_remove_keep_ordered_subset_with_defensive_copy() {
    let mut model = Model::new();
    let mut input = vec![2usize, 0, 4];
    let show = model.create_show("Demo", &input);
    input.push(9);
    assert_eq!(show["order"].as_array().map(|a| a.len()), Some(3), "input array was aliased");
    assert_eq!(show["order"][2], json!(4), "order tail wrong");
    assert_eq!(model.list_shows().len(), 1, "show not stored");
    let id = js_string(show.get("id"));
    assert_eq!(model.find_show(&id).and_then(|s| s.get("id").cloned()), Some(json!(id)), "find failed");
    model.remove_show(&id);
    assert!(model.list_shows().is_empty(), "remove failed list");
    assert!(model.find_show(&id).is_none(), "remove failed find");
}

#[test]
fn start_plays_subset_first_slide_and_records_return_slide() {
    let mut model = Model::new();
    let show = active_show(&mut model, &[2, 0, 4], 1);
    assert!(model.is_active(), "show not active");
    assert_eq!(model.jumps.first(), Some(&2), "first show slide not played");
    assert_eq!(model.current, 2, "current slide not moved");
    let active = model.active().cloned().unwrap_or(Value::Null);
    assert_eq!(active["returnTo"], json!(1), "return slide not recorded");
    assert_eq!(active["order"], show["order"], "active order mismatch");
    assert!(model.render_calls > 0, "console was not asked to re-render");
    assert_eq!(model.last_key(), Some("slides-delivery-shows-started"), "start status missing");
    require_text(&module("53_delivery_shows.js"), "D.jump(active.order[0]);", "start jumps to first show slide");
}

#[test]
fn next_prev_indices_walk_show_order_then_return_to_deck() {
    let mut model = Model::new();
    active_show(&mut model, &[2, 0, 4], 1);
    assert_eq!(model.next_index(2), 0, "second show slide");
    assert_eq!(model.next_index(0), 4, "third show slide");
    assert_eq!(model.next_index(4), 1, "returnTo after last show slide");
    assert_eq!(model.prev_index(2), 2, "previous at first show slide clamps");
    assert_eq!(model.prev_index(0), 2, "previous from second show slide");
    assert_eq!(model.prev_index(4), 0, "previous from last show slide");
}

#[test]
fn advance_on_last_show_slide_finishes_and_returns_to_original_slide() {
    let mut model = Model::new();
    active_show(&mut model, &[2, 0, 4], 1);
    model.advance();
    assert_eq!(model.current, 0, "first advance current");
    assert!(model.is_active(), "first advance ended show");
    model.advance();
    assert_eq!(model.current, 4, "second advance current");
    assert!(model.is_active(), "second advance ended show");
    model.advance();
    assert!(!model.is_active(), "show did not finish");
    assert_eq!(model.current, 1, "deck not restored");
    assert_eq!(model.jumps.last(), Some(&1), "return jump missing");
    assert_eq!(model.last_key(), Some("slides-delivery-shows-finished"), "finish status missing");
}

#[test]
fn ordered_sorts_sections_deterministically_by_start() {
    let model = section_deck();
    let all = model.ordered_sections();
    let starts: Vec<String> = all
        .iter()
        .map(|s| s.get("start").and_then(|v| v.as_u64()).unwrap_or(0).to_string())
        .collect();
    assert_eq!(starts.join(","), "0,3,7", "start order");
    let ids1: Vec<String> = all.iter().map(|s| js_string(s.get("id"))).collect();
    let ids2: Vec<String> = model.ordered_sections().iter().map(|s| js_string(s.get("id"))).collect();
    assert_eq!(ids1, ids2, "ordering is not deterministic");
}

#[test]
fn owner_maps_every_slide_to_exactly_one_section() {
    let model = section_deck();
    let start = |index: usize| model.section_owner(index).and_then(|s| s.get("start").cloned());
    assert_eq!(start(0), Some(json!(0)), "first section start 0");
    assert_eq!(start(2), Some(json!(0)), "first section slide 2");
    assert_eq!(start(3), Some(json!(3)), "second section start");
    assert_eq!(start(6), Some(json!(3)), "second section slide 6");
    assert_eq!(start(7), Some(json!(7)), "last section start");
    assert_eq!(start(9), Some(json!(7)), "last section slide 9");
}

#[test]
fn bounds_partitions_deck_with_no_gaps_or_overlaps() {
    let model = section_deck();
    let all = model.ordered_sections();
    let ranges: Vec<(usize, usize)> = all.iter().map(|s| model.section_bounds(s)).collect();
    assert_eq!(ranges[0], (0, 2), "first range");
    assert_eq!(ranges[1], (3, 6), "second range");
    assert_eq!(ranges[2], (7, 9), "last range extends to deck end");
    for index in 1..ranges.len() {
        assert_eq!(ranges[index].0, ranges[index - 1].1 + 1, "partition gap/overlap");
    }
}

#[test]
fn section_neighbours_drive_navigation_and_default_section_is_protected() {
    let mut model = section_deck();
    model.current = 4;
    let neighbours = model.neighbours(4);
    let previous = neighbours.0;
    let next = neighbours.1;
    assert_eq!(previous.and_then(|s| s.get("start").cloned()), Some(json!(0)), "previous neighbour");
    assert_eq!(next.and_then(|s| s.get("start").cloned()), Some(json!(7)), "next neighbour");
    assert!(model.jump_next(), "jumpNext failed");
    assert_eq!(model.current, 7, "jumpNext destination");
    model.current = 4;
    assert!(model.jump_prev(), "jumpPrev failed");
    assert_eq!(model.current, 0, "jumpPrev destination");
    model.current = 0;
    assert!(!model.jump_prev(), "jumpPrev at first section");
    model.current = 9;
    assert!(!model.jump_next(), "jumpNext at last section");
    assert!(!model.remove_section("default"), "default section was removable");
}

#[test]
fn custom_show_and_section_entries_remember_slide_identities() {
    let mut model = Model::new();
    let show = model.create_show("Ordered", &[2, 0, 4]);
    let keys: Vec<String> = show["orderKeys"]
        .as_array()
        .map(|items| items.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    assert_eq!(keys.join(","), "s:2,s:0,s:4", "custom show lost slide keys");
    let section = model.create_section("Start", 3);
    assert_eq!(section["startKey"], json!("s:3"), "section lost its start slide key");
    let owner = model.section_owner(4).unwrap_or(Value::Null);
    assert_eq!(owner["id"], section["id"], "section owner lookup changed");
    require_all(
        &module("53_delivery_shows.js"),
        &[
            "var orderKeys = order.map(function (index) {",
            "return typeof D.slideKey === \"function\" ? D.slideKey(index) : \"\";",
        ],
        "show orderKeys source",
    );
    require_all(
        &module("54_delivery_sections.js"),
        &[
            "startKey: typeof D.slideKey === \"function\" ? D.slideKey(start) : \"\"",
            "if (section.startKey && typeof D.slideIndex === \"function\") {",
        ],
        "section startKey source",
    );
}
