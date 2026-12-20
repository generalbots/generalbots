use super::sheet_chart_model::{
    bind_range, model, parse_range, series_range_labels, Env, Point, Range,
};
use super::support::{forbid_text, read, require_text, suite};
use serde_json::json;

#[test]
fn sheet_chart_source_contracts() {
    let toolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
    let css = read("botui/ui/suite/sheet/css/10_charting.css");
    let charts = suite("sheet/js/modules-sheet-advanced/03_charts.js");
    let handlers = read("botserver/crates/botsheet/src/handlers/data_ops/charts.rs");

    assert!(toolbar.contains("gb-chart-form") && toolbar.contains("gb-chart-field"));
    assert!(toolbar.contains("data-chart-preview") && toolbar.contains("data-chart-retry"));
    assert!(toolbar.contains("form.chart.label_range") && toolbar.contains("form.chart.error"));
    assert!(toolbar.contains("hx-on::after-request") && toolbar.contains("gbSheetChartFormAfterRequest"));
    require_text(&css, "#chart-modal .ss-modal-content", "chart modal theme override");
    require_text(&css, "--sheet-fg", "chart modal theme token");
    require_text(&css, ".gb-chart-field input:focus-visible", "chart control focus ring");
    require_text(&charts, "function sheetId()", "chart JS live sheet id helper");
    require_text(&charts, "currentSheetId", "chart JS resolves live workbook binding");
    require_text(&charts, "function chartFormAfterRequest", "chart request helper");
    require_text(&charts, "formIsStale", "chart stale context guard");
    require_text(&charts, "data-chart-preview", "chart preview region");
    require_text(&charts, "bindRange(range)", "chart preview binds series before submit");
    forbid_text(
        &charts,
        "__SHEET_INITIAL_ID || \"current\"",
        "chart creation no longer falls back to stale initial id",
    );
    require_text(&handlers, "resolve_sheet_id", "handlers resolve live ids");
    require_text(&handlers, "load_chart_session", "explicit permissions session loader");
    require_text(&handlers, "StatusCode::FORBIDDEN", "forbidden mapped distinctly");
    require_text(&handlers, "StatusCode::NOT_FOUND", "missing workbook mapped distinctly");
    require_text(&handlers, "apply_definition_edit", "chart update preserves bindings");
    require_text(&handlers, "data_changed", "title-only edit skips re-resolution");
}

#[test]
fn sheet_chart_named_ranges_and_live_model() {
    let mut env = Env::new();
    let quoted = parse_range("'Other Sheet'!$A$1:$B$2");
    assert_eq!(
        quoted,
        Some(Range {
            sheet: Some("Other Sheet".to_string()),
            start: Point { row: 0, col: 0 },
            end: Point { row: 1, col: 1 },
        }),
        "quoted sheet name is unquoted and range parsed"
    );
    let other = bind_range(&env, "'Other Sheet'!A1:B2");
    assert_eq!(other.series.len(), 2);
    assert_eq!(other.series[0].data, vec![Some(900.0), Some(800.0)], "named sheet reads Other, not active grid");
    assert_eq!(other.series[1].data, vec![Some(5.0), Some(6.0)], "second named sheet series resolves");
    assert_eq!(other.labels, vec!["1".to_string(), "2".to_string()]);

    let union = bind_range(&env, "'Other Sheet'!A1:A2,'Other Sheet'!B1:B2");
    assert_eq!(union.series.len(), 2, "non-contiguous range yields both series");
    assert_eq!(union.series[0].data, vec![Some(900.0), Some(800.0)]);
    assert_eq!(union.series[1].data, vec![Some(5.0), Some(6.0)]);

    env.set_active(0, 0, -40.0);
    let def = json!({
        "chart_type": "bar",
        "data_range": "A1:A2",
        "datasets": [{ "label": "Sales", "data": [10, 20] }],
        "labels": ["Jan", "Feb"]
    });
    let refreshed = model(&env, &def);
    assert_eq!(refreshed[0].data, vec![Some(-40.0), Some(20.0)], "cached dataset recomputes from changed source cell");
    assert_eq!(refreshed[0].label, "Sales", "series name preserved on refresh");

    let bound = json!({
        "chart_type": "line",
        "data_range": "A1:A2",
        "datasets": [
            { "label": "Sales", "color": "#111111", "data": [-40] },
            { "label": "Cost", "color": "#222222", "data": [5] }
        ],
        "definition": {
            "series": [
                { "name": "Sales", "values_ref": "Active!A1:A2", "categories_ref": "Active!B1:B2", "values": [-40], "categories": ["Jan", "Feb"] },
                { "name": "Cost", "values_ref": "'Other Sheet'!A1:A2", "categories_ref": "Active!B1:B2", "values": [5], "categories": ["Jan", "Feb"] }
            ]
        }
    });
    let from_def = model(&env, &bound);
    assert_eq!(from_def[0].data, vec![Some(-40.0), Some(20.0)], "definition series reads live active values");
    assert_eq!(from_def[1].data, vec![Some(900.0), Some(800.0)], "definition series keeps other-sheet binding");
    let labels: Vec<&str> = from_def.iter().map(|series| series.label.as_str()).collect();
    assert_eq!(labels, vec!["Sales", "Cost"], "definition names preserved");
    let labels_ref = series_range_labels(&env, "Active!B1:B2");
    assert!(labels_ref.is_empty());
}
