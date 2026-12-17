use super::support::{file_exists, require_text, suite};

const MODULES: [&str; 5] = [
    "botui/ui/suite/js/preview-window/01_render.js",
    "botui/ui/suite/js/preview-window/02_files.js",
    "botui/ui/suite/js/preview-window/03_media.js",
    "botui/ui/suite/js/preview-window/04_recent.js",
    "botui/ui/suite/js/preview-window/99_open.js",
];

#[test]
fn preview_modules_exist() {
    for rel in MODULES {
        assert!(file_exists(rel), "preview module missing: {rel}");
    }
}

#[test]
fn preview_recent_module_uses_shipped_panel_ids() {
    let recent = suite("js/preview-window/04_recent.js");
    require_text(&recent, "N.byId(\"gbPreviewRecentPanel\")", "recent panel id");
    require_text(&recent, "N.byId(\"gbPreviewRecentList\")", "recent list id");
    require_text(&recent, "N.byId(\"gbPreviewRecentStatus\")", "recent status id");
    require_text(&recent, "N.byId(\"gbPreviewRecentToggle\")", "recent toggle id");
    require_text(&recent, "N.byId(\"gbPreviewRecentClose\")", "recent close id");
}

#[test]
fn preview_render_and_open_modules_publish_contracts() {
    let render = suite("js/preview-window/01_render.js");
    let open = suite("js/preview-window/99_open.js");
    require_text(&render, "document.__gb_mod_preview_window = {}", "render namespace publication");
    require_text(&open, "window.GBPreview = {", "preview public API");
}
