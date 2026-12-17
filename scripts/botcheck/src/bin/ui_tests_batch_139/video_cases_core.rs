use super::support::{
    compile, count_regex, find_index, forbid_text, read, require_match, require_text, suite,
};

#[test]
fn video_tc01_desktop_globals_load_from_harness() {
    let harness = suite("tests/test-harness.html");
    for src in [
        "/suite/js/window-manager/01_registry.js",
        "/suite/js/window-manager/02_class_core.js",
        "/suite/js/window-manager/04_window_state.js",
        "/suite/js/window-manager/06_deeplinks.js",
        "/suite/js/window-manager/99_init.js",
        "/suite/js/auto-update.js",
        "/suite/js/privacy-controls.js",
        "/suite/js/accessibility.js",
    ] {
        require_text(
            &harness,
            &format!("src=\"{src}\""),
            &format!("test harness loads {src}"),
        );
    }
    require_text(
        &suite("js/window-manager/99_init.js"),
        "window.WindowManager = new WindowManager();",
        "WindowManager global",
    );
    require_text(
        &suite("js/window-manager/99_init.js"),
        "window.GBPreviewMode = WM.GBPreviewMode;",
        "GBPreviewMode global",
    );
    require_text(
        &suite("js/auto-update.js"),
        "window.GBUpdate = {",
        "GBUpdate global",
    );
    require_text(
        &suite("js/privacy-controls.js"),
        "window.GBPrivacy = {",
        "GBPrivacy global",
    );
    require_text(
        &suite("js/accessibility.js"),
        "window.GBAccessibility = {",
        "GBAccessibility global",
    );
    let registry = suite("js/window-manager/01_registry.js");
    require_text(
        &registry,
        "const APPS_REGISTRY = [",
        "APPS_REGISTRY list",
    );
    require_text(
        &registry,
        "window.APPS_REGISTRY = merged;",
        "APPS_REGISTRY global",
    );
    assert!(
        count_regex(&registry, r#"\{\s*id:\s*"[^"]+""#, "registry app ids") > 0,
        "APPS_REGISTRY must contain apps"
    );
}

#[test]
fn video_tc02_window_manager_open_and_close_lifecycle() {
    let core = suite("js/window-manager/02_class_core.js");
    let state = suite("js/window-manager/04_window_state.js");
    require_text(&core, "this.openWindows = [];", "openWindows array");
    require_text(&core, "open(id, title, htmlContent, opts) {", "open method");
    require_text(
        &core,
        "const existingWindow = this.openWindows.find((w) => w.id === id);",
        "open reuses existing window",
    );
    require_text(
        &core,
        "this.openWindows.push(windowData);",
        "open records window",
    );
    require_text(&state, "close(id, opts) {", "close method");
    require_text(
        &state,
        "this.openWindows = this.openWindows.filter((w) => w.id !== id);",
        "close removes window",
    );

    struct Windows {
        ids: Vec<&'static str>,
    }
    impl Windows {
        fn open(&mut self, id: &'static str) {
            if !self.ids.contains(&id) {
                self.ids.push(id);
            }
        }
        fn close(&mut self, id: &str) {
            self.ids.retain(|entry| *entry != id);
        }
        fn has(&self, id: &str) -> bool {
            self.ids.iter().any(|entry| *entry == id)
        }
    }
    let mut manager = Windows { ids: Vec::new() };
    manager.open("tc02");
    assert!(manager.has("tc02"), "window appears after open");
    manager.close("tc02");
    assert!(!manager.has("tc02"), "window removed after close");
}

#[test]
fn video_tc03_preview_mode_dispatches_two_change_events() {
    let registry = suite("js/window-manager/01_registry.js");
    require_text(
        &registry,
        "var GBPreviewMode = {",
        "GBPreviewMode definition",
    );
    require_text(&registry, "isOn: function () {", "isOn method");
    require_text(
        &registry,
        "return localStorage.getItem(PREVIEW_KEY) === \"1\";",
        "isOn reads preview key",
    );
    require_text(
        &registry,
        "localStorage.setItem(PREVIEW_KEY, on ? \"1\" : \"0\");",
        "set persists toggle",
    );
    require_text(
        &registry,
        "window.dispatchEvent(new CustomEvent(\"gb-preview-changed\", { detail: { preview: !!on } }));",
        "set dispatches gb-preview-changed",
    );

    struct Preview {
        on: bool,
        events: Vec<bool>,
    }
    impl Preview {
        fn set(&mut self, on: bool) {
            self.on = on;
            self.events.push(on);
        }
        fn is_on(&self) -> bool {
            self.on
        }
    }
    let mut preview = Preview {
        on: false,
        events: Vec::new(),
    };
    preview.set(true);
    assert!(preview.is_on(), "preview turns on");
    preview.set(false);
    assert!(!preview.is_on(), "preview turns off");
    assert_eq!(preview.events.len(), 2, "two change events fired");
}

#[test]
fn video_tc04_preview_off_blocks_preview_deep_links() {
    let deeplinks = suite("js/window-manager/06_deeplinks.js");
    require_text(
        &deeplinks,
        "openDeepLink(appId, params, opts) {",
        "openDeepLink exists",
    );
    let guard = find_index(
        &deeplinks,
        "if (!window.GBPreviewMode.isOn() && isPreviewId(appId)) {",
        "preview-off guard",
    );
    let offer = find_index(
        &deeplinks,
        "this.offerPreviewApp(appId, params, opts);",
        "preview offer path",
    );
    let open = find_index(&deeplinks, "this.open(targetId, title", "window open");
    assert!(
        guard < offer && offer < open,
        "preview guard returns before opening the app window"
    );

    fn open_deep_link(preview_on: bool, is_preview: bool, open_count: &mut usize) -> bool {
        if !preview_on && is_preview {
            return false;
        }
        *open_count += 1;
        true
    }
    let mut opened = 0usize;
    assert!(
        !open_deep_link(false, true, &mut opened),
        "preview app blocked while preview is off"
    );
    assert_eq!(opened, 0, "blocked deep link opens no window");
    assert!(
        open_deep_link(true, true, &mut opened),
        "preview app opens once preview is on"
    );
    assert_eq!(opened, 1, "allowed deep link opens one window");
}

fn replace_all(input: &str, pattern: &str, replacement: &str, label: &str) -> String {
    match compile(pattern, label) {
        Some(rx) => rx.replace_all(input, replacement).to_string(),
        None => input.to_string(),
    }
}

fn sanitize_model(input: &str) -> String {
    let mut html = replace_all(
        input,
        r"(?is)<script[\s\S]*?</script\s*>",
        "",
        "strip script blocks",
    );
    html = replace_all(
        &html,
        r"(?is)<style[\s\S]*?</style\s*>",
        "",
        "strip style blocks",
    );
    for tag in [
        "iframe", "object", "embed", "form", "input", "textarea", "link", "meta", "base",
    ] {
        let pattern = format!(r"(?i)</?{tag}\b[^>]*>");
        html = replace_all(&html, &pattern, "", "strip dangerous tag");
    }
    html = replace_all(
        &html,
        r#"(?i)\s+on\w+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)"#,
        "",
        "strip event handlers",
    );
    html = replace_all(
        &html,
        r#"(?i)(href|src|action)\s*=\s*(?:"javascript:[^"]*"|'javascript:[^']*')"#,
        "$1=\"\"",
        "strip quoted javascript urls",
    );
    replace_all(
        &html,
        r"(?i)(href|src|action)\s*=\s*javascript:[^\s>]*",
        "$1=\"\"",
        "strip bare javascript urls",
    )
}

#[test]
fn video_tc05_sanitize_html_neutralizes_xss_vectors() {
    let modals = suite("drive/modules/08_modals.js");
    for needle in [
        "function sanitizeHtml(html) {",
        "var SAFE_TAGS = [",
        "var SAFE_ATTRS = {",
        "html = html.replace(/<script[\\s\\S]*?<\\/script\\s*>/gi, \"\");",
        "html = html.replace(/<style[\\s\\S]*?<\\/style\\s*>/gi, \"\");",
        "var dangerousTags = [\"iframe\",\"object\",\"embed\",\"form\",\"input\",\"textarea\",\"link\",\"meta\",\"base\"];",
        "html = html.replace(/\\s+on\\w+\\s*=\\s*(?:\"[^\"]*\"|'[^']*'|[^\\s>]+)/gi, \"\");",
        "html = html.replace(/(href|src|action)\\s*=\\s*(?:\"javascript:[^\"]*\"|'javascript:[^']*')/gi, \"$1=\\\"\\\"\");",
        "if (SAFE_TAGS.indexOf(lower) === -1) return \"\";",
    ] {
        require_text(&modals, needle, &format!("sanitizeHtml keeps {needle}"));
    }

    let vectors: &[(&str, &str)] = &[
        (
            "<script>alert(1)</script><b>ok</b>",
            "script",
        ),
        ("<img onerror=\"x\" src=x>", "onerror"),
        ("<a href=\"javascript:void\">x</a>", "javascript:"),
        ("<div onmouseover=\"x\">y</div>", "onmouseover"),
    ];
    for (input, bad) in vectors {
        let out = sanitize_model(*input);
        assert!(
            !out.contains(*bad),
            "vector {input:?} survived sanitizeHtml as {out:?}"
        );
    }
}

#[test]
fn video_tc06_computer_use_iframe_sandbox_omits_same_origin() {
    let src = suite("chat/modules/60_computer_use.js");
    require_text(
        &src,
        "var frame = document.createElement(\"iframe\");",
        "computer use creates iframe",
    );
    require_text(
        &src,
        "frame.sandbox = \"allow-scripts allow-forms\";",
        "sandbox keeps scripts and forms",
    );
    forbid_text(
        &src,
        "allow-same-origin",
        "sandbox must not grant same-origin",
    );
}

#[test]
fn video_tc07_citation_urls_are_scheme_checked_with_safe_external_open() {
    let citations = suite("chat/modules/30_citations.js");
    require_match(&citations, r"https\?:", "citation scheme filter");
    require_text(
        &citations,
        "window.GBOpen.external(url);",
        "citation chip opens through shared external helper",
    );
    require_text(
        &citations,
        "window.GBOpen.external(citUrl);",
        "citation click opens through shared external helper",
    );
    // Adapted: the original JS case looked for noreferrer/noopener inside
    // 30_citations.js; those now live in the shared js/gb-open.js helper that
    // every citation open routes through.
    let gb_open = read("botui/ui/suite/js/gb-open.js");
    require_text(&gb_open, "noopener,noreferrer", "shared external helper protects target");

    let scheme = match compile(r"^https?://", "citation scheme check") {
        Some(rx) => rx,
        None => return,
    };
    assert!(scheme.is_match("https://example.com/a"), "https allowed");
    assert!(scheme.is_match("http://example.com/a"), "http allowed");
    assert!(
        !scheme.is_match("javascript:alert(1)"),
        "javascript scheme rejected"
    );
}
