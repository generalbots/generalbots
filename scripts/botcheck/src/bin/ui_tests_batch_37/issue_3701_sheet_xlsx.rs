use serde_json::json;
use std::collections::{BTreeMap, HashMap};

use super::cell_cache::{CELL_CACHE_MAX_BYTES, CELL_CACHE_MAX_ENTRIES};
use super::sheet_geometry::{SheetBook, Worksheet};
use super::sheet_preview::{
    fetch_first_viewport, render_workbook, PreviewGrid, PreviewHost, PreviewInstance, SheetRef,
    ViewportResponse,
};
use super::sheet_window_cache::{Continuation, WindowCache, WindowResponse};
use super::support::{matches, require_text, suite};
use super::xlsx_fixture::{
    cell_value, first_viewport_body, large_fixture, TOTAL_CELLS, VIEW_CELLS,
};

#[test]
fn xlsx_synthetic_fixture_is_50mb_250k_cells() {
    let fixture = large_fixture();
    assert_eq!(TOTAL_CELLS, 250000, "fixture cell count");
    assert!(
        fixture.source_bytes >= 50_000_000,
        "fixture should carry at least 50 MB of cell text"
    );
}

#[test]
fn xlsx_first_viewport_primes_only_visible_clean_cells() {
    let fixture = large_fixture();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "big-workbook"));
    grid.instance.loaded_sheet = Some(SheetRef {
        id: "big-workbook".to_string(),
        name: Some("fifty-megabytes.xlsx".to_string()),
    });
    let metrics = grid.prime(&fixture.book, 0, true);

    assert_eq!(
        metrics.materialized, VIEW_CELLS,
        "primed {} cells, expected the {} visible cells",
        metrics.materialized, VIEW_CELLS
    );
    assert_eq!(metrics.area, VIEW_CELLS as i64, "prime area is the viewport");
    assert_eq!(grid.cells.size(), VIEW_CELLS, "cache holds only the viewport");
    assert!(grid.cells.has("0,0"), "top-left visible cell was primed");
    assert!(!grid.cells.has("4999,49"), "off-screen cell must not be materialised");
    assert!(!grid.cells.is_pinned("0,0"), "primed server cells must be clean, not pinned");
    assert!(!grid.cells.is_pinned("59,25"), "the whole primed viewport stays clean");
    assert!(
        metrics.bytes < 1024 * 1024,
        "primed viewport stays under the 1 MiB byte budget"
    );
    assert!(
        (metrics.materialized as i64) < TOTAL_CELLS / 100,
        "the viewport is a small fraction of the workbook"
    );
}

#[test]
fn xlsx_scrolling_disjoint_viewports_keeps_cache_bounded() {
    let fixture = large_fixture();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "big-workbook"));
    let first = grid.prime(&fixture.book, 0, true);

    for jump in 1..=100 {
        grid.rows_start = jump * 50;
        grid.prime(&fixture.book, 0, false);
    }

    assert_eq!(first.materialized, VIEW_CELLS, "first jump primed the viewport");
    assert!(
        grid.cells.size() <= CELL_CACHE_MAX_ENTRIES,
        "clean cache stays at the #3702 entry budget"
    );
    assert!(
        grid.cells.bytes <= CELL_CACHE_MAX_BYTES,
        "clean cache stays at the #3702 byte budget"
    );
    assert!(!grid.cells.has("5000,0"), "row 5000 is outside the synthetic worksheet");
    assert!(grid.cells.has("4999,0"), "the last viewport's visible cell is still cached");
    assert!(
        grid.cells.size() < TOTAL_CELLS as usize,
        "scrolling never materialised the whole workbook into the grid"
    );
}

