use super::slides_model::SlideRuntime;
use super::support::{
    assert_close, exists, find_index, forbid_match, forbid_text, locale_catalog, read,
    require_match, require_text, suite, MOBILE_LOCALES,
};

const DOCS_MOBILE: &str = "docs/modules/19_mobile.js";
const SLIDES_MOBILE: &str = "slides/modules/99_mobile.js";
const SHEET_MOBILE: &str = "sheet/sheet-inline/05_mobile.js";

#[test]
fn mobile_iifes_exist_and_are_wired_last_in_fragments() {
    assert!(exists("botui/ui/suite/docs/modules/19_mobile.js"), "docs mobile IIFE exists");
    assert!(exists("botui/ui/suite/slides/modules/99_mobile.js"), "slides mobile IIFE exists");
    let docs_html = suite("docs/docs.html");
    let slides_html = suite("slides/slides.html");
    let docs_src = suite(DOCS_MOBILE);
    let slides_src = suite(SLIDES_MOBILE);
    require_text(&docs_src, r#"document.getElementById("docs-app")"#, "docs IIFE root guard");
    require_text(&slides_src, r#"document.getElementById("slides-app")"#, "slides IIFE root guard");
    require_text(&docs_html, "/suite/docs/modules/19_mobile.js", "docs.html loads mobile module");
    require_text(
        &slides_html,
        "/suite/slides/modules/99_mobile.js",
        "slides.html loads mobile module",
    );
    let init_at = find_index(&docs_html, "99_init.js", "docs init script");
    let mobile_at = find_index(&docs_html, "19_mobile.js", "docs mobile script");
    assert!(mobile_at > init_at, "docs module loads after init");
}

#[test]
fn ui_hint_fill_target_is_locale_independent() {
    let article = suite("docs/modules/03a_article.js");
    require_text(
        &article,
        r#"article.setAttribute("data-gb-field-alias", "document body");"#,
        "Docs publishes canonical English alias on editable article",
    );
    let editor = suite("docs/modules/03_editor.js");
    require_text(&editor, "function getActiveArticle()", "docs editor article lookup");
    let overlay = suite("js/ui-orchestrator/01_overlay.js");
    require_match(
        &overlay,
        r#"data-gb-field-alias"\)\)"#,
        "field resolver reads alias before localized labels",
    );
}

#[test]
fn docs_theme_overlay_loads_last_and_follows_identity_tokens() {
    let docs_html = suite("docs/docs.html");
    require_text(&docs_html, "/suite/docs/docs-theme.css", "docs.html loads theme overlay");
    let theme_at = docs_html.rfind("docs-theme.css");
    let large_at = docs_html.rfind("docs-large.css");
    assert!(
        theme_at.is_some() && large_at.is_some() && theme_at > large_at,
        "theme overlay loads last so it beats suite.css and docs-large.css"
    );
    let theme = suite("docs/docs-theme.css");
    require_text(&theme, "#docs-app.docs-app", "theme scoped to Docs");
    require_text(&theme, "background: var(--id-surface-solid);", "paper uses identity surface token");
    require_match(&theme, r"#docs-app\.docs-app article\.docs-doc-view", "paper surface scoped");
    forbid_text(&theme, "#111827", "old hardcoded dark palette is gone");
}

#[test]
fn sheets_ships_drawer_tap_edit_long_press_and_pinch_zoom() {
    let mobile = suite(SHEET_MOBILE);
    require_text(&mobile, r#""sheet-app""#, "sheet mobile targets real app root");
    require_text(&mobile, "sheetSidebarToggle", "drawer toggle wired");
    require_text(&mobile, "sidebar-open", "drawer state class reused");
    require_text(&mobile, r#"pointerType !== "touch""#, "touch-only gating");
    require_text(&mobile, "contextmenu", "long-press opens context menu");
    require_text(&mobile, "--sheet-touch-zoom", "pinch writes CSS zoom variable");
    require_text(
        &suite("sheet/sheet.html"),
        "/suite/sheet/sheet-inline/05_mobile.js",
        "sheet.html loads mobile module",
    );
}

#[test]
fn sheet_phone_css_removes_old_240px_column_and_hidden_formatting_toolbar() {
    let menus = suite("sheet/css/04_context_menus.css");
    let a11y = suite("sheet/css/08_a11y.css");
    let grid = suite("sheet/css/02_grid.css");
    require_match(&menus, r"@media \(max-width: 760px\)", "phone layout breakpoint");
    require_match(&menus, r"#sheet-app \.sheet-sidebar", "sidebar id-qualified");
    require_text(&menus, "position: absolute !important", "sidebar leaves flex flow");
    require_match(&menus, r"width: min\(86vw, 320px\) !important", "fixed 240px overridden");
    require_match(&menus, r"@media \(max-width: 768px\)", "toolbar breakpoint");
    require_text(&menus, "overflow-x: auto", "formatting controls scroll");
    forbid_match(
        &menus,
        r"\.toolbar-center\s*\{[^}]*display:\s*none",
        "no toolbar-center display:none remains",
    );
    forbid_match(
        &a11y,
        r"\.sheet-app \.sheet-sidebar\s*\{[^}]*display:\s*none",
        "later a11y rule no longer hides sidebar",
    );
    require_text(&menus, "display: flex !important", "drawer rule wins at phone breakpoint");
    require_match(&grid, r"@media \(max-width: 720px\)", "formula-bar compact guard");
    require_match(
        &grid,
        r"font-size: var\(--id-text-md\) !important",
        "iOS zoom defeated with current token name",
    );
}

#[test]
fn phone_grid_is_hit_testable_with_single_row_and_overflow_format_row() {
    let menus = suite("sheet/css/04_context_menus.css");
    let start = find_index(&menus, "@media (max-width: 760px)", "phone block start");
    let end = find_index(&menus, "@media (max-width: 480px)", "phone block end");
    let phone = &menus[start..end];
    let a11y = suite("sheet/css/08_a11y.css");
    require_match(
        &a11y,
        r"\.sheet-app \.sheet-toolbar-row \{\s*flex-wrap: nowrap",
        "late a11y rule now keeps one row instead of wrapping",
    );
    require_match(
        phone,
        r"#sheet-app \.sheet-toolbar-row-main \{ flex-wrap: nowrap; \}",
        "phone main row defeats late wrap rule",
    );
    require_match(
        phone,
        r"#sheet-app \.sheet-toolbar-row-format \{ display: none !important; \}",
        "format row leaves phone layout",
    );
    require_match(
        phone,
        r"#sheet-app \.sheet-main,\s*#sheet-app \.sheet-content \{ min-height: 0; \}",
        "grid host keeps measurable height",
    );
    let overflow = suite("sheet/sheet-inline/04_toolbar_overflow.js");
    require_text(
        &overflow,
        "sheet-toolbar-row-format",
        "adapter pulls hidden format commands into menu",
    );
    require_text(&overflow, "extraRoots: extraRoots", "adapter exposes extra roots");
    let shared = suite("js/toolbar-overflow.js");
    require_text(
        &shared,
        "sources.length > 1",
        "overflow stays visible when only format row is hidden",
    );
}

#[test]
fn docs_and_slides_use_drawers_and_keyboard_aware_layout_not_34_percent_strips() {
    let docs = suite("docs/docs-mobile.css");
    let slides = suite("slides/slides.css");
    let sheet = suite("sheet/css/04_context_menus.css");
    require_text(&docs, "@media (max-width: 760px)", "docs phone breakpoint");
    require_text(&slides, "@media (max-width: 760px)", "slides phone breakpoint");
    require_text(
        &docs,
        ".docs-main.sidebar-open .docs-sidebar { transform: translateX(0); }",
        "docs sidebar slides in",
    );
    require_text(
        &slides,
        ".slides-main.sidebar-open > .slides-sidebar { transform: translateY(0); }",
        "slides outline is bottom drawer",
    );
    require_text(&slides, "height: min(62vh, 420px)", "drawer height bounded");
    forbid_match(&slides, r"height:\s*34%", "old 34% canvas strip absent");
    for (name, css) in [("docs", &docs), ("slides", &slides), ("sheet", &sheet)] {
        require_text(
            css,
            "overflow-x: hidden",
            &format!("{name} app root suppresses horizontal scroll"),
        );
        require_text(
            css,
            "var(--gb-vv-bottom, 0px)",
            &format!("{name} app reserves keyboard inset"),
        );
    }
    let viewport = suite("js/mobile-viewport.js");
    require_text(&viewport, "--gb-vv-bottom", "visualViewport publishes keyboard inset");
}

#[test]
fn touch_targets_44px_and_24px_handles_present_in_css_source() {
    let docs = suite("docs/docs-mobile.css");
    let slides = suite("slides/slides.css");
    let sheet = suite("sheet/css/04_context_menus.css");
    for (name, css) in [("docs", &docs), ("slides", &slides), ("sheet", &sheet)] {
        require_match(css, r"min-width:\s*44px", &format!("{name} 44px minimum widths"));
        require_match(css, r"min-height:\s*44px", &format!("{name} 44px minimum heights"));
    }
    require_text(&slides, "width: 24px !important", "slides handles 24px wide");
    require_text(&slides, "height: 24px !important", "slides handles 24px tall");
    require_text(&slides, ".sl-handle::after", "handle touch ring");
    require_text(&slides, ".sl-rotator::after", "rotator touch ring");
    require_text(&slides, ".sl-element { touch-action: none; }", "object drags touch-action none");
    require_text(&sheet, ".ss-fill-handle::after", "sheet fill handle ring");
    require_text(&sheet, "inset: -18px", "sheet 45px grab ring");
    require_text(&docs, "min-height: 48px", "docs toolbar rows 48px tall");
}

#[test]
fn deferred_issue_features_remain_unshipped_by_contract() {
    let docs = suite(DOCS_MOBILE) + &suite("docs/docs-mobile.css");
    forbid_match(
        &docs,
        r"(?i)longpress|long-press|selection-handle",
        "Docs has no custom long-press selection handles",
    );
    require_text(
        &suite("docs/docs-mobile.css"),
        "-webkit-touch-callout: default",
        "native callout explicitly preserved",
    );
    let slides_src = suite(SLIDES_MOBILE)
        + &suite("slides/slides.css")
        + &suite("slides/modules/02_handles.js")
        + &suite("slides/modules/03_canvas.js");
    forbid_match(
        &slides_src,
        r"(?i)gesturestart|gesturechange|deviceorientation",
        "Slides has no rotation gesture recognizer",
    );
    require_text(&slides_src, "makeRotateHandler", "explicit rotate handler exists");
    require_text(&suite("slides/slides.css"), "#rotationInput", "explicit rotation input styled");
    let sheet_mobile = suite(SHEET_MOBILE);
    forbid_match(&sheet_mobile, r"(?i)freeze", "sheet mobile does not auto-freeze");
    require_text(
        &suite("sheet/js/modules-sheet-advanced/15_freeze.js"),
        "freezeTopRow",
        "freezing remains opt-in command",
    );
}

#[test]
fn mobile_control_keys_exist_in_all_eight_locale_catalogs() {
    for locale in MOBILE_LOCALES {
        let productivity = locale_catalog(locale, "ui-productivity.ftl");
        require_match(
            &productivity,
            r"(?m)^paper-toggle-sidebar\s*=",
            &format!("{locale} carries paper-toggle-sidebar"),
        );
        let common = locale_catalog(locale, "common.ftl");
        require_match(
            &common,
            r"(?m)^action-close\s*=",
            &format!("{locale} carries action-close"),
        );
        let commands = locale_catalog(locale, "office-commands.ftl");
        require_match(
            &commands,
            r"(?m)^command-toggle-sidebar\s*=",
            &format!("{locale} carries current command-toggle-sidebar key"),
        );
    }
    let src = suite(SLIDES_MOBILE);
    require_text(&src, r#""command-toggle-sidebar""#, "current literal toggle key");
    require_text(&src, r#""action-close""#, "literal close key");
    forbid_text(&src, "auto-", "no machine-generated keys");
}

#[test]
fn slides_fit_and_gestures_survive_late_canvas_host_swap() {
    let slides_src = suite(SLIDES_MOBILE);
    require_match(
        &slides_src,
        r#"scroll = main\.querySelector\("\.sl-canvas-scroll"\) \|\| main\.querySelector\("\.sl-canvas-container"\)"#,
        "host re-queried for both shapes",
    );
    require_match(
        &slides_src,
        r"if \(!scroll\) \{ setTimeout\(fit, 200\); return; \}",
        "fit retries until htmx supplies host",
    );
    require_match(&slides_src, r#"main\.addEventListener\("pointerdown""#, "gestures bind stable main");
    let slides_html = suite("slides/slides.html");
    forbid_text(&slides_html, "sl-canvas-scroll", "fragment has no host at script time");
    require_text(
        &suite("slides/modules/98_open_guard.js"),
        "presentation-view",
        "later htmx swap populates slides-content",
    );
    let fragment = read("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
    require_text(&fragment, "sl-canvas-container", "server fragment renders container");
    require_text(
        &fragment,
        r#"class="sl-canvas-container sl-canvas-scroll""#,
        "server fragment ships dual host class for both query orders",
    );

    let mut runtime = SlideRuntime::new(false, false, 504.0, Some(1.0));
    runtime.schedule_fit_300();
    runtime.scroll_present = true;
    runtime.canvas_present = true;
    runtime.flush_timers();
    assert_close(runtime.zoom_now("late host fit"), 0.5, "late-rendered canvas fitted");
    assert_close(runtime.scale_now("late host scale"), 0.5, "hit-testing scale updated");

    runtime.pointer_down("touch", 1, 100.0, 100.0, true);
    runtime.pointer_down("touch", 2, 200.0, 100.0, true);
    let pointerups = runtime
        .window_dispatched
        .iter()
        .filter(|entry| entry.0 == "pointerup")
        .count();
    assert_eq!(pointerups, 1, "second finger ended any object drag");
    let (effect, _) = runtime.pointer_move("touch", 2, 260.0, 100.0);
    assert_eq!(effect.prevent_default, 1, "two-finger pan installed after swap");
    assert_close(runtime.scroll_left, -30.0, "late host scrolled by midpoint delta");
    let applied_zoom = runtime.zoom_now("user zoom after pan");

    runtime.pointer_end(1);
    runtime.pointer_end(2);
    runtime.scroll_left = 0.0;
    runtime.scroll_top = 0.0;
    runtime.client_width = 504.0;
    runtime.scroll_present = true;
    runtime.canvas_present = true;
    runtime.fit();
    assert_close(
        runtime.zoom_now("refit after swap"),
        applied_zoom,
        "later slide swap refitted at user zoom",
    );
    runtime.pointer_down("touch", 3, 100.0, 100.0, true);
    runtime.pointer_down("touch", 4, 200.0, 100.0, true);
    let (next_effect, _) = runtime.pointer_move("touch", 4, 220.0, 100.0);
    assert_eq!(next_effect.prevent_default, 1, "pan installed on swapped host");
    assert_close(runtime.scroll_left, -10.0, "pan follows current host after swap");
}
