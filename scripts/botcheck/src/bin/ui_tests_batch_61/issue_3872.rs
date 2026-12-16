use super::charts_core::{Mount, TranslateMode};
use super::charts_world::ChartsWorld;
use super::support::{require_absent, require_text, suite};

fn open_layer_world() -> Result<ChartsWorld, String> {
    let mut world = ChartsWorld::new(true, TranslateMode::Default);
    world.open_editor(None, 0.0)?;
    Ok(world)
}

#[test]
fn renders_every_panel_and_defaults() -> Result<(), String> {
    let mut world = open_layer_world()?;
    assert_eq!(world.rows_count()?, 4, "header plus three categories");
    assert_eq!(world.header_cells()?, 2, "category plus default series");
    for row in 0..3 {
        assert_eq!(world.body_row_children(row)?, 2, "category row cells");
    }
    assert_eq!(world.sections()?, 5, "five editor panels render");
    assert!(world.has_title_control(), "styling title control rendered");
    assert!(world.has_chart_type_select(), "chart type select rendered");
    assert!(world.has_preview(), "live preview rendered");
    assert_eq!(world.overlay_parent(), Mount::Host, "layer mounts inside host");
    assert!(
        world.footer_has("slides-charts-close")?,
        "footer Close button exists"
    );
    world.click_footer("slides-charts-close")?;
    assert_eq!(world.overlay_parent(), Mount::None, "dialog dismissed");
    Ok(())
}

#[test]
fn adds_series_and_categories_without_losing_values() -> Result<(), String> {
    let mut world = open_layer_world()?;
    let name_id = world.name_input_id(0)?;
    world.fire_input(name_id, "Revenue")?;
    assert_eq!(world.input_value(name_id)?, "Revenue");

    world.click_add_series()?;
    assert_eq!(world.header_cells()?, 3, "new series header cell");
    assert_eq!(world.input_value(world.name_input_id(0)?)?, "Revenue");
    for row in 0..3 {
        assert_eq!(world.body_row_children(row)?, 3, "series value column added");
    }

    world.click_add_category()?;
    assert_eq!(world.rows_count()?, 5, "new category row");
    for row in 0..4 {
        assert_eq!(world.body_row_children(row)?, 3, "both series in new row");
    }
    assert_eq!(world.input_value(world.name_input_id(0)?)?, "Revenue");
    assert_eq!(world.sections()?, 5, "all panels still render");
    world.click_footer("slides-charts-close")?;
    assert_eq!(world.overlay_parent(), Mount::None, "footer Close dismisses");
    Ok(())
}

#[test]
fn footer_escape_and_header_close_restore_toolbar_focus() -> Result<(), String> {
    let mut world = open_layer_world()?;
    world.click_footer("slides-charts-close")?;
    assert_eq!(world.overlay_parent(), Mount::None);
    assert!(world.active_is_trigger(), "footer Close returns focus");
    assert_eq!(world.layer_depth(), 0, "dialog stack empty");

    world.open_editor(None, 0.0)?;
    world.press_escape()?;
    assert_eq!(world.overlay_parent(), Mount::None, "Escape removes overlay");
    assert!(world.active_is_trigger(), "Escape returns focus");
    assert_eq!(world.layer_depth(), 0, "Escape empties stack");

    world.open_editor(None, 0.0)?;
    assert!(world.has_header_close());
    world.click_header_close()?;
    assert_eq!(world.overlay_parent(), Mount::None, "header close removes overlay");
    assert!(world.active_is_trigger(), "header close returns focus");
    Ok(())
}

#[test]
fn fallback_body_mount_and_escape_contract() -> Result<(), String> {
    let mut world = ChartsWorld::new(false, TranslateMode::Default);
    world.open_editor(None, 0.0)?;
    assert_eq!(world.overlay_parent(), Mount::Body, "bare mount on body");
    world.click_footer("slides-charts-close")?;
    assert_eq!(world.overlay_parent(), Mount::None, "fallback close removes overlay");
    assert!(world.active_is_trigger());

    world.open_editor(None, 0.0)?;
    world.press_escape()?;
    assert_eq!(world.overlay_parent(), Mount::None, "fallback Escape removes overlay");
    assert!(world.active_is_trigger());
    Ok(())
}

#[test]
fn slides_charts_grid_source_contracts() -> Result<(), String> {
    let dialog = suite("slides/modules/81_charts_dialog.js")?;
    for needle in [
        "U.associate = function (label, control) {",
        "if (control.parentNode !== label) label.appendChild(control);",
        "label.controlNode = label.control || control;",
        "close.addEventListener(\"click\", function () { api.close(); });",
        "if (typeof options.onBuild === \"function\") options.onBuild(api);",
        "var layer = window.GBSlidesDialogLayer;",
        "var items = focusables(dialog);",
    ] {
        require_text(&dialog, needle, "charts dialog")?;
    }
    require_absent(&dialog, r"\blabel\.control\s*=", "readonly control is not assigned")?;

    let editor = suite("slides/modules/82_charts_editor.js")?;
    for needle in [
        "function dataGrid(working, redraw)",
        "U.section(\"slides-charts-data\", \"Data\")",
        "U.section(\"slides-charts-style\", \"Styling\")",
        "setVar(grid, \"--gbch-template\",",
        "setVar(grid, \"--gbch-cols\",",
        "U.field(\"slides-charts-chart-title\", \"Chart title\", working.title,",
        "\"slides-charts-chart-title-placeholder\", \"Chart title\"",
        "U.select(\"slides-charts-type\", \"Chart type\", E.TYPE_ENTRIES, working.type)",
        "E.compose = function (api, working, existing, holder)",
        "var staging = document.createElement(\"div\");",
        "api.addButton(\"slides-charts-save\", \"Save chart\"",
        "api.addButton(\"slides-charts-close\", \"Close\", function () { api.close(); });",
        "holder.redraw(true);",
        "window.GBSlidesCharts = window.GBSlidesCharts || {}",
    ] {
        require_text(&editor, needle, "charts editor")?;
    }
    require_absent(&editor, r"\bdialog\.close\(\)", "footer close uses returned api handle")?;

    let panels = suite("slides/modules/83_charts_editor_panels.js")?;
    for needle in [
        "function linkPanel(working, redraw, api)",
        "function a11yPanel(working, holder, api)",
        "function previewPanel(working, holder)",
        "var frame = document.createElement(\"div\");",
        "frame.className = \"gbch-preview\";",
        "holder.refreshPreview = render;",
        "E.extraPanels = function (api, working, existing, holder)",
        "U.section(\"slides-charts-link\", \"Sheet data link\")",
        "U.section(\"slides-charts-a11y\", \"Accessibility\")",
        "U.section(\"slides-charts-preview\", \"Live preview\")",
    ] {
        require_text(&panels, needle, "charts editor panels")?;
    }

    let layer = suite("slides/modules/04d_dialog_layer.js")?;
    for needle in [
        "var HOST_ID = \"slides-modal-container\";",
        "var APP_ID = \"slides-app\";",
        "host.appendChild(overlay);",
        "function closeEntry(entry, reason, restore)",
        "if (typeof event.stopImmediatePropagation === \"function\") event.stopImmediatePropagation();",
        "GBSlidesDialogLayer = {",
        "depth: function () { return stack.length; },",
    ] {
        require_text(&layer, needle, "slides dialog layer")?;
    }
    Ok(())
}