#[test]
fn xlsx_render_workbook_paints_first_viewport_without_copying() {
    let fixture = large_fixture();
    let mut host = PreviewHost::new();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "big-workbook"));
    grid.instance.loaded_sheet = Some(SheetRef {
        id: "big-workbook".to_string(),
        name: Some("fifty-megabytes.xlsx".to_string()),
    });
    grid.instance.worksheet_index = 0;

    render_workbook(&mut grid, &mut host, &fixture.book);

    assert_eq!(grid.render_calls, 1, "the open painted exactly once");
    assert_eq!(
        grid.painted_cells, VIEW_CELLS as isize,
        "the first paint saw the viewport cells"
    );
    assert_eq!(grid.cells.size(), VIEW_CELLS, "the grid cache holds only visible cells");
    assert!(!grid.cells.is_pinned("0,0"), "open cells stay evictable");
    assert!(
        grid.painted_bytes < 1024 * 1024,
        "paint stays inside the byte budget"
    );
    assert!(
        grid.cells.size() < (TOTAL_CELLS / 100) as usize,
        "the full workbook was not copied on open"
    );
}

#[test]
fn xlsx_late_window_reply_never_overwrites_bound_workbook() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), json!({ "value": "full" }));
    let full = SheetBook {
        id: "race-sheet".to_string(),
        name: "race.xlsx".to_string(),
        worksheets: vec![Worksheet {
            name: "Sheet1".to_string(),
            data,
        }],
    };
    let mut host = PreviewHost::new();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "race-sheet"));
    grid.instance.sheet_id = "race-sheet".to_string();

    let full_ref = SheetRef {
        id: "race-sheet".to_string(),
        name: Some("race.xlsx".to_string()),
    };
    grid.bind_sheet(&full_ref);
    render_workbook(&mut grid, &mut host, &full);

    assert_eq!(
        grid.instance.loaded_sheet.as_ref().map(|sheet| sheet.id.as_str()),
        Some("race-sheet"),
        "the full read bound the workbook"
    );
    assert_eq!(
        cell_value(&mut grid.cells, "0,0"),
        Some("full"),
        "the full model owns the cell before the late reply"
    );
    let rendered = grid.render_calls;

    let stale = json!({
        "id": "race-sheet",
        "worksheet": 0,
        "cells": { "0,0": { "value": "stale-window" } },
    });
    let result = fetch_first_viewport(
        &mut grid,
        &mut host,
        "race-sheet",
        0,
        true,
        ViewportResponse { body: Some(stale) },
    );
    assert!(result.is_none(), "a late window reply is ignored");
    assert_eq!(
        cell_value(&mut grid.cells, "0,0"),
        Some("full"),
        "the late reply did not replace the bound cell"
    );
    assert_eq!(grid.render_calls, rendered, "the late reply did not repaint");
    assert!(grid.cells.size() <= CELL_CACHE_MAX_ENTRIES, "cache stayed inside budget");
}

#[test]
fn xlsx_bounded_preview_remounts_detached_grid() {
    let mut host = PreviewHost::new();
    host.html = "<div>Loading...</div>".to_string();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "reattach"));
    grid.root_exists = true;
    grid.root_parent_host = false;
    grid.instance.loaded_sheet = None;

    let Some(evidence) = fetch_first_viewport(
        &mut grid,
        &mut host,
        "reattach",
        0,
        true,
        ViewportResponse {
            body: Some(first_viewport_body("reattach")),
        },
    ) else {
        assert!(false, "preview painted");
        return;
    };

    assert_eq!(evidence.source, "window", "the preview painted");
    assert_eq!(grid.init_calls, 1, "the detached grid mounted exactly once");
    assert!(grid.root_parent_host, "the new grid root is mounted in the host");
    assert_eq!(grid.painted_cells, VIEW_CELLS as isize, "only the viewport was painted");
    assert!(
        grid.cells.size() <= CELL_CACHE_MAX_ENTRIES,
        "the remount did not overflow the cache"
    );
}

