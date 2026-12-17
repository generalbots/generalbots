use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use super::cell_cache::{
    CellCache, CELL_CACHE_MAX_BYTES, CELL_CACHE_MAX_ENTRIES,
};
use super::sheet_virtual_grid::{
    large_workbook, DeferredOutcome, Fixture, VirtualGrid,
};
use super::sheet_window_cache::{WindowCache, WindowResponse};

fn value_str<'a>(value: Option<&'a Value>) -> Option<&'a str> {
    value.and_then(|cell| cell.get("value")).and_then(Value::as_str)
}

#[test]
fn grid_cache_budget_and_lru_dirty_pin() {
    assert_eq!(CELL_CACHE_MAX_ENTRIES, 2048, "explicit count budget is 2,048 cells");
    assert_eq!(CELL_CACHE_MAX_BYTES, 1048576, "explicit byte budget is 1 MiB");
    let mut lru = CellCache::new(3, 1024 * 1024);
    lru.apply_server("a", json!({ "value": "a" }));
    lru.apply_server("b", json!({ "value": "b" }));
    lru.apply_server("c", json!({ "value": "c" }));
    lru.get("a");
    lru.apply_server("d", json!({ "value": "d" }));
    assert!(
        lru.has("a") && lru.has("c") && lru.has("d"),
        "least-recently-used clean cell is evicted"
    );
    assert!(!lru.has("b"), "the untouched oldest cell was the victim");
    lru.set("dirty", json!({ "value": "keep" }));
    for index in 0..10 {
        lru.apply_server(&format!("clean{index}"), json!({ "value": index }));
    }
    assert_eq!(
        value_str(lru.get("dirty")),
        Some("keep"),
        "a dirty cell is never evicted"
    );
}

#[test]
fn grid_plateau_over_1000_disjoint_jumps_and_second_pass() {
    let mut fixture = Fixture::new();
    let mut grid = VirtualGrid::new("s-plateau", 0);
    grid.request_range(&mut fixture);
    assert_eq!(fixture.calls, 1, "first viewport issues one range request");
    let Some(first_key) = grid.last_success_range.clone() else {
        assert!(false, "first success");
        return;
    };
    assert!(grid.cells.size() > 0, "first viewport populated the cell cache");
    let first_viewport_cells = grid.cells.size();
    assert_eq!(
        first_viewport_cells, 468,
        "the default 720x1152 viewport populates 468 cells"
    );

    grid.viewport_height = 240;
    grid.viewport_width = 528;
    let jump_rows = grid.visible_rows();
    let jump_cols = grid.visible_cols();
    let jump_viewport_cells = (jump_rows.1 - jump_rows.0) * (jump_cols.1 - jump_cols.0);
    assert!(jump_viewport_cells > 0);

    grid.cells.set("999999,7", json!({ "value": "local draft" }));
    assert!(grid.cells.is_pinned("999999,7"), "an off-screen local edit is pinned");

    let jumps = 1000;
    for index in 0..jumps {
        grid.scroll_top = 24 * 50 * index;
        grid.request_range(&mut fixture);
    }
    let plateau = grid.cells.size();
    assert_eq!(grid.cells.dirty_size(), 1, "only the local edit remains dirty");
    assert!(
        plateau - grid.cells.dirty_size() <= CELL_CACHE_MAX_ENTRIES,
        "clean cells plateau at the count budget"
    );
    assert!(
        grid.cells.bytes <= CELL_CACHE_MAX_BYTES,
        "cache stays inside the measured byte budget"
    );
    assert!(grid.cells.evictions > 0, "jumps actually evicted clean tiles");

    for index in 0..jumps {
        grid.scroll_top = 24 * 50 * index;
        grid.request_range(&mut fixture);
    }
    assert_eq!(grid.cells.size(), plateau, "second pass keeps the same plateau");
    assert_eq!(
        value_str(grid.cells.get("999999,7")),
        Some("local draft"),
        "the dirty off-screen edit survives the second pass"
    );
    assert_ne!(
        grid.last_success_range.as_deref(),
        Some(first_key.as_str()),
        "a later viewport owns last success"
    );
    assert_eq!(
        grid.last_rendered_range, grid.last_success_range,
        "last success and rendered keys agree"
    );
}

