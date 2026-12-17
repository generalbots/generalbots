use super::support::{block_at, declaration, matches, px, suite};

fn block(source: &str, selector: &str) -> String {
    block_at(source, selector).unwrap_or_default()
}

fn assert_re(text: &str, pattern: &str, label: &str) {
    assert!(
        matches(text, pattern),
        "{label}: missing /{pattern}/ in {text:?}"
    );
}

#[test]
fn narrow_css_pins_44px_targets_drawer_sheet_menu_and_desktop_stays() {
    let layout_css = suite("project/project-layout-project.css");
    let timeline_css = suite("project/project-views-timeline.css");
    let mobile_css = suite("project/project-mobile.css");
    let mobile = block(&mobile_css, "@media (max-width: 768px)");

    let bar = block(&mobile, ".project-mobile-bar {");
    let bar_icon = block(&mobile, ".project-mobile-bar .btn-icon {");
    let drawer = block(&mobile, ".project-sidebar {");
    let sheet = block(&mobile, ".details-panel {");
    let sheet_closed = block(&mobile, ".details-panel.collapsed {");
    let panel_toggle = block(&mobile, ".details-panel .panel-toggle {");
    let menu = block(&mobile, ".project-more-menu {");
    let menu_item = block(&mobile, ".project-more-menu button {");
    let list_item = block(&mobile, ".project-list-item {");
    let actions = block(&mobile, ".project-actions {");
    let picker = block(&mobile, ".project-view-picker {");
    let picker_select = block(&mobile, ".project-view-picker select {");
    let header = block(&mobile, ".project-header {");

    assert_re(&bar, r"display\s*:\s*flex", "mobile bar is flex row");
    assert_re(
        &block(&mobile, ".project-more-wrap {"),
        r"display\s*:\s*flex",
        "More control is laid out",
    );
    assert!(
        matches(&bar_icon, r"min-width\s*:\s*44px")
            && matches(&bar_icon, r"min-height\s*:\s*44px"),
        "mobile-bar toggles are 44x44 targets"
    );
    assert!(
        px(&declaration(&menu_item, "min-height")).unwrap_or(0.0) >= 44.0,
        "More menu items are 44px targets"
    );
    assert!(
        px(&declaration(&list_item, "min-height")).unwrap_or(0.0) >= 44.0,
        "project rows are 44px targets"
    );
    assert!(
        px(&declaration(
            &block(&mobile, ".task-list-table tbody td {"),
            "height"
        ))
        .unwrap_or(0.0)
            >= 44.0,
        "list task cells pin row to 44px"
    );
    assert!(
        px(&declaration(&panel_toggle, "min-height")).unwrap_or(0.0) >= 44.0
            && px(&declaration(&panel_toggle, "min-width")).unwrap_or(0.0) >= 44.0,
        "sheet close control is 44x44"
    );
    assert!(
        px(&declaration(&picker_select, "min-height")).unwrap_or(0.0) >= 44.0,
        "view picker is 44px target"
    );
    assert_re(&actions, r"flex-wrap\s*:\s*wrap", "header actions wrap");
    assert_re(&picker, r"flex\s*:\s*1\s+1\s+100%", "view picker takes own row");
    assert_re(
        &block(&mobile, ".view-toggle {"),
        r"display\s*:\s*none",
        "desktop segmented toggle hidden on phones",
    );
    assert_re(
        &block(&mobile, "#project-import-btn,\n    #project-export-btn {"),
        r"display\s*:\s*none",
        "desktop Open/Export hidden on phones only",
    );
    assert_re(&header, r"flex-direction\s*:\s*column", "phone header stacks");

    let drawer_width = declaration(&drawer, "width");
    let drawer_re = ::regex::Regex::new(r"min\(\s*(\d+)px\s*,\s*(\d+)vw\s*\)")
        .unwrap_or_else(|error| { assert!(false, "bad regex: {error}"); loop {} });
    let captures = drawer_re
        .captures(&drawer_width)
        .unwrap_or_else(|| { assert!(false, "drawer width is min(fixed, viewport ratio): {drawer_width}"); loop {} });
    let fixed = captures
        .get(1)
        .and_then(|value| value.as_str().parse::<f64>().ok())
        .unwrap_or(0.0);
    let ratio = captures
        .get(2)
        .and_then(|value| value.as_str().parse::<f64>().ok())
        .unwrap_or(0.0)
        / 100.0;
    assert!(
        matches(&drawer, r"position\s*:\s*absolute")
            && drawer.contains("translateX(-100%)"),
        "closed drawer parked off-canvas"
    );
    assert_re(
        &block(&mobile, ".project-sidebar.open {"),
        r"transform\s*:\s*translateX\(0\)",
        "tapping picker slides drawer in",
    );

    assert!(
        matches(&sheet, r"position\s*:\s*fixed")
            && matches(&sheet, r"left\s*:\s*0")
            && matches(&sheet, r"right\s*:\s*0"),
        "details panel is full-width fixed sheet"
    );
    assert_re(&sheet, r"min-width\s*:\s*0", "sheet drops desktop 260px minimum");
    assert_re(
        &sheet,
        r"max-height\s*:\s*min\(\s*78vh\s*,\s*560px\s*\)",
        "sheet height capped to phone area",
    );
    assert!(
        matches(&sheet_closed, r"visibility\s*:\s*hidden")
            && matches(&sheet_closed, r"pointer-events\s*:\s*none"),
        "collapsed sheet not hit-testable"
    );
    assert_re(
        &block(&mobile, ".details-panel .panel-content {"),
        r"overflow-y\s*:\s*auto",
        "sheet content owns vertical scroll",
    );
    assert!(
        px(&declaration(
            &block(&mobile, ".details-panel .form-input,"),
            "min-height"
        ))
        .unwrap_or(0.0)
            >= 44.0,
        "dependency selects/inputs are 44px targets"
    );
    assert!(
        px(&declaration(
            &block(&mobile, ".gantt-table-row .row-comment-btn,"),
            "min-height"
        ))
        .unwrap_or(0.0)
            >= 44.0,
        "row comment/remove controls are 44px targets"
    );

    for width in [360.0_f64, 390.0] {
        let open_width = fixed.min(width * ratio);
        assert!(
            open_width > 0.0 && open_width <= width - 44.0,
            "at {width}px open drawer leaves room for 44px toggle"
        );
        let menu_width = px(&declaration(&menu, "min-width")).unwrap_or(0.0);
        assert!(
            menu_width >= 160.0 && menu_width <= width - 24.0,
            "at {width}px More menu fits viewport ({menu_width})"
        );
        assert!(
            menu_width + 12.0 <= width,
            "at {width}px menu right edge stays on-screen"
        );
    }

    assert_re(
        &block(&layout_css, ".project-sidebar {"),
        r"width\s*:\s*260px",
        "desktop keeps 260px sidebar",
    );
    assert_re(
        &block(&timeline_css, ".details-panel {"),
        r"width\s*:\s*320px",
        "desktop keeps 320px details column",
    );
    assert!(
        !matches(
            &block(&layout_css, ".project-actions {"),
            r"flex-wrap\s*:\s*wrap"
        ),
        "desktop header actions stay one row"
    );
    assert_re(
        &block(&layout_css, ".view-toggle {"),
        r"display\s*:\s*flex",
        "desktop keeps segmented view toggle",
    );
}
