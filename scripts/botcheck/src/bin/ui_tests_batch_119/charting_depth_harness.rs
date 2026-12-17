use super::support::{module, require_text, suite, CHART_ORDER};

fn translate(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = match fallback {
        Some(value) => value.to_string(),
        None => key.to_string(),
    };
    for (name, value) in params {
        let token = format!("{{{name}}}");
        text = text.replace(&token, value);
    }
    text
}

#[test]
fn charting_depth_harness_declares_fixed_clock_random_and_module_order() {
    let source = suite("tests/webtest-sheet-charting-depth/00_harness.js");
    require_text(&source, "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);", "fixed clock");
    require_text(&source, "var FIXED_RANDOM = 0.42;", "fixed random");
    for file in CHART_ORDER {
        require_text(&source, &format!("\"{file}\""), &format!("ORDER contains {file}"));
        let text = module(file);
        assert!(!text.trim().is_empty(), "{file} is a shipped module");
    }
    let first = source.find("\"31_charting_data.js\"").unwrap_or(usize::MAX);
    let last = source.find("\"36_charting_render.js\"").unwrap_or(0);
    assert!(first < last, "ORDER loads data before render");
}

#[test]
fn charting_depth_harness_sandbox_stubs_and_exports_are_present() {
    let source = suite("tests/webtest-sheet-charting-depth/00_harness.js");
    for needle in [
        "vm.createContext(sandbox)",
        "Date.now = function ()",
        "Math.random = function ()",
        "SheetCore",
        "SheetI18n",
        "localStorage",
        "sessionStorage",
        "setTimeout",
        "function ctxFor(def, width, height)",
        "function mapFor(ctx)",
        "function seriesDef(series, labels, options, analysis)",
        "process.exitCode = FAIL > 0 ? 1 : 0",
    ] {
        require_text(&source, needle, &format!("harness carries {needle}"));
    }
    require_text(&source, "scheduled: scheduled", "scheduled timer spy exposed");
    require_text(&source, "handlers: handlers", "document handler registry exposed");
    require_text(&source, "bodyHandlers: bodyHandlers", "body handler registry exposed");
}

#[test]
fn charting_depth_harness_translate_uses_fallback_and_named_params() {
    assert_eq!(translate("sheet-key", Some("Total"), &[]), "Total");
    assert_eq!(translate("sheet-key", None, &[]), "sheet-key");
    assert_eq!(
        translate(
            "sheet-charting-alt",
            Some("{title}: {type} chart with {count} values{source}."),
            &[
                ("title", "Board variance"),
                ("type", "waterfall"),
                ("count", "3"),
                ("source", " from A1:B4"),
            ],
        ),
        "Board variance: waterfall chart with 3 values from A1:B4."
    );
}

#[test]
fn charting_depth_harness_seeds_eight_shipped_modules() {
    let source = suite("tests/webtest-sheet-charting-depth/00_harness.js");
    for file in CHART_ORDER {
        let text = module(file);
        let marker = match *file {
            "31_charting_data.js" => "window.SheetChartingData",
            "32_charting_palette.js" => "window.SheetChartingPalette",
            "33_charting_svg.js" => "window.SheetChartingSvg",
            "34a_charting_types_cartesian.js" => "window.SheetChartingTypes",
            "34b_charting_types_hierarchy.js" | "34c_charting_types_variants.js" => "registry.",
            "35_charting_overlays.js" => "window.SheetChartingOverlays",
            _ => "window.SheetCharting",
        };
        require_text(&text, marker, &format!("{file} exports/registers {marker}"));
        require_text(&source, &format!("\"{file}\""), &format!("harness ORDER names {file}"));
    }
}