#[test]
fn grid_failed_viewport_records_failure_and_retries_same_window() {
    let mut fixture = Fixture::new();
    let mut fail_grid = VirtualGrid::new("s-retry", 0);
    fail_grid.request_range(&mut fixture);
    let Some(good_key) = fail_grid.last_success_range.clone() else {
        assert!(false, "good key");
        return;
    };
    fail_grid.scroll_top = 24 * 50 * 40;
    let failed_key = fail_grid.range_key_of();
    fixture.fail_next = true;
    fail_grid.request_range(&mut fixture);
    assert_eq!(
        fail_grid.failed_range.as_ref().map(|range| range.key.as_str()),
        Some(failed_key.as_str()),
        "failed request records its own range key"
    );
    assert_eq!(
        fail_grid.last_success_range.as_deref(),
        Some(good_key.as_str()),
        "an older successful window stays valid"
    );
    assert!(
        fail_grid.last_rendered_range.is_none() && fail_grid.range_in_flight.is_none(),
        "only the failed reservation is cleared"
    );
    let after_fail = fixture.calls;
    fail_grid.request_range(&mut fixture);
    assert_eq!(fixture.calls, after_fail, "a failed viewport is not re-requested by itself");
    let Some(retry_node) = fail_grid.failure_view.as_ref() else {
        assert!(false, "failure node");
        return;
    };
    assert_eq!(retry_node.display, "flex", "an in-grid failure is visible");
    assert_eq!(retry_node.button_text, "Retry", "the failure offers Retry");

    fail_grid.retry_failed_range(&mut fixture);
    assert_eq!(fixture.calls, after_fail + 1, "Retry issues exactly one request");
    assert!(fail_grid.failed_range.is_none(), "Retry clears the failure");
    assert_eq!(
        fail_grid.last_success_range.as_deref(),
        Some(failed_key.as_str()),
        "Retry succeeds at the same viewport"
    );
    assert_eq!(fail_grid.scroll_top, 24 * 50 * 40, "Retry did not require scrolling away");
    assert_eq!(
        fail_grid.failure_view.as_ref().map(|view| view.display.as_str()),
        Some("none"),
        "the failure hides after success"
    );
    let parts: Vec<&str> = failed_key.split('|').collect();
    let rows: Vec<&str> = parts[0].split(':').collect();
    let cols: Vec<&str> = parts[1].split(':').collect();
    let first_cell = format!("{},{}", rows[0], cols[0]);
    assert!(fail_grid.cells.peek(&first_cell).is_some(), "retried viewport applied to cache");
    assert_eq!(
        value_str(fail_grid.cells.get("0,0")),
        Some("r0c0"),
        "cells from the previously rendered viewport stay correct"
    );
}

#[test]
fn grid_empty_tile_is_success_and_http_error_is_failure() {
    let mut fixture = Fixture::new();
    let mut empty_grid = VirtualGrid::new("s-empty", 0);
    fixture.empty_next = true;
    empty_grid.request_range(&mut fixture);
    assert!(empty_grid.failed_range.is_none(), "an empty successful tile is not shown as failed");
    let key = empty_grid.range_key_of();
    assert_eq!(
        empty_grid.last_success_range.as_deref(),
        Some(key.as_str()),
        "an empty successful tile counts as applied"
    );

    let mut http_grid = VirtualGrid::new("s-http", 0);
    fixture.status_next = true;
    http_grid.request_range(&mut fixture);
    assert_eq!(
        http_grid.failed_range.as_ref().map(|range| range.status),
        Some(503),
        "a non-2xx range response is a failure, not a blank viewport"
    );
}

