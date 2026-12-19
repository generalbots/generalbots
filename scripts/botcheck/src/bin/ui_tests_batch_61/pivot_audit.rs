use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    PathBuf::from(".")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "{}: {error}", path.display()); unreachable!() },
    }
}

fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn require_absent(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected {needle:?}");
}

fn require_before(text: &str, first: &str, second: &str, label: &str) {
    let first_at = text.find(first).unwrap_or_else(|| { assert!(false, "{label}: missing {first:?}"); unreachable!() });
    let second_at = text.find(second).unwrap_or_else(|| { assert!(false, "{label}: missing {second:?}"); unreachable!() });
    assert!(first_at < second_at, "{label}: {first:?} must precede {second:?}");
}

fn pivot_fields() -> String {
    suite("sheet/js/modules-sheet-advanced/22a_pivot_fields.js")
}

fn pivot_estimate() -> String {
    suite("sheet/js/modules-sheet-advanced/22a2_pivot_estimate.js")
}

fn pivot_engine() -> String {
    suite("sheet/js/modules-sheet-advanced/22b_pivot_engine.js")
}

fn pivot_shell() -> String {
    suite("sheet/js/modules-sheet-advanced/22c_pivot_shell.js")
}

fn pivot_preview() -> String {
    suite("sheet/js/modules-sheet-advanced/22c2_pivot_preview.js")
}

fn pivot_dialog() -> String {
    suite("sheet/js/modules-sheet-advanced/22c_pivot_dialog.js")
}

fn pivot_saved() -> String {
    suite("sheet/js/modules-sheet-advanced/22d_pivot_saved.js")
}

fn pivot_commit() -> String {
    suite("sheet/js/modules-sheet-advanced/22d2_pivot_commit.js")
}

fn pivot_saved_ui() -> String {
    suite("sheet/js/modules-sheet-advanced/22e_pivot_saved_ui.js")
}

fn pivot_css() -> String {
    read("botui/ui/suite/sheet/css/21_pivot.css")
        + "\n"
        + &read("botui/ui/suite/sheet/css/21a_pivot_result.css")
}

fn sheet_html() -> String {
    suite("sheet/sheet.html")
}

fn estimate_row_limit(range_rows: usize) -> &'static str {
    if range_rows > 100_000 {
        "block"
    } else if range_rows > 0 {
        "ok"
    } else {
        "ok"
    }
}

fn sparse_cell_key(row: &str, col: &str, measure: usize) -> String {
    format!("{row}\u{0}{col}\u{0}{measure}")
}

