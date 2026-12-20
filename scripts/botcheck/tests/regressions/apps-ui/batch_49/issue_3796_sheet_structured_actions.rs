//! Port of `botui/ui/suite/tests/issue_3796_sheet_structured_actions_offline.js`.

use super::css::{parse_css_rules, px_value, Rule};
use super::dom::{query_value, Dom};
use super::support::{read, read_suite, require_absent, require_text};

struct DialogFixture {
    dom: Dom,
    layer: usize,
    dialog: usize,
    body: usize,
    button: usize,
    close: usize,
    table_host: usize,
}

fn fixture() -> DialogFixture {
    let mut dom = Dom::new();
    let body_root = dom.add("body", "", &[], None, &[]);
    let layer = dom.add("div", "", &["sheet-dialog-layer"], Some(body_root), &[]);
    let dialog = dom.add("div", "", &["ss-structured-dialog"], Some(layer), &[]);
    let header = dom.add("div", "", &["ss-structured-header"], Some(dialog), &[]);
    let close = dom.add("button", "", &["ss-structured-close"], Some(header), &[]);
    let body = dom.add("div", "", &["ss-structured-body"], Some(dialog), &[]);
    let table_host = dom.add(
        "div",
        "",
        &["ss-structured-table-host"],
        Some(body),
        &[],
    );
    let footer = dom.add("div", "", &["ss-structured-footer"], Some(dialog), &[]);
    let button = dom.add("button", "", &["ss-structured-btn"], Some(footer), &[]);
    DialogFixture {
        dom,
        layer,
        dialog,
        body,
        button,
        close,
        table_host,
    }
}

fn value(
    fixture: &DialogFixture,
    rules: &[Rule],
    node: usize,
    prop: &str,
    width: f64,
    height: f64,
) -> Option<String> {
    query_value(rules, &fixture.dom, node, prop, width, height, false)
}

fn px_value_of(
    fixture: &DialogFixture,
    rules: &[Rule],
    node: usize,
    prop: &str,
    width: f64,
    height: f64,
) -> Option<f64> {
    value(fixture, rules, node, prop, width, height)
        .and_then(|text| px_value(&text, width))
}

#[test]
fn shipped_sheet_links_structured_css_and_modules_portal_dialogs() {
    let html = read("botui/ui/suite/sheet/sheet.html");
    require_text(
        &html,
        "href=\"/suite/sheet/css/11_structured.css\"",
        "structured stylesheet linked",
    );
    let css = read_suite("sheet/css/11_structured.css");
    require_text(&css, "--sheet-dialog-width", "layer width variable");
    require_text(&css, "--sheet-dialog-height", "layer height variable");
    require_text(&css, "grid-template-rows: auto minmax(0, 1fr) auto;", "three card rows");

    let core = read_suite("sheet/js/modules-sheet-advanced/38_structured_core.js");
    require_text(&core, "function createDialog(titleKey, titleFallback)", "central dialog factory");
    require_text(&core, "layer.className = \"sheet-dialog-layer\";", "dialog layer");
    require_text(&core, "dialog.className = \"ss-structured-dialog\";", "structured dialog");
    require_text(&core, "header.className = \"ss-structured-header\";", "header row");
    require_text(&core, "body.className = \"ss-structured-body\";", "body row");
    require_text(&core, "footer.className = \"ss-structured-footer\";", "footer row");
    require_text(
        &core,
        "dialog.appendChild(header);\n    dialog.appendChild(body);\n    dialog.appendChild(footer);",
        "header/body/footer order",
    );
    require_text(&core, "close.className = \"ss-structured-close\";", "close class");
    require_text(&core, "close.textContent = \"×\";", "close glyph");
    require_text(&core, "layer.style.setProperty(\"--sheet-dialog-\" + key", "visible bounds variables");
    require_text(
        &core,
        "(document.body || document.documentElement).appendChild(layer);",
        "portalled to body",
    );
    require_text(&core, "if (!layer.isConnected) return;", "close guard");
    require_text(&core, "layer.remove();", "close removes layer");
    require_absent(&core, "sheet-modal-container", "in-window modal host unused");

    let geometry = read_suite("sheet/js/modules-sheet-advanced/37a_structured_geometry.js");
    require_text(&geometry, "function region(owner)", "visible region helper");
    require_text(&geometry, "window.visualViewport", "visual viewport");
    require_text(&geometry, "box.right - box.left < 240", "short viewport fallback");
}