#[test]
fn grid_scope_invalidation_pending_writes_and_network_cache() {
    let mut fixture = Fixture::new();
    let mut scope_grid = VirtualGrid::new("s-scope", 0);
    scope_grid.request_range(&mut fixture);
    scope_grid.cells.set("999999,7", json!({ "value": "old scope" }));
    scope_grid.instance.worksheet_index = 1;
    scope_grid.request_range(&mut fixture);
    assert!(
        scope_grid.cells.peek("999999,7").is_none(),
        "switching worksheet drops the previous scope cache"
    );
    assert!(scope_grid.cells.size() <= 468, "the new scope starts from one viewport");

    let mut invalid_grid = VirtualGrid::new("s-invalid", 0);
    invalid_grid.request_range(&mut fixture);
    let before_invalidate = fixture.calls;
    invalid_grid.invalidate_cell(0, 0);
    invalid_grid.request_range(&mut fixture);
    assert_eq!(fixture.calls, before_invalidate + 1, "invalidating a cell forces a refetch");
    let invalid_key = invalid_grid.range_key_of();
    assert_eq!(
        invalid_grid.last_success_range.as_deref(),
        Some(invalid_key.as_str()),
        "the refetched viewport repopulates"
    );

    let mut invalid_pending = VirtualGrid::new("pending-invalidate", 0);
    fixture.defer_next = true;
    invalid_pending.request_range(&mut fixture);
    let invalidated_reply = fixture.last_deferred();
    let calls_at_invalidation = fixture.calls;
    invalid_pending.invalidate_cell(0, 0);
    invalid_pending.request_range(&mut fixture);
    assert_eq!(
        fixture.calls,
        calls_at_invalidation + 1,
        "invalidating an in-flight viewport releases its reservation"
    );
    let mut stale = BTreeMap::new();
    stale.insert("0,0".to_string(), json!({ "value": "stale" }));
    invalid_pending.resolve_deferred(&fixture, &invalidated_reply, DeferredOutcome::Ok(stale));
    assert_ne!(
        value_str(invalid_pending.cells.get("0,0")),
        Some("stale"),
        "the invalidated response cannot replace the refetched cell"
    );

    let mut editing = VirtualGrid::new("pending-write", 0);
    editing.cells.set("0,0", json!({ "value": "local edit" }));
    fixture
        .pending_writes
        .insert("pending-write".to_string(), BTreeSet::new());
    editing.request_range(&mut fixture);
    assert_eq!(
        value_str(editing.cells.get("0,0")),
        Some("local edit"),
        "viewport replies preserve a pending edit inside the window"
    );
    fixture.pending_writes.remove("pending-write");
    fixture.dirty_revisions.insert("pending-write".to_string(), 1);
    let calls_at_write_ack = fixture.calls;
    editing.request_range(&mut fixture);
    assert_eq!(
        fixture.calls,
        calls_at_write_ack + 1,
        "acknowledged edits refresh the same window without scrolling"
    );
    assert!(
        !editing.cells.is_pinned("0,0"),
        "a fresh server window clears the acknowledged overlay"
    );

    let mut cache = WindowCache::new("session-none");
    let padded = "x".repeat(150000);
    for row in 1..=12 {
        let range = format!("A{row}:A{row}");
        let body = json!({
            "id": "network-cache",
            "cells": { "0,0": { "value": padded.clone() } }
        });
        cache.get_window(
            &range,
            "network-cache",
            0,
            "session-none",
            WindowResponse::Ok {
                etag: Some("fixture-etag".to_string()),
                body,
            },
        );
    }
    assert_eq!(cache.cache_size(), 3, "HTTP window bodies plateau under the shared byte budget");
    assert!(cache.cache_bytes() <= CELL_CACHE_MAX_BYTES);
    cache.sync_scope("another-user:new-session");
    assert_eq!(cache.cache_size(), 0, "changing session invalidates HTTP bodies and ETags");
    assert_eq!(cache.cache_bytes(), 0);
}