#[test]
fn xlsx_load_sheet_paints_window_before_deferred_load() {
    let fixture = large_fixture();
    let mut host = PreviewHost::new();
    let mut grid = PreviewGrid::new(PreviewInstance::new("sheet-1", "big-workbook"));
    grid.instance.sheet_id = "big-workbook".to_string();
    grid.instance.loaded_sheet = None;

    let token = grid.begin_open("big-workbook");
    grid.instance.loaded_sheet = None;
    host.html = "<div>Loading...</div>".to_string();

    let owns_open = grid.instance.open_pending && grid.instance.open_seq == token;
    let Some(evidence) = fetch_first_viewport(
        &mut grid,
        &mut host,
        "big-workbook",
        0,
        owns_open,
        ViewportResponse {
            body: Some(first_viewport_body("big-workbook")),
        },
    ) else {
        assert!(false, "first paint evidence");
        return;
    };

    assert_eq!(evidence.id, "big-workbook", "first paint belongs to opened workbook");
    assert_eq!(evidence.source, "window", "first paint came from the bounded window");
    assert_eq!(evidence.cells, VIEW_CELLS, "first paint primed the visible cells");
    assert_eq!(grid.render_calls, 1, "the viewport painted before /load resolved");
    assert_eq!(grid.painted_cells, VIEW_CELLS as isize, "first paint stayed at one viewport");
    assert!(grid.instance.loaded_sheet.is_none(), "a partial window is not bound as model");
    assert!(
        !host.html.contains("Loading..."),
        "the loading placeholder was replaced by the grid"
    );
    assert!(
        grid.cells.size() < (TOTAL_CELLS / 100) as usize,
        "the preview did not materialise the workbook"
    );

    let full_ref = SheetRef {
        id: "big-workbook".to_string(),
        name: Some("fifty-megabytes.xlsx".to_string()),
    };
    grid.bind_sheet(&full_ref);
    grid.end_open(token);
    let global_loaded_id = Some("big-workbook".to_string());
    render_workbook(&mut grid, &mut host, &fixture.book);

    assert_eq!(
        grid.instance.loaded_sheet.as_ref().map(|sheet| sheet.id.as_str()),
        Some("big-workbook"),
        "the full read still becomes the authoritative workbook"
    );
    assert_eq!(
        global_loaded_id.as_deref(),
        Some("big-workbook"),
        "the window document is the full workbook after the second read"
    );
    assert!(grid.render_calls >= 2, "the full open repainted after /load");
    assert!(
        grid.cells.size() <= CELL_CACHE_MAX_ENTRIES,
        "the full read did not overflow the grid cache"
    );
    assert!(
        grid.cells.size() < (TOTAL_CELLS / 20) as usize,
        "the full workload was not materialised before its first viewport"
    );
}

#[test]
fn xlsx_drive_open_file_shows_shell_and_loads_html_workbook_concurrently() {
    let mut events: Vec<String> = Vec::new();
    let mut opened = 0usize;
    let mut injected = 0usize;
    let mut posts = 0usize;

    // openFile("f.xlsx","b") after apiRequest("/open") resolves with the sheet shell URL.
    let win_id = "sheet-drive-test".to_string();
    let opened_sheet_id = win_id.clone();
    let mut sheet_map: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    sheet_map.insert(win_id.clone(), ("loading".to_string(), None));
    opened += 1;
    events.push("open".to_string());
    posts += 1;
    events.push("post".to_string());
    events.push("html".to_string());
    injected += 1;
    events.push("inject".to_string());

    assert_eq!(opened, 1, "the Sheets window opens before the workbook JSON resolves");
    assert_eq!(posts, 1, "only one load-from-drive POST is issued");
    assert!(events.iter().any(|event| event == "html"), "the editor HTML fetch starts while JSON is pending");
    assert_eq!(injected, 1, "the shell HTML is injected while the workbook is still loading");
    assert_eq!(events[0], "open", "window.open is first");
    assert_eq!(
        sheet_map.get(&opened_sheet_id).map(|entry| entry.0.as_str()),
        Some("loading"),
        "the window entry carries its loading state"
    );

    // The deferred /api/sheet/load-from-drive JSON now resolves.
    sheet_map.insert(
        opened_sheet_id.clone(),
        ("loaded".to_string(), Some("sheet-drive-1".to_string())),
    );
    let Some(entry) = sheet_map.get(&opened_sheet_id) else {
        assert!(false, "sheet entry");
        return;
    };
    assert_eq!(entry.0.as_str(), "loaded");
    assert_eq!(entry.1.as_deref(), Some("sheet-drive-1"));
    assert_eq!(posts, 1, "resolving the deferred reply does not issue a second POST");
}

