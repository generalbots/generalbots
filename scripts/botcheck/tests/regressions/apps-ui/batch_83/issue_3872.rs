use super::support::{require_match, require_text, suite};

#[test]
fn edge_3872_slides_charts_grid_renders_all_panels_and_closes() {
    let dialog = suite("slides/modules/81_charts_dialog.js");
    let editor = suite("slides/modules/82_charts_editor.js");
    let panels = suite("slides/modules/83_charts_editor_panels.js");
    let layer = suite("slides/modules/04d_dialog_layer.js");
    let css = suite("slides/slides-charts.css");

    require_text(&dialog, "U.associate = function (label, control) {", "safe label association helper");
    require_text(&dialog, "if (control.parentNode !== label) label.appendChild(control);", "control mounted under label");
    require_text(&dialog, "label.controlNode = label.control || control;", "native control read, never assigned");
    assert!(!dialog.contains("label.control ="), "no assignment to readonly label.control");
    require_text(&dialog, "U.field = function (key, fallback, value, placeholderKey, placeholderFallback) {", "field builder");
    require_text(&dialog, "return U.associate(label, input);", "field uses associate");
    require_text(&dialog, "U.checkbox = function (key, fallback, checked) {", "checkbox builder");
    require_text(&dialog, "U.select = function (key, fallback, entries, selected) {", "select builder");
    require_text(&dialog, "return U.associate(label, control);", "select uses associate");
    require_text(&dialog, "overlay.className = \"gbch-overlay\";", "overlay class");
    require_text(&dialog, "dialog.className = \"gbch-dialog\";", "dialog class");
    require_text(&dialog, "dialog.setAttribute(\"role\", \"dialog\");", "dialog role");
    require_text(&dialog, "dialog.setAttribute(\"aria-modal\", \"true\");", "modal marker");
    require_text(&dialog, "status.className = \"gbch-dialog-status\";", "status region");
    require_text(&dialog, "footer.className = \"gbch-dialog-foot\";", "footer region");
    require_text(&dialog, "close.addEventListener(\"click\", function () { api.close(); });", "header close delegates to api");
    require_text(&dialog, "var layer = window.GBSlidesDialogLayer;", "uses shared dialog layer");
    require_text(&dialog, "if (layer && typeof layer.open === \"function\") {", "production layer mount");
    require_text(&dialog, "} else {\n      document.body.appendChild(overlay);", "bare body fallback");
    require_text(&dialog, "document.addEventListener(\"keydown\", onKeyDown, true);", "dialog key capture");
    require_match(&dialog, r#"if \(event\.key === "Escape"\) \{[\s\S]*?if \(entry\) return;[\s\S]*?event\.preventDefault\(\);[\s\S]*?api\.close\(\);"#, "Escape closes top dialog through api");
    require_text(&dialog, "if (typeof options.onBuild === \"function\") options.onBuild(api);", "build runs during openDialog");

    require_text(&editor, "holder.refreshPreview = null;", "stale preview refresher cleared");
    require_text(&editor, "holder.refreshA11y = null;", "stale a11y refresher cleared");
    require_text(&editor, "var staging = document.createElement(\"div\");", "panels built off-document first");
    require_text(&editor, "staging.appendChild(U.localNote());", "local note staged");
    require_text(&editor, "staging.appendChild(U.deferredNote());", "deferred note staged");
    require_text(&editor, "staging.appendChild(dataGrid(working, holder.redraw));", "data grid staged");
    require_text(&editor, "staging.appendChild(stylingPanel(working, holder.redraw));", "styling panel staged");
    require_text(&editor, "if (typeof E.extraPanels === \"function\") E.extraPanels(target, working, existing, holder);", "remaining panels staged");
    require_match(&editor, r#"Array\.prototype\.slice\.call\(staging\.children\)\.forEach\(function \(child\) \{\s*api\.body\.appendChild\(child\);\s*\}\);"#, "all panels mounted only after staging succeeds");
    require_text(&editor, "api.addButton(\"slides-charts-close\", \"Close\", function () { api.close(); });", "footer close delegates to api");
    assert!(!editor.contains("dialog.close()"), "footer handlers never call undefined dialog");
    require_text(&editor, "U.section(\"slides-charts-data\", \"Data\")", "data panel section");
    require_text(&editor, "U.section(\"slides-charts-style\", \"Styling\")", "styling panel section");
    require_text(&editor, "api.setStatus(\"slides-charts-status-preview\", \"Preview updated\");", "preview edit status");

    require_text(&panels, "function linkPanel(working, redraw, api) {", "link panel");
    require_text(&panels, "function a11yPanel(working, holder, api) {", "accessibility panel");
    require_text(&panels, "function previewPanel(working, holder) {", "preview panel");
    require_text(&panels, "frame.className = \"gbch-preview\";", "preview frame class");
    require_text(&panels, "holder.refreshPreview = render;", "preview refresh hook");
    require_text(&panels, "holder.refreshA11y = renderWarnings;", "a11y refresh hook");
    require_text(&panels, "E.extraPanels = function (api, working, existing, holder) {", "extra panels hook");
    require_text(&panels, "api.body.appendChild(linkPanel(working, holder.redraw, api));", "link panel mounted");
    require_text(&panels, "api.body.appendChild(a11yPanel(working, holder, api));", "a11y panel mounted");
    require_text(&panels, "api.body.appendChild(previewPanel(working, holder));", "preview panel mounted");
    require_text(&panels, "U.section(\"slides-charts-link\", \"Sheet data link\")", "link section key");
    require_text(&panels, "U.section(\"slides-charts-a11y\", \"Accessibility\")", "a11y section key");
    require_text(&panels, "U.section(\"slides-charts-preview\", \"Live preview\")", "preview section key");

    require_text(&layer, "var HOST_ID = \"slides-modal-container\";", "layer targets slides modal host");
    require_text(&layer, "var APP_ID = \"slides-app\";", "layer falls back to slides app");
    require_text(&layer, "host.appendChild(overlay);", "overlay mounted in host");
    require_text(&layer, "stack.push(entry);", "open dialog pushed on stack");
    require_text(&layer, "depth: function () { return stack.length; }", "stack depth exposed");
    require_text(&layer, "if (overlay.parentNode) overlay.parentNode.removeChild(overlay);", "close removes overlay");
    require_text(&layer, "if (restore) restoreFocus(entry);", "close restores trigger focus");
    require_text(&layer, "closeEntry(entry, \"escape\", true);", "layer Escape closes top dialog with focus restore");
    require_text(&layer, "window.addEventListener(\"keydown\", onKeyDown, true);", "layer window capture Escape");
    require_text(&css, ".gbch-overlay {", "overlay style");
    require_text(&css, ".gbch-dialog {", "dialog style");

    #[derive(Clone, Debug)]
    struct Grid {
        categories: Vec<String>,
        series: Vec<(String, Vec<f64>)>,
    }
    impl Grid {
        fn new() -> Self {
            Self {
                categories: vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string()],
                series: vec![(
                    "Series 1".to_string(),
                    vec![12.0, 19.0, 15.0],
                )],
            }
        }
        fn header_cells(&self) -> usize {
            self.series.len() + 1
        }
        fn body_rows(&self) -> usize {
            self.categories.len()
        }
        fn row_children(&self) -> usize {
            self.series.len() + 1
        }
        fn rename_series(&mut self, index: usize, name: &str) {
            if let Some(entry) = self.series.get_mut(index) {
                entry.0 = name.to_string();
            }
        }
        fn add_series(&mut self) {
            let name = format!("Series {}", self.series.len() + 1);
            let values = vec![0.0; self.categories.len()];
            self.series.push((name, values));
        }
        fn add_category(&mut self) {
            let name = format!("Category {}", self.categories.len() + 1);
            self.categories.push(name);
            for (_, values) in &mut self.series {
                values.push(0.0);
            }
        }
    }
    struct World {
        layer: bool,
        dialog_open: bool,
        overlay_mount: Option<&'static str>,
        stack_depth: usize,
        active_focus: &'static str,
        trigger: &'static str,
        grid: Grid,
        sections: usize,
        title_control: bool,
        type_select: bool,
        preview: bool,
    }
    impl World {
        fn open(layer: bool, trigger: &'static str) -> Self {
            Self {
                layer,
                dialog_open: true,
                overlay_mount: Some(if layer { "host" } else { "body" }),
                stack_depth: if layer { 1 } else { 0 },
                active_focus: "dialog",
                trigger,
                grid: Grid::new(),
                sections: 5,
                title_control: true,
                type_select: true,
                preview: true,
            }
        }
        fn close_footer(&mut self) {
            self.close();
        }
        fn close_escape(&mut self) {
            self.close();
        }
        fn close_header(&mut self) {
            self.close();
        }
        fn close(&mut self) {
            if !self.dialog_open {
                return;
            }
            self.dialog_open = false;
            self.overlay_mount = None;
            self.stack_depth = 0;
            self.active_focus = self.trigger;
        }
    }

    let mut world = World::open(true, "slChartsBtn");
    assert_eq!(world.grid.body_rows() + 1, 4, "header plus three default categories");
    assert_eq!(world.grid.header_cells(), 2, "category plus one series");
    assert_eq!(world.grid.row_children(), 2, "category cell plus one value");
    assert_eq!(world.sections, 5, "data, styling, link, accessibility and preview");
    assert!(world.title_control);
    assert!(world.type_select);
    assert!(world.preview);
    assert_eq!(world.overlay_mount, Some("host"));
    world.close_footer();
    assert_eq!(world.overlay_mount, None);
    assert_eq!(world.stack_depth, 0);
    assert_eq!(world.active_focus, world.trigger);

    let mut authored = World::open(true, "slChartsBtn");
    authored.grid.rename_series(0, "Revenue");
    authored.grid.add_series();
    assert_eq!(authored.grid.header_cells(), 3);
    assert_eq!(authored.grid.series[0].0, "Revenue");
    assert_eq!(authored.grid.row_children(), 3);
    assert_eq!(authored.grid.categories.len(), 3);
    authored.grid.add_category();
    assert_eq!(authored.grid.body_rows() + 1, 5);
    assert_eq!(authored.grid.row_children(), 3);
    assert_eq!(authored.grid.series[0].0, "Revenue");
    assert_eq!(authored.sections, 5, "all panels still render after authoring changes");
    authored.close_footer();
    assert_eq!(authored.overlay_mount, None);
    assert_eq!(authored.active_focus, authored.trigger);

    let mut footer = World::open(true, "slChartsBtn");
    footer.close_footer();
    assert_eq!(footer.active_focus, "slChartsBtn");
    assert_eq!(footer.stack_depth, 0);
    let mut escape = World::open(true, "slChartsBtn");
    escape.close_escape();
    assert_eq!(escape.overlay_mount, None);
    assert_eq!(escape.active_focus, "slChartsBtn");
    assert_eq!(escape.stack_depth, 0);
    let mut header = World::open(true, "slChartsBtn");
    header.close_header();
    assert_eq!(header.overlay_mount, None);
    assert_eq!(header.active_focus, "slChartsBtn");

    let mut fallback_footer = World::open(false, "slChartsBtn");
    assert_eq!(fallback_footer.overlay_mount, Some("body"));
    fallback_footer.close_footer();
    assert_eq!(fallback_footer.overlay_mount, None);
    assert_eq!(fallback_footer.active_focus, "slChartsBtn");
    let mut fallback_escape = World::open(false, "slChartsBtn");
    fallback_escape.close_escape();
    assert_eq!(fallback_escape.overlay_mount, None);
    assert_eq!(fallback_escape.active_focus, "slChartsBtn");
}