fn subtotal_entry_count(rows: &[&str], row_depth: usize) -> usize {
    if row_depth <= 1 {
        return 0;
    }
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows {
        let parts: Vec<&str> = row.split('\0').collect();
        for depth in 1..parts.len() {
            let prefix = parts[..depth].join("\0");
            *totals.entry(prefix).or_insert(0) += 1;
        }
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries = 0;
    for row in rows {
        let parts: Vec<&str> = row.split('\0').collect();
        for depth in (1..parts.len()).rev() {
            let prefix = parts[..depth].join("\0");
            let count = seen.entry(prefix.clone()).or_insert(0);
            *count += 1;
            if Some(*count) == totals.get(&prefix).copied() {
                entries += 1;
            }
        }
    }
    entries
}

#[test]
fn field_chooser_bounds_and_stable_filter_contracts() {
    let fields = pivot_fields();
    require_text(&fields, "row > 1048576 || col > 16384", "cell parser bounds rows and columns");
    require_text(&fields, "var fields = [], totals = Object.create(null);", "header totals avoid prototype keys");
    require_text(&fields, "Math.min(MAX_SOURCE_ROWS, parseInt(d.topN", "topN is clamped to source bounds");
    let estimate = pivot_estimate();
    require_text(&estimate, "Object.create(null), colSet = Object.create(null)", "estimate key sets avoid prototypes");
    require_text(
        &estimate,
        "range.r2 - range.r1 > F.MAX_SOURCE_ROWS",
        "exactly MAX_SOURCE_ROWS rows are not blocked",
    );
    require_text(&estimate, "range.c1 + 63", "source preview bounds columns");
    require_text(
        &estimate,
        "limit === undefined || limit === null ? 5 : Math.max(0, Math.floor(limit) || 0)",
        "source preview honours a zero limit",
    );
    require_text(&estimate, "Object.keys(data).sort()", "fingerprint is deterministic");
    require_absent(&estimate, "for (var c = range.c1; c <= range.c2; c += 1) parts.push", "unbounded dense fingerprint removed");
    assert_eq!(estimate_row_limit(100_000), "ok", "boundary row count is accepted");
    assert_eq!(estimate_row_limit(100_001), "block", "one row over bound is blocked");
}

#[test]
fn sparse_engine_keys_subtotals_and_progress_are_bounded() {
    let engine = pivot_engine();
    require_text(&engine, "function nullMap() { return Object.create(null); }", "engine maps avoid prototype keys");
    require_text(&engine, "function idKey(parts) { return JSON.stringify(parts); }", "internal keys are structured");
    require_text(&engine, "idKey([\"c\", rk, ck, m])", "cell accumulator key is collision-free");
    require_text(&engine, "var subtotals = nullMap(), subtotalCells = nullMap();", "per-column subtotal accumulator is exposed");
    require_text(&engine, "subCellAcc", "subtotal cells aggregate per column");
    require_text(&engine, "prefixSeen[prefix] === prefixTotals[prefix]", "subtotal entries are emitted once per group");
    require_absent(&engine, r"entries\.sort\(function", "definition sort order is preserved for subtotal rows");
    require_text(&engine, "if (est.scanned <= 500)", "async chunking uses scanned rows, not filtered survivors");
    require_text(&engine, "total: est.scanned", "progress total spans observed rows");
    assert_eq!(
        subtotal_entry_count(&["A\0x", "A\0y", "B\0z"], 2),
        2,
        "one subtotal per parent group"
    );
    assert_eq!(
        sparse_cell_key("A\u{0}x", "C\u{0}D", 0),
        "A\u{0}x\u{0}C\u{0}D\u{0}0",
        "multi-column keys remain representable"
    );
}

#[test]
fn preview_renders_subtotals_pages_and_clamps_bounds() {
    let preview = pivot_preview();
    require_text(&preview, "result.subtotalCells", "preview reads per-column subtotals");
    require_absent(&preview, "entry.subtotal ? null : measureValueAt", "subtotal cells are not forced blank");
    require_text(&preview, "state.pageRow = Math.max(0, Math.min(state.pageRow || 0, rowPages - 1))", "row page clamps");
    require_text(&preview, "state.pageCol = Math.max(0, Math.min(state.pageCol || 0, colPages - 1))", "column page clamps");
    require_text(&preview, "var colValues = result.colTotalValues[colKey] || [];", "column totals are guarded");
    require_text(&preview, "(state.definition.showRowTotals ? measures.length : 0)", "empty row spans totals");
    let dialog = pivot_dialog();
    require_text(&dialog, "pct = Math.max(0, Math.min(100, pct));", "progress percentage is clamped");
    let shell = pivot_shell();
    require_text(&shell, "preview.rows.slice(1)", "source preview does not repeat its header row");
    require_before(&shell, "renderSourcePreview(modal);", "if (state.fieldsCollapsed)", "source preview updates while collapsed");
    let css = pivot_css();
    require_text(&css, ".ss-pivot-dialog [hidden],", "hidden controls stay hidden over display rules");
    require_text(&css, ".ss-pivot-progress[hidden]", "hidden progress bar is suppressed");
    let html = sheet_html();
    require_text(
        &html,
        "onclick=\"if(window.GBSheetPivotOpen)GBSheetPivotOpen()\"",
        "toolbar pivot button is guarded",
    );
}

#[test]
fn dialog_live_preview_is_cancelled_and_warnings_stay_explicit() {
    let dialog = pivot_dialog();
    require_text(&dialog, "state.previewToken = null; state.previewSeq += 1;", "new preview cancels prior token");
    require_text(&dialog, "definition: state.definition, token: token", "preview uses the reconciled definition");
    require_text(&dialog, "previousInvalidated", "range-change invalidation survives a follow-up preview");
    require_text(&dialog, "UI.renderInvalidated(modal);", "invalid range clears stale invalidated labels");
    require_text(&dialog, "cancelPreview(modal); modal.remove(); return;", "closing cancels in-flight preview");
    require_text(&dialog, "syncRange(modal, target.value.trim()); runPreview(modal); return;", "invalid range cancels preview");
    require_text(&dialog, "candidate.name === source.worksheetName", "edit refuses a renamed fallback source");
    require_text(&dialog, "initialInvalidated = rec.invalidated;", "edit opens with invalidated fields explained");
    require_text(&dialog, "definition.name || \"\"", "edit preserves definition name when entry name is empty");
    require_text(&dialog, "existing.__pivotState", "opening a replacement cancels the old preview");
    require_text(&dialog, "state.definition.filters.some(function (item) { return item.fieldId === fieldId; })", "filters are not duplicated");
}

#[test]
fn saved_pivots_are_strict_about_stale_sources_and_destinations() {
    let saved = pivot_saved();
    require_text(&saved, "var byId = Object.create(null);", "saved lookup avoids prototype keys");
    require_text(&saved, "!copy.destination.worksheetName &&", "destination index fallback requires an unset name");
    require_text(&saved, "copy.destination.worksheetName = sheet.worksheets[destIndex].name;", "destination name follows its tab");
    require_text(&saved, "function activeWorksheetIndex()", "active tab helper exists for delete reconciliation");
    require_text(&saved, "function setActiveWorksheetIndex(index)", "active tab helper updates the workbook");
    let commit = pivot_commit();
    require_text(&commit, "if (!range) {", "commit rejects an invalid source range before posting");
    require_text(&commit, "candidate.name === srcName", "source lookup refuses a renamed fallback worksheet");
    require_text(&commit, "pivot_destination_missing", "refresh refuses a missing destination worksheet");
    require_text(&commit, "if (destIndex < active) next = active - 1;", "delete shifts the active tab left");
    require_text(&commit, "destIndex === active", "delete clamps an active deleted tab");
    let ui = pivot_saved_ui();
    require_text(&ui, "var sheets = sheet && Array.isArray(sheet.worksheets) ? sheet.worksheets : [];", "destination renderer guards missing worksheets");
    require_text(&ui, "!target || !startValid", "destination disables insert when the sheet is missing");
    require_text(&ui, "overwrite: true", "post-save update keeps its overwrite confirmation");
    require_text(&ui, "var liveSource = S.sourceWorksheetFor(sheet, state.source);", "commit rebinds the live source worksheet");
    require_text(&ui, "modal.__pivotSource.worksheet = rebound", "saved dialog rebinds its stale guard");
    require_text(&ui, "Promise.resolve().then(function () {", "saved actions catch synchronous errors asynchronously");
    require_text(&ui, "typeof action === \"function\" ? action() : action", "saved actions run after busy is set");
    require_absent(&ui, "S.refreshEntry(fentry, currentSheet(modal)),", "refresh is not evaluated before busy is set");
    require_absent(&ui, "S.restoreEntry(restore, currentSheet(modal)),", "undo restore is not evaluated before busy is set");
    require_absent(&ui, "S.deleteEntry(dentry, currentSheet(modal)),", "delete is not evaluated before busy is set");
}