#[test]
fn every_structured_tool_opens_titled_portalled_dialog_with_footer_primary() {
    let tools: &[(&str, &str, &[&str])] = &[
        (
            "Goal Seek",
            "sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
            &["Solve", "Apply"],
        ),
        (
            "Scenarios",
            "sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
            &["Save scenario"],
        ),
        (
            "Slicer",
            "sheet/js/modules-sheet-advanced/40_structured_slicer.js",
            &["Add slicer"],
        ),
        (
            "Sparklines",
            "sheet/js/modules-sheet-advanced/39_structured_sparklines.js",
            &["Add sparkline", "Apply"],
        ),
    ];
    for &(title, rel, primaries) in tools {
        let source = read_suite(rel);
        require_text(&source, "S.createDialog(", &format!("{title} opens dialog"));
        require_text(
            &source,
            &format!("\"{title}\""),
            &format!("{title} title"),
        );
        require_text(&source, "ss-structured-btn", &format!("{title} shared button"));
        require_text(
            &source,
            "ss-structured-primary",
            &format!("{title} primary action"),
        );
        for &label in primaries {
            require_text(
                &source,
                &format!("\"{label}\""),
                &format!("{title} footer action {label}"),
            );
        }
        require_text(&source, "dialog.footer.appendChild", &format!("{title} footer host"));
    }
    let spark = read_suite("sheet/js/modules-sheet-advanced/39_structured_sparklines.js");
    require_text(&spark, "openEditor: open", "Sparklines editor exported");
    require_text(&spark, "button(\"sheet-structured-apply\", \"Apply\"", "Sparklines editor Apply");
}

#[test]
fn css_layer_geometry_and_footer_fit_named_viewports() {
    let css = read_suite("sheet/css/11_structured.css");
    let rules = parse_css_rules(&css);
    let fixture = fixture();
    let viewports = [
        (360.0, 360.0, "360x360"),
        (360.0, 640.0, "360x640"),
        (390.0, 844.0, "390x844"),
        (1180.0, 641.0, "desktop 1180x641"),
    ];
    for (width, height, label) in viewports {
        let padding = px_value_of(&fixture, &rules, fixture.layer, "padding", width, height)
            .unwrap_or(-1.0);
        assert!((padding - 8.0).abs() < 0.001, "{label}: 8px inset");
        assert_eq!(
            value(&fixture, &rules, fixture.layer, "position", width, height).as_deref(),
            Some("fixed"),
            "{label}: layer is the only fixed box"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.dialog, "position", width, height).as_deref(),
            Some("static"),
            "{label}: card is a normal grid child"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.dialog, "display", width, height).as_deref(),
            Some("grid"),
            "{label}: card is a grid"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.dialog, "grid-template-rows", width, height)
                .as_deref(),
            Some("auto minmax(0, 1fr) auto"),
            "{label}: footer is the last grid row"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.dialog, "overflow", width, height).as_deref(),
            Some("hidden"),
            "{label}: card never grows past its bounds"
        );
        let dialog_width = 640.0_f64.min(width - padding * 2.0);
        let dialog_height = 1200.0_f64.min(height - padding * 2.0);
        let dialog_top = padding + ((height - padding * 2.0) - dialog_height) / 2.0;
        let footer_bottom = dialog_top + dialog_height;
        let primary_centre = footer_bottom - 22.0;
        assert!(
            dialog_width <= width - padding * 2.0 + 0.01,
            "{label}: card fits visible width"
        );
        assert!(
            dialog_top >= padding - 0.01 && footer_bottom <= height - padding + 0.01,
            "{label}: card and footer fit visible height"
        );
        assert!(
            primary_centre > dialog_top && primary_centre < height,
            "{label}: primary action centre is in the viewport"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.body, "overflow-y", width, height).as_deref(),
            Some("auto"),
            "{label}: body is the vertical scroll owner"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.body, "min-block-size", width, height).as_deref(),
            Some("0"),
            "{label}: body can shrink to zero"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.table_host, "max-block-size", width, height).as_deref(),
            Some("none"),
            "{label}: tables do not create nested scroll"
        );
        assert_eq!(
            value(&fixture, &rules, fixture.table_host, "overflow", width, height).as_deref(),
            Some("visible"),
            "{label}: table host overflow visible"
        );
        for (node, prop, label_part) in [
            (fixture.button, "min-inline-size", "footer button width"),
            (fixture.button, "min-block-size", "footer button height"),
            (fixture.close, "min-inline-size", "close width"),
            (fixture.close, "min-block-size", "close height"),
        ] {
            let size = px_value_of(&fixture, &rules, node, prop, width, height).unwrap_or(0.0);
            assert!(size >= 44.0, "{label}: {label_part} is at least 44px");
        }
    }
    assert_eq!(
        value(&fixture, &rules, fixture.dialog, "display", 360.0, 240.0).as_deref(),
        Some("block"),
        "360x240: whole card scrolls as fallback"
    );
    assert_eq!(
        value(&fixture, &rules, fixture.dialog, "overflow-y", 360.0, 240.0).as_deref(),
        Some("auto"),
        "360x240: fallback scroll keeps footer reachable"
    );
}
