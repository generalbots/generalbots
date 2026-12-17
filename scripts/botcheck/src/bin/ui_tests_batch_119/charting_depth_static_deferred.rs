use super::charting_model::{numbers, stats};
use super::charting_overlay_model::{callouts_with_percent, overlay_apply};
use super::support::{forbid_match, module, require_match, require_text, CHART_ORDER};
use serde_json::json;

#[test]
fn charting_depth_static_modules_declare_local_only_for_xlsx() {
    let source = module("36_charting_render.js");
    require_match(&source, r"no XLSX chart-part round trip", "local-only disclaimer");
    require_match(&source, r"def\.localOnly = true", "addLocal marks charts local-only");
    require_match(&source, r"sheet-charting-local-only", "local-only badge key");
}

#[test]
fn charting_depth_static_no_native_xlsx_chart_xml() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"c:chart|xl/charts|chartSpace|chartPart|drawing\.xml|workbook\.xml",
            &format!("{file} contains native chart XML handling"),
        );
    }
}

#[test]
fn charting_depth_static_no_server_or_storage_persistence() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"fetch\(|XMLHttpRequest|/api/sheet/chart|localStorage\.setItem",
            &format!("{file} contains a server/storage write path"),
        );
    }
}

#[test]
fn charting_depth_static_alt_text_and_data_table_fallback_ship_locally() {
    let svg_source = module("33_charting_svg.js");
    let render_source = module("36_charting_render.js");
    require_match(&svg_source, r#"role="img""#, "SVG root accessible");
    require_match(&svg_source, r"aria-label=", "SVG root labelled");
    require_match(&render_source, r"sheet-charting-alt", "alt key present");
    require_match(&render_source, r"sheet-charting-data-table", "data-table key present");
    require_match(&render_source, r#"createElement\("table"\)"#, "data table built");
}

#[test]
fn charting_depth_static_named_ranges_and_table_columns_are_deferred() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"definedName|defined_names|namedRange|tableColumn",
            &format!("{file} resolves a server named range or table column"),
        );
    }
    require_match(
        &module("31_charting_data.js"),
        r"function bindRange\(text, options\)",
        "local range binder present",
    );
}

#[test]
fn charting_depth_static_templates_and_board_styling_are_deferred() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"applyTemplate|chartTemplate|boardChart",
            &format!("{file} applies a chart template"),
        );
    }
    require_text(&module("32_charting_palette.js"), "const CVD = [", "colour-blind palette");
}

#[test]
fn charting_depth_static_number_date_axis_formats_are_deferred() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"numFmt|axisFormat|dateAxis|tickFormat",
            &format!("{file} implements an axis number/date format"),
        );
    }
}

#[test]
fn charting_depth_static_vector_pdf_dpi_png_and_print_parity_are_deferred() {
    for file in CHART_ORDER {
        forbid_match(
            &module(file),
            r"toDataURL|jsPDF|dpi\s*=|page-for-page|printParity",
            &format!("{file} implements vector/raster export or print parity"),
        );
    }
}

#[test]
fn charting_depth_runtime_null_points_stay_gaps_excluded_from_stats_and_error_bars() {
    let data = [Some(10.0), None, Some(30.0)];
    let preserved = numbers(&data);
    assert_eq!(preserved, vec![Some(10.0), None, Some(30.0)], "null preserved as gap");
    let summary = stats(&data);
    assert_eq!(summary.count, 2);
    assert!((summary.mean - 20.0).abs() < 1e-9);
    assert!((summary.min - 10.0).abs() < 1e-9);
    assert!((summary.max - 30.0).abs() < 1e-9);
    assert!((summary.sd - 10.0).abs() < 1e-9, "null must not inflate sd");
    let def = json!({"analysis":{"errorBars":true},"options":{}});
    let result = overlay_apply(&def, &data);
    assert_eq!(result.lines, 6, "only two real points get error bars");
    let source = module("31_charting_data.js");
    require_match(
        &source,
        r"numbers\(values\)\.filter\(function \(value\) \{ return value != null; \}\)",
        "stats drops gaps",
    );
    require_match(
        &module("35_charting_overlays.js"),
        r"if \(value == null\) return;",
        "error bars skip null points",
    );
}

#[test]
fn charting_depth_runtime_known_bug_zero_target_suppresses_variance_callouts() {
    let data = [Some(-5.0), Some(5.0)];
    let def = json!({
        "analysis":{"variance":true,"referenceLines":[{"value":0}]},
        "options":{}
    });
    let result = overlay_apply(&def, &data);
    assert_eq!(callouts_with_percent(&result), 0, "zero target suppresses callouts");
    assert!(result.texts.iter().any(|text| text.as_str() == "0"), "reference line still renders");
    require_match(
        &module("35_charting_overlays.js"),
        r"!Number\.isFinite\(target\)\s*\|\|\s*!target",
        "falsy zero target defect remains documented",
    );
}
