use super::support::{file_exists, read, require_match, require_text, suite};

const MODULES: [&str; 5] = [
    "botui/ui/suite/js/preview-window/01_render.js",
    "botui/ui/suite/js/preview-window/02_files.js",
    "botui/ui/suite/js/preview-window/03_media.js",
    "botui/ui/suite/js/preview-window/04_recent.js",
    "botui/ui/suite/js/preview-window/99_open.js",
];

const DOM_IDS: [&str; 25] = [
    "window-body-preview",
    "gbPreview",
    "gbPreviewName",
    "gbPreviewStatus",
    "gbPreviewBody",
    "gbPreviewPosition",
    "gbPreviewZoom",
    "gbPreviewFit",
    "gbPreviewPrevious",
    "gbPreviewNext",
    "gbPreviewZoomIn",
    "gbPreviewZoomOut",
    "gbPreviewDownload",
    "gbPreviewOpen",
    "gbPreviewSave",
    "gbPreviewShare",
    "gbPreviewOpenApp",
    "gbPreviewAsk",
    "gbPreviewRecentToggle",
    "gbPreviewRecentPanel",
    "gbPreviewRecentClear",
    "gbPreviewRecentClose",
    "gbPreviewRecentList",
    "gbPreviewRecentStatus",
    "messages",
];

fn interpolate(fallback: &str, params: &[(&str, &str)]) -> String {
    let mut text = fallback.to_string();
    for &(name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[test]
fn preview_fixture_loads_all_shipped_modules_and_exports_helpers() {
    let src = read("botui/ui/suite/tests/preview-window-fixture.js");
    for rel in MODULES {
        assert!(file_exists(rel), "preview fixture module missing: {rel}");
        let name = match rel.rsplit('/').next() {
            Some(value) => value,
            None => rel,
        };
        require_text(&src, name, "preview fixture module list");
    }
    let exports = match src.split("module.exports").nth(1) {
        Some(tail) => tail,
        None => {
            assert!(false, "preview fixture exports block");
            ""
        }
    };
    for name in [
        "ROOT",
        "read",
        "t",
        "flush",
        "makeEnv",
        "respond",
        "resolveAll",
        "load",
        "pathsJoin",
    ] {
        require_text(exports, name, "preview fixture export");
    }
    require_text(&src, "const MODULES = [", "preview fixture module list");
    require_text(&src, "01_render.js did not publish the preview namespace", "namespace check");
    require_text(&src, "if (file.indexOf(\"01_render\") !== -1)", "namespace capture after render module");
}

#[test]
fn preview_fixture_dom_matches_shipped_element_contract() {
    let src = read("botui/ui/suite/tests/preview-window-fixture.js");
    require_text(&src, "function makeDocument()", "fixture document");
    require_text(&src, "function makeEnv(params)", "fixture environment");
    for id in DOM_IDS {
        require_text(&src, &format!("\"{id}\""), "preview fixture DOM id");
    }
    require_text(&src, "recentPanel.hidden = true;", "recents panel starts hidden");
    require_text(&src, "context.window = context;", "window self reference");
    require_text(&src, "context.globalThis = context;", "globalThis alias");
    require_text(&src, "WindowManager: wm,", "window manager stub");
    require_text(&src, "__GB_SESSION__: { user_id: \"user-a\", workspace_id: \"workspace-a\" },", "session stub");
    require_text(&src, "localStorage:", "storage stub");
    require_text(&src, "sessionStorage: { getItem() { return null; } },", "session storage stub");
    require_text(&src, "addGroup(conversation, paths)", "attachment group helper");

    let recent = suite("js/preview-window/04_recent.js");
    require_text(&recent, "N.byId(\"gbPreviewRecentPanel\")", "recent panel id");
    require_text(&recent, "N.byId(\"gbPreviewRecentList\")", "recent list id");
    require_text(&recent, "N.byId(\"gbPreviewRecentStatus\")", "recent status id");
    require_text(&recent, "N.byId(\"gbPreviewRecentToggle\")", "recent toggle id");
    require_text(&recent, "N.byId(\"gbPreviewRecentClose\")", "recent close id");
}

#[test]
fn preview_fixture_fetch_helpers_resolve_pending_requests() {
    let src = read("botui/ui/suite/tests/preview-window-fixture.js");
    require_text(&src, "function respond(entry, bytes)", "fixture response builder");
    require_text(&src, "const data = new Uint8Array(bytes || [1, 2, 3]);", "default response bytes");
    require_text(&src, "entry.resolve({", "pending request resolution");
    require_text(&src, "ok: true,", "successful response flag");
    require_text(&src, "status: 200,", "successful response status");
    require_text(&src, "arrayBuffer() {", "binary response body");
    require_text(&src, "text() {", "text response body");
    require_text(&src, "json() {", "json response body");
    require_text(&src, "async function resolveAll(env, bytes)", "drain helper");
    require_text(&src, "const waiting = env.pending.splice(0);", "pending queue drain");
    require_text(&src, "waiting.forEach((entry) => respond(entry, bytes));", "resolve all waiting requests");
    require_text(&src, "function load(env)", "module loader");
    require_text(&src, "vm.runInContext(read(file), env.context, { filename: file });", "module execution");

    let render = suite("js/preview-window/01_render.js");
    let open = suite("js/preview-window/99_open.js");
    require_text(&render, "document.__gb_mod_preview_window = {}", "render namespace publication");
    require_text(&open, "window.GBPreview = {", "preview public API");
    require_text(&src, "return { N: env.N, GBPreview: env.context.GBPreview };", "fixture return contract");
}

#[test]
fn preview_fixture_translation_placeholder_replacement() {
    let src = read("botui/ui/suite/tests/preview-window-fixture.js");
    require_text(&src, "let text = fallback === undefined ? key : String(fallback);", "fallback text");
    require_text(&src, "text = text.split(\"{\" + name + \"}\").join(String(params[name]));", "placeholder replacement");
    assert_eq!(interpolate("Slide {n} / {total}", &[("n", "4"), ("total", "9")]), "Slide 4 / 9");
    assert_eq!(interpolate("no placeholders", &[("n", "4")]), "no placeholders");
    require_match(&src, r"function pathsJoin\(list\)", "paths join helper");
}
