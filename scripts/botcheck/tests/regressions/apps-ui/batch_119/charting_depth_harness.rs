//! Product charting module guards extracted from the retired harness port.

use super::support::{module, require_text, CHART_ORDER};

#[test]
fn charting_depth_harness_shipped_modules_exist() {
    for file in CHART_ORDER {
        let text = module(file);
        assert!(!text.trim().is_empty(), "{file} is a shipped module");
    }
}

#[test]
fn charting_depth_harness_seeds_eight_shipped_modules() {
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
    }
}