#[test]
fn grid_overlapping_responses_cannot_restore_stale_values() {
    let mut fixture = Fixture::new();
    let mut overlap = VirtualGrid::new("s-overlap", 0);
    fixture.defer_next = true;
    overlap.scroll_top = 0;
    overlap.request_range(&mut fixture);
    let older = fixture.last_deferred();
    fixture.defer_next = true;
    overlap.scroll_top = 24 * 50 * 40;
    overlap.request_range(&mut fixture);
    let newer = fixture.last_deferred();

    let mut new_cells = BTreeMap::new();
    new_cells.insert("1,1".to_string(), json!({ "value": "new" }));
    overlap.resolve_deferred(&fixture, &newer, DeferredOutcome::Ok(new_cells));
    let mut stale = BTreeMap::new();
    stale.insert("0,0".to_string(), json!({ "value": "stale" }));
    overlap.resolve_deferred(&fixture, &older, DeferredOutcome::Ok(stale));

    assert!(!overlap.cells.has("0,0"), "an older overlapping response is discarded");
    assert_eq!(
        value_str(overlap.cells.get("1,1")),
        Some("new"),
        "the newest response is kept"
    );
}

#[test]
fn grid_wide_tile_larger_than_budgets_is_kept_whole_until_next_tile() {
    let mut fixture = Fixture::new();
    let (book, text_bytes) = large_workbook(2000, 100);
    assert!(text_bytes > 0);
    let workbook_cells = book.len();
    assert_eq!(workbook_cells, 200000, "the synthetic workbook has 200,000 cells");
    fixture.book = Some(book);
    fixture.value_pad = 160;
    let mut wide = VirtualGrid::new("s-wide", 0);
    wide.request_range(&mut fixture);
    let warm_cells = wide.cells.size();
    assert!(
        warm_cells > 0 && warm_cells <= CELL_CACHE_MAX_ENTRIES,
        "the wide grid starts from one bounded viewport"
    );
    wide.viewport_height = 2160;
    wide.viewport_width = 3840;
    let wide_rows = wide.visible_rows();
    let wide_cols = wide.visible_cols();
    let wide_tile = (wide_rows.1 - wide_rows.0) * (wide_cols.1 - wide_cols.0);
    assert!(
        wide_tile as usize > CELL_CACHE_MAX_ENTRIES,
        "the wide viewport tile exceeds the count budget"
    );
    wide.request_range(&mut fixture);
    assert_eq!(
        wide.cells.size(),
        wide_tile as usize,
        "the live tile replaces the older viewport and is kept whole"
    );
    assert!(
        wide.cells.bytes > CELL_CACHE_MAX_BYTES,
        "the wide tile also exceeds the byte budget"
    );
    let wide_first = format!("{},{}", wide_rows.0, wide_cols.0);
    let wide_last = format!("{},{}", wide_rows.1 - 1, wide_cols.1 - 1);
    assert!(
        wide.cells.has(&wide_first) && wide.cells.has(&wide_last),
        "first and last visible cells of the wide tile are readable by render"
    );
    let base = fixture
        .book
        .as_ref()
        .and_then(|book| book.get(&wide_first))
        .and_then(|cell| cell.get("value"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let expected = format!("{base}{}", "x".repeat(160));
    assert_eq!(
        value_str(wide.cells.get(&wide_first)),
        Some(expected.as_str()),
        "the wide tile carries the synthetic workbook value"
    );

    fixture.value_pad = 0;
    fixture.book = None;
    wide.viewport_height = 240;
    wide.viewport_width = 528;
    wide.scroll_top = 24 * 50 * 100;
    wide.request_range(&mut fixture);
    assert!(
        wide.cells.size() <= CELL_CACHE_MAX_ENTRIES,
        "the next normal tile evicts the oversized one back to the budget"
    );
}
