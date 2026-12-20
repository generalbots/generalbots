//! Offline Rust contracts for #4212 (waterfall viewport bounds / negative
//! bars / chart Apply) and #4213 (pivot COUNT text/blank handling and axis
//! totals). Reads the shipped sources without spawning node or python.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

#[test]
fn pivot_count_normalizes_and_ignores_blank_or_invalid_values() {
    let aggregate = repo_file("botserver/crates/botsheet/src/handlers/pivot/aggregate.rs");
    let helpers = repo_file("botserver/crates/botsheet/src/handlers/pivot/helpers.rs");
    let resolver = repo_file("botserver/crates/botsheet/src/handlers/pivot/resolve.rs");
    let compute = repo_file("botserver/crates/botsheet/src/handlers/pivot/compute.rs");
    assert_contains(&aggregate, "pub(super) const fn token(self) -> &'static str", "canonical token");
    assert_contains(&aggregate, "Aggregation::Count => Some(self.populated as f64)", "COUNT uses populated");
    assert_contains(&aggregate, "Aggregation::CountNumbers => Some(self.count as f64)", "COUNT_NUMBERS uses numeric count");
    assert_contains(&aggregate, "populated: finite,", "non-finite numbers are not populated");
    assert_contains(
        &aggregate,
        "if !row_axis {\n            row_totals.clear();\n        }",
        "no phantom row totals",
    );
    assert_contains(
        &aggregate,
        "if !col_axis {\n            col_totals.clear();\n        }",
        "no phantom column totals",
    );
    assert_contains(&helpers, "Some(CellValue::Number(number)) => number.is_finite(),", "typed finite numbers only");
    assert_contains(&helpers, "Some(CellValue::Text(text)) => !text.trim().is_empty(),", "typed blank text ignored");
    assert_contains(&helpers, "canonical_error_literal(trimmed).is_none()", "untyped errors ignored");
    assert_contains(&helpers, "pub(super) fn cell_to_key", "blank grouping keys");
    assert_contains(&resolver, "aggregation: aggregation.token().to_string(),", "handler stores canonical token");
    assert_contains(&compute, "cell_to_key(worksheet.data.get", "handler groups blank keys consistently");

    let panels = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js");
    assert_contains(&panels, "var allBlank = parts.every(function (part) { return part === \"\"; });", "blank composite key label");
    assert_contains(&panels, "return escapeHtml(text) || \"(blank)\";", "blank key fallback");
    assert_contains(&panels, "if (!hasColAxis) {", "row-only header branch");
}

#[test]
fn waterfall_bounds_stay_viewport_metadata_and_negative_bars_render() {
    let data = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/31_charting_data.js");
    assert_contains(&data, "Source values stay immutable (#4212)", "range source immutability");
    assert_absent(&data, "clamp(numeric, bounds.low, bounds.high)", "bindRange must not clamp source");
    assert_absent(&data, "clamp(value, boundsOf(options).low, boundsOf(options).high)", "model must not clamp source");
    assert_contains(&data, "bounds: viewport,", "viewport metadata in model");

    let cartesian = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/34a_charting_types_cartesian.js");
    assert_contains(&cartesian, "Explicit min/max options only control the viewport (#4212)", "viewport comment");
    assert_contains(&cartesian, "function viewportBounds(ctx, paddedLow, paddedHigh)", "viewport helper");
    assert_contains(&cartesian, "if (high < low) return { low: high, high: low };", "reversed bounds stay finite");
    assert_contains(&cartesian, "const entries = [];", "waterfall tracks source indices for labels");
    assert_contains(&cartesian, "return label != null ? label : String(entry.index + 1);", "labels keep gaps aligned");
    assert_contains(&cartesian, "if (!Number.isFinite(numeric)) return;", "non-finite waterfall values skipped");
    assert_contains(&cartesian, "const clipped = clippedBarRange(yFrom, yTo, plotTop, plotBottom);", "bars clipped to viewport");
    assert_contains(&cartesian, "opacity: 0.35, rx: 1,", "off-scale marker for clipped bars");
    assert_contains(&cartesian, "step.delta >= 0 ? \"#009E73\" : \"#D55E00\"", "negative bars keep loss colour");
    assert_contains(&cartesian, "const totalY = scale.y(running);", "total uses immutable running total");
}

#[test]
fn chart_apply_rebuilds_layers_without_dropping_core_charts() {
    let render = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/36_charting_render.js");
    assert_contains(&render, "no XLSX chart-part round trip", "local-only chart disclaimer");
    assert_contains(&render, "body.querySelectorAll(\".ss-chart-float\").forEach(function (el) { el.remove(); });", "apply removes prior layers");
    assert_contains(&render, "else window.SheetChartsRender.renderChart(chart);", "apply keeps non-advanced stored charts");
    assert_contains(&render, "localCharts().forEach(function (chart) { makeLayer(chart, true, \"local-\" + chart.id); });", "apply keeps local charts");
    assert_absent(&render, "coreLayers[i]", "apply no longer indexes core layers by stored chart index");
    assert_contains(&render, "function makeLayer(def, local, id)", "layer bootstrap");
    assert_contains(&render, "const before = body ? Array.from(body.querySelectorAll(\".ss-chart-float\")) : [];", "new layer detection");
}

#[test]
fn acknowledged_sheet_edits_refresh_visible_charts_without_rebuilding_layers() {
    let api = repo_file("botui/ui/suite/sheet/js/constants/05_sheet_api.js");
    let remote = repo_file("botui/ui/suite/sheet/js/constants/04b_collab_version.js");
    let base = "botui/ui/suite/sheet/js/modules-sheet-advanced/";
    let source = |name| repo_file(&format!("{base}{name}"));
    let clipboard = source("05_clipboard.js");
    let undo = source("04_undo.js");
    let refresh = source("37b_charting_refresh.js");
    let data = source("31_charting_data.js");

    assert_contains(&api, "if (acknowledged(out)) D.notifyChartDataChanged?.(sheetId);", "cell and formula writes notify only after the recalc acknowledgement");
    assert_contains(&clipboard, "api().updateCell(cell.ref, cell.value)", "paste uses the acknowledged cell path");
    assert_contains(&undo, "updates.push(a.updateCell(", "local undo and redo use the acknowledged cell path");
    assert_contains(&remote, "window.SheetDefaults?.notifyChartDataChanged?.(docId)", "collaboration and server history also refresh charts");
    assert_contains(&refresh, "await Promise.allSettled(defaults.pendingWrites.get(ctx.id));", "bulk writes settle before chart inputs are read");
    assert_contains(&refresh, "worksheetIndex: index", "cross-sheet references fetch their own worksheet");
    assert_contains(&refresh, "cell?.typed?.t === \"number\" ? cell.typed.v", "charts use current numeric formula output");
    assert_contains(&refresh, "current.worksheet !== ctx.worksheet", "stale responses cannot repaint a different worksheet");
    assert_contains(&data, "(!read || !item.values_ref)", "an authoritative empty named range does not revive old series values");
    assert_contains(&source("18_charts.js"), "svg.outerHTML = plot(", "core charts replace only the plot");
    assert_contains(&source("36_charting_render.js"), "table.replaceWith(next);", "advanced charts keep their controls and update the data table");
}
