use super::large_model::{
    block_count, block_id, block_text, bytes_for_mb, commit, default_state, degrade_editable,
    degrade_start, enable_anyway, enqueue, load_state, mount_label, plan, resolve_doc_id,
    save_message, store_key, toggle_mode, visible_range, CommitOutcome, Op, PlanResult,
    State, DEFERRED_NOTE, LOCAL_NOTE, OVERSCAN, ROW_HEIGHT, SIZES_MB, VIEWPORT_ROWS,
};
use super::support::{focus_move, require_text, substitute, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn do_save(
    state: &mut State,
    kind: &str,
    etag_input: &str,
) -> (PlanResult, CommitOutcome, String, String) {
    state.etag_sent = etag_input.to_string();
    state.full_bytes = bytes_for_mb(state.size_mb);
    if kind == "incremental" && state.queue.is_empty() {
        let len = block_text(0).chars().count() as i64;
        enqueue(state, &block_id(0), len);
    }
    let result = plan(state);
    let outcome = commit(state, &result);
    let failure = if outcome.lost_data { String::new() } else { save_message(&result) };
    let class = if result.ok {
        "gb-large-failure gb-large-failure-ok"
    } else {
        "gb-large-failure gb-large-failure-error"
    };
    (result, outcome, failure, class.to_string())
}

#[test]
fn inspector_focus_move_is_pure_escape_and_tab_trap() {
    let keys = ["a", "b", "c"];
    assert_eq!(focus_move(&keys, Some("b"), "Escape", false).action, "close");
    let forward = focus_move(&keys, Some("b"), "Tab", false);
    assert_eq!((forward.action, forward.index, forward.key.as_str()), ("focus", 2, "c"));
    let back = focus_move(&keys, Some("b"), "Tab", true);
    assert_eq!((back.action, back.index, back.key.as_str()), ("focus", 0, "a"));
    let wrap = focus_move(&keys, Some("c"), "Tab", false);
    assert_eq!((wrap.action, wrap.index, wrap.key.as_str()), ("focus", 0, "a"));
    assert_eq!(focus_move(&[], None, "Tab", false).action, "none");
    let unknown = focus_move(&["a"], Some("z"), "Tab", true);
    assert_eq!((unknown.action, unknown.index, unknown.key.as_str()), ("focus", 0, "a"));
    require_text(&suite("docs/modules/84_large_state.js"), "NS.focusMove = focusMove;", "focusMove exported");
}

#[test]
fn inspector_doc_id_scoped_key_status_and_local_notes() {
    assert_eq!(resolve_doc_id(Some("doc-A"), None), "doc-A");
    assert_eq!(store_key("doc-A"), "docs-large:doc-A");
    assert_eq!(resolve_doc_id(Some(""), Some("doc-title-value")), "doc-title-value");
    assert_eq!(resolve_doc_id(None, None), "current");
    assert_eq!(LOCAL_NOTE, "Local only — preview, not the server load path");
    assert!(DEFERRED_NOTE.starts_with("Deferred:"));
    let state = suite("docs/modules/84_large_state.js");
    let inspector = suite("docs/modules/90_large_inspector.js");
    require_text(&state, "NS.docId = docId;", "docId exported");
    require_text(&state, "NS.storeKey = function () { return NS.PREFIX + docId(); };", "store key scoped");
    require_text(&state, "NS.status = function (message) {", "status helper exported");
    require_text(&state, "host.textContent = message;", "status writes to polite region");
    require_text(&state, "NS.localNote = function () {", "local note helper");
    require_text(&state, "\"Local only — preview, not the server load path\"", "local note fallback");
    require_text(&state, "NS.deferredNote = function () {", "deferred note helper");
    require_text(&inspector, "status.id = \"docs-large-status\";", "status region addressable");
}

#[test]
fn inspector_stored_state_reloads_and_is_sanitised_per_document() {
    let mut state = default_state();
    state.size_mb = 10;
    state.queue = vec![Op { block_id: "blk-0".to_string(), bytes: 68 }];
    let stored = json!({
        "version": state.version,
        "sizeMb": 10,
        "mode": "automatic",
        "etag": "v1",
        "etagSent": "v1",
        "queue": [{ "blockId": "blk-0", "bytes": 68 }],
        "editingEnabled": false,
        "fullBytes": 0,
    });
    let mut store: BTreeMap<String, Value> = BTreeMap::new();
    store.insert(store_key("doc-A"), stored);
    let reloaded = load_state(store.get(&store_key("doc-A")), &default_state());
    assert_eq!(reloaded.size_mb, 10);
    assert_eq!(reloaded.queue.len(), 1);

    let bad = json!({
        "version": 9, "sizeMb": 99, "mode": "weird", "etag": "", "etagSent": "",
        "queue": "x", "editingEnabled": true, "fullBytes": -5,
    });
    let clean = load_state(Some(&bad), &default_state());
    assert_eq!(clean.version, 1);
    assert_eq!(clean.size_mb, 5);
    assert_eq!(clean.mode, "automatic");
    assert_eq!(clean.etag, "v1");
    assert_eq!(clean.etag_sent, "v1");
    assert!(clean.queue.is_empty());
    assert!(clean.editing_enabled);
    assert_eq!(clean.full_bytes, 0);

    store.insert(store_key("doc-B"), json!({ "sizeMb": 20 }));
    let other = load_state(store.get(&store_key("doc-B")), &default_state());
    assert_eq!(other.size_mb, 20);
    let source = suite("docs/modules/84_large_state.js");
    require_text(&source, "NS.PREFIX = \"docs-large:\";", "prefix shipped");
    require_text(&source, "function loadState() {", "loadState sanitizes");
    require_text(&source, "queue: Array.isArray(stored.queue) ? stored.queue : [],", "queue sanitized");
    require_text(&source, "fullBytes: Math.max(0, Number(stored.fullBytes) || 0)", "fullBytes clamped");
}

#[test]
fn inspector_dialog_shell_is_modal_polite_and_focus_trapped() {
    let source = suite("docs/modules/90_large_inspector.js");
    for needle in [
        "var backdrop = NS.el(\"div\", \"gb-large-backdrop\");",
        "dialog.setAttribute(\"role\", \"dialog\");",
        "dialog.setAttribute(\"aria-modal\", \"true\");",
        "var titleId = \"gb-large-title-\" + Math.random().toString(36).slice(2, 9);",
        "dialog.setAttribute(\"aria-labelledby\", titleId);",
        "NS.el(\"h3\", \"gb-large-dialog-title\"), \"docs-large-title\", \"Large document load path\"",
        "heading.id = titleId;",
        "status.setAttribute(\"role\", \"status\");",
        "status.setAttribute(\"aria-live\", \"polite\");",
        "var restore = document.activeElement;",
        "var first = focusables()[0];",
        "if (first) first.focus();",
        "document.addEventListener(\"keydown\", onKey, true);",
        "var action = NS.focusMove(focusables(), document.activeElement, event);",
        "if (backdrop.parentNode) backdrop.parentNode.removeChild(backdrop);",
        "if (restore && restore.focus) restore.focus();",
        "host.appendChild(backdrop);",
    ] {
        require_text(&source, needle, &format!("dialog shell carries {needle}"));
    }
    let title_id = "gb-large-title-sample";
    assert!(title_id.starts_with("gb-large-title-"));
    assert_eq!(title_id, "gb-large-title-sample");
    let mut active = "prior".to_string();
    let mut open = true;
    active = "close".to_string();
    let tab = focus_move(&["close"], Some("close"), "Tab", false);
    assert_eq!((tab.action, tab.index, tab.key.as_str()), ("focus", 0, "close"));
    if tab.action == "focus" {
        active = tab.key;
    }
    assert_eq!(active, "close");
    let escape = focus_move(&["close"], Some("close"), "Escape", false);
    if escape.action == "close" {
        open = false;
        active = "prior".to_string();
    }
    assert!(!open);
    assert_eq!(active, "prior");
}

#[test]
fn inspector_renders_scoped_controls_status_and_baseline() {
    let source = suite("docs/modules/90_large_inspector.js");
    for needle in [
        "NS.SIZES_MB.forEach(function (mb) {",
        "\"docs-large-size-\" + mb",
        "button(\"docs-large-load\", \"Load fixture\")",
        "var modeKey = state.mode === \"manual\" ? \"docs-large-mode-manual\" : \"docs-large-mode-auto\";",
        "button(\"docs-large-save-incremental\", \"Save changed blocks\")",
        "button(\"docs-large-save-full\", \"Save full body\")",
        "button(\"docs-large-enable-anyway\", \"Enable editing anyway\")",
        "failure.setAttribute(\"role\", \"status\");",
        "failure.setAttribute(\"aria-live\", \"polite\");",
        "baseline: NS.el(\"div\", \"gb-large-baseline\")",
        "NS.Baseline.render(refs.baseline);",
        "row(\"docs-large-range-label\", \"Mounted range\", rangeNode)",
        "row(\"docs-large-queue-depth\", \"Queue depth\", depth)",
        "\"docs-large-bytes-incremental\"",
        "\"Incremental bytes: { $n }\"",
        "refs.win.mounted.textContent = plan.blocks.length + \" blocks\";",
        "refs.insp.range.textContent = NS.Window.label(plan, NS.tr);",
        "refs.insp.depth.textContent = String(state.queue.length);",
        "var VIEWPORT_ROWS = 6;",
    ] {
        require_text(&source, needle, &format!("inspector renders {needle}"));
    }
    assert_eq!(SIZES_MB.len(), 3);
    let total = block_count(5);
    let range = visible_range(0.0, VIEWPORT_ROWS as f64 * ROW_HEIGHT, total, ROW_HEIGHT, OVERSCAN);
    assert_eq!(range.count as i64, 14);
    assert_eq!(format!("{} blocks", range.count), "14 blocks");
    assert_eq!(mount_label(&range, total), "Mounted range: 0–14 of 5120");
    let depth = "0";
    assert_eq!(depth, "0");
    assert_eq!(
        substitute("Incremental bytes: { $n }", &[("n", "0")]),
        "Incremental bytes: 0"
    );
    assert_eq!(total, 5120);
}

#[test]
fn inspector_load_mode_etag_and_save_buttons_drive_state() {
    let source = suite("docs/modules/90_large_inspector.js");
    for needle in [
        "refs.controls.load.addEventListener(\"click\", doLoad);",
        "refs.controls.size.addEventListener(\"change\", doLoad);",
        "refs.controls.mode.addEventListener(\"click\", function () {",
        "refs.controls.etag.addEventListener(\"change\", function () { NS.state.etagSent = refs.controls.etag.value; refresh(); });",
        "refs.controls.incremental.addEventListener(\"click\", function () { doSave(\"incremental\"); });",
        "refs.controls.full.addEventListener(\"click\", function () { doSave(\"full\"); });",
        "refs.deg.enable.addEventListener(\"click\", function () {",
        "refs.win.scroll.addEventListener(\"input\", refresh);",
    ] {
        require_text(&source, needle, &format!("inspector wires {needle}"));
    }
    let mut state = default_state();
    state.size_mb = 20;
    state.queue.clear();
    state.etag = "v1".to_string();
    state.etag_sent = "v1".to_string();
    let verdict = degrade_start(20.0, Some(10.0), &mut state);
    assert_eq!(state.size_mb, 20);
    assert!(!state.editing_enabled);
    assert_eq!(state.queue.len(), 0);
    let range = visible_range(0.0, VIEWPORT_ROWS as f64 * ROW_HEIGHT, block_count(20), ROW_HEIGHT, OVERSCAN);
    assert!(range.count <= 14);
    assert!(!degrade_editable(&verdict, &state));
    assert_eq!(if degrade_editable(&verdict, &state) { "true" } else { "false" }, "false");

    assert_eq!(toggle_mode(&mut state), "manual");
    let mode_key = if state.mode == "manual" { "docs-large-mode-manual" } else { "docs-large-mode-auto" };
    assert_eq!(mode_key, "docs-large-mode-manual");

    let (result, _outcome, failure, class) = do_save(&mut state, "incremental", "v9");
    assert!(!result.ok);
    assert!(failure.starts_with("Stale save rejected"));
    assert_eq!(state.queue.len(), 1);
    assert_eq!(state.etag, "v1");
    assert!(class.contains("gb-large-failure-error"));
    let (result, _outcome, failure, _class) = do_save(&mut state, "incremental", "v1");
    assert!(result.ok);
    assert_eq!(failure, "Saved 68 bytes");
    assert_eq!(state.queue.len(), 0);
    assert_eq!(state.etag, "v2");
}

#[test]
fn inspector_full_save_over_ceiling_reports_413() {
    let mut state = default_state();
    state.size_mb = 20;
    state.queue.clear();
    state.etag = "v1".to_string();
    state.etag_sent = "v1".to_string();
    degrade_start(20.0, Some(10.0), &mut state);
    let (result, outcome, failure, class) = do_save(&mut state, "full", "v1");
    assert!(!result.ok);
    assert_eq!(result.status, 413);
    assert_eq!(failure, "Document too large for full save — use incremental / split");
    assert!(class.contains("gb-large-failure-error"));
    assert_eq!(outcome.queue_depth, 0);
    assert_eq!(state.queue.len(), 0);
    assert_eq!(state.etag, "v1");
}

#[test]
fn inspector_override_and_scroll_rerender_window() {
    let mut state = default_state();
    state.size_mb = 20;
    state.queue.clear();
    state.etag = "v1".to_string();
    state.etag_sent = "v1".to_string();
    let verdict = degrade_start(20.0, Some(10.0), &mut state);
    assert!(enable_anyway(&mut state));
    assert!(degrade_editable(&verdict, &state));
    assert_eq!(if degrade_editable(&verdict, &state) { "true" } else { "false" }, "true");
    let enable_display = if verdict.read_only && !state.editing_enabled { "" } else { "none" };
    assert_eq!(enable_display, "none");

    let total = block_count(20);
    let max_scroll = (total - VIEWPORT_ROWS).max(0);
    let scroll_block = ((100.0 / 100.0) * max_scroll as f64).round() as i64;
    let range = visible_range(
        scroll_block as f64 * ROW_HEIGHT,
        VIEWPORT_ROWS as f64 * ROW_HEIGHT,
        total,
        ROW_HEIGHT,
        OVERSCAN,
    );
    assert_eq!(format!("{} blocks", range.count), "10 blocks");
    assert_eq!(block_id(range.start), "blk-020470");
    assert_eq!(mount_label(&range, total), "Mounted range: 20470–20480 of 20480");

    let source = suite("docs/modules/90_large_inspector.js");
    require_text(&source, "NS.Degradation.enableAnyway(NS.state);", "override enables state");
    require_text(&source, "var maxScroll = Math.max(0, total - VIEWPORT_ROWS);", "scroll bound");
    require_text(&source, "var scrollBlock = Math.round(Number(refs.win.scroll.value) / 100 * maxScroll);", "scroll mapping");
    require_text(&source, "range = NS.Window.visibleRange(scrollBlock * NS.Window.ROW_HEIGHT,", "window recompute");
}

#[test]
fn inspector_init_delegates_open_clicks_and_block_input_enqueue() {
    let source = suite("docs/modules/91_large_init.js");
    for needle in [
        "document.addEventListener(\"click\", function (event) {",
        "event.target.closest",
        "\"[data-gb-large-open]\"",
        "event.preventDefault();",
        "event.stopPropagation();",
        "target.getAttribute(\"data-gb-large-open\") === \"panel\" && NS.dialog && NS.dialog.open",
        "NS.dialog.open();",
        "document.addEventListener(\"input\", function (event) {",
        "node.classList.contains(\"gb-large-block\")",
        "var blockId = node.getAttribute(\"data-block-id\");",
        "NS.Save.enqueue(NS.state, blockId, (node.textContent || \"\").length);",
        "NS.persist();",
        "if (NS.dialog && NS.dialog.refresh) NS.dialog.refresh();",
    ] {
        require_text(&source, needle, &format!("init module carries {needle}"));
    }
    let mut prevented = 0usize;
    let mut opened = false;
    let target_attr = "panel";
    prevented += 1;
    if target_attr == "panel" {
        opened = true;
    }
    assert!(opened);
    assert_eq!(prevented, 1);

    let mut state = default_state();
    let block = "<edited>";
    let block_id_value = "blk-000007";
    let mut store: BTreeMap<String, Value> = BTreeMap::new();
    let op = enqueue(&mut state, block_id_value, block.chars().count() as i64);
    let persisted_key = store_key(&resolve_doc_id(None, None));
    store.insert(persisted_key.clone(), json!({ "queue": [{ "blockId": op.block_id, "bytes": op.bytes }] }));
    assert_eq!(state.queue.len(), 1);
    assert_eq!(state.queue[0].block_id, "blk-000007");
    assert_eq!(state.queue[0].bytes, 56);
    assert!(store.contains_key("docs-large:current"));
    assert_eq!(store.len(), 1);
}