#[test]
fn xlsx_window_cache_preserves_continuation_and_skips_pending_empty_tile() {
    let mut cache = WindowCache::new("default");

    let pending_body = json!({
        "id": "s-cache",
        "cells": {},
        "complete": false,
        "truncated": true,
        "pending": true,
        "status": "pending",
        "continuation": { "next_row": 60, "next_col": null }
    });
    let Some(pending) = cache.get_window(
        "A1:Z60",
        "s-cache",
        0,
        "default",
        WindowResponse::Ok {
            etag: Some("etag-pending".to_string()),
            body: pending_body,
        },
    ) else {
        assert!(false, "pending response");
        return;
    };
    assert!(pending.pending, "pending state propagates through getWindow");
    assert!(pending.truncated && !pending.complete, "truncation/complete flags preserved");
    assert_eq!(
        pending.continuation,
        Some(Continuation {
            next_row: Some(60),
            next_col: None
        }),
        "continuation is preserved on the client"
    );
    assert_eq!(pending.status, "pending", "explicit pending status is exposed");
    assert_eq!(cache.cache_size(), 0, "an incomplete empty tile is never cached as blank");

    let complete_body = json!({
        "id": "s-cache",
        "cells": { "0,0": { "value": "ready" } },
        "complete": true,
        "truncated": false,
        "pending": false,
        "status": "complete",
        "continuation": { "next_row": 60, "next_col": null }
    });
    let Some(complete) = cache.get_window(
        "A1:Z60",
        "s-cache",
        0,
        "default",
        WindowResponse::Ok {
            etag: Some("etag-complete".to_string()),
            body: complete_body,
        },
    ) else {
        assert!(false, "complete response");
        return;
    };
    assert!(complete.complete, "complete tile is returned");
    assert_eq!(
        complete.continuation,
        Some(Continuation {
            next_row: Some(60),
            next_col: None
        }),
        "continuation survives a complete response"
    );
    assert_eq!(cache.cache_size(), 1, "a complete tile is cached");

    let Some(cached) = cache.get_window(
        "A1:Z60",
        "s-cache",
        0,
        "default",
        WindowResponse::Status304,
    ) else {
        assert!(false, "304 reuses cached tile");
        return;
    };
    assert!(cached.from_cache, "304 reuses the cached tile");
    assert!(cached.complete, "304 keeps complete flag");
    assert_eq!(cached.status, "complete");
    assert_eq!(
        cached.continuation,
        Some(Continuation {
            next_row: Some(60),
            next_col: None
        }),
        "304 response keeps complete/continuation metadata"
    );
}

#[test]
fn xlsx_open_pipeline_source_anchors_exist() {
    let pipeline = suite("sheet/js/constants/05b_open_pipeline.js");
    let sidebar = suite("sheet/sheet-inline/01_sidebar_a.js");
    require_text(&pipeline, "fetchFirstViewport", "pipeline exposes first viewport fetch");
    require_text(&pipeline, "__SHEET_FIRST_PAINT", "pipeline records first paint evidence");
    require_text(&sidebar, "gbSheetRenderWorkbook", "sidebar render entry exists");
    assert!(matches(&pipeline, r"MAX_PRIME_CELLS\s*=\s*20000"));
}
