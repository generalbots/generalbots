use super::issue_3749_model::MobileState;
use super::support::{block_at, matches, read, regex, suite};
use std::collections::BTreeSet;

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
fn markup_exposes_touch_controls_and_unique_ids() {
    let html = suite("project/project.html");
    let mobile_css = suite("project/project-mobile.css");
    let mobile_js = suite("project/project-mobile.js");
    let ids_re = regex(r#"\sid="([^"]+)""#);
    let ids: Vec<String> = ids_re
        .captures_iter(&html)
        .filter_map(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .collect();
    let unique: BTreeSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "project.html has no duplicate ids");
    for id in [
        "project-sidebar",
        "project-sidebar-toggle",
        "project-sidebar-close",
        "project-sidebar-backdrop",
        "project-details-toggle",
        "project-details-close",
        "project-details-backdrop",
        "project-more-toggle",
        "project-more-menu",
        "project-import-menu-btn",
        "project-export-menu-btn",
        "project-view-select",
    ] {
        assert!(ids.iter().any(|value| value.as_str() == id), "touch control exists: {id}");
    }

    let button = |id: &str| -> String {
        let pattern = format!(r#"(?s)<button\b[^>]*id="{id}"[\s\S]*?</button>"#);
        regex(&pattern)
            .find(&html)
            .map(|found| found.as_str().to_string())
            .unwrap_or_default()
    };
    let sidebar_toggle = button("project-sidebar-toggle");
    let details_toggle = button("project-details-toggle");
    let more_toggle = button("project-more-toggle");
    assert!(
        !sidebar_toggle.is_empty()
            && sidebar_toggle.contains("aria-controls=\"project-sidebar\"")
            && sidebar_toggle.contains("aria-expanded=\"false\""),
        "picker toggle declares the drawer it opens"
    );
    assert!(
        !details_toggle.is_empty() && details_toggle.contains("aria-controls=\"details-panel\""),
        "details toggle declares the sheet it opens"
    );
    assert!(
        !more_toggle.is_empty()
            && more_toggle.contains("aria-controls=\"project-more-menu\"")
            && more_toggle.contains("aria-haspopup=\"true\""),
        "More toggle declares its menu"
    );
    assert!(
        sidebar_toggle.contains("data-i18n-aria-label=\"project-title\"")
            && details_toggle.contains("data-i18n-aria-label=\"project-action-details\"")
            && more_toggle.contains("data-i18n-aria-label=\"project-more-actions\""),
        "all three toggles carry catalog-backed accessible names"
    );
    assert_re(
        &html,
        r#"<div class="project-more-menu" id="project-more-menu"[^>]*role="menu""#,
        "More menu exposes a menu role",
    );
    assert!(
        html.contains("id=\"project-import-menu-btn\"")
            && html.contains("id=\"project-export-menu-btn\""),
        "Open and Export are menu items on phones"
    );
    assert_re(
        &html,
        r#"data-i18n="project-view-list"[\s\S]*?value="list"|value="list"[\s\S]*?data-i18n="project-view-list""#,
        "view picker offers default list view",
    );
    assert!(
        html.contains("/suite/project/project-mobile.js?v=1"),
        "mobile behaviour module is cache-busted"
    );
    assert!(
        html.contains("/suite/project/project-mobile.css?v=1"),
        "project.html loads phone stylesheet"
    );
    assert!(
        !block(&mobile_css, "@media (max-width: 768px)").is_empty(),
        "project-mobile.css ships the <=768px block"
    );
    for needle in [
        "var MOBILE_QUERY = \"(max-width: 768px)\";",
        "var DEFAULT_MOBILE_VIEW = \"list\";",
        "function defaultMobileView()",
        "window.matchMedia(MOBILE_QUERY).matches",
        "function syncDrawerAccessibility()",
        "function syncProjectDetails()",
        "function onKeydown(event)",
        "function closeAll(focusToggle)",
        "onClick(\"project-sidebar-toggle\", toggleProjectSidebar);",
        "onClick(\"project-details-toggle\", toggleProjectDetailsSheet);",
        "onClick(\"project-more-toggle\", function () { toggleProjectMoreMenu(); });",
        "onClick(\"project-import-menu-btn\", function () {",
        "window.triggerImportPicker()",
        "onClick(\"project-export-menu-btn\", function () {",
        "window.exportProject(\"xml\")",
        "document.addEventListener(\"keydown\"",
        "window.ProjectMobile = {",
    ] {
        assert!(mobile_js.contains(needle), "project-mobile.js missing {needle:?}");
    }
}

#[test]
fn runtime_model_matches_phone_and_desktop_behaviour_contract() {
    for width in [360, 390] {
        let mut state = MobileState::boot(true);
        assert_eq!(
            state.default_view.as_deref(),
            Some("list"),
            "at {width}px app defaults to task list"
        );
        assert_eq!(state.view_select, "list", "view picker shows active list view");
        assert!(
            state.sidebar_aria_hidden && state.sidebar_inert,
            "at {width}px closed drawer leaves tab order"
        );
        state.toggle_sidebar();
        assert!(state.sidebar_open, "at {width}px picker opens drawer");
        assert!(
            !state.sidebar_aria_hidden && !state.sidebar_inert,
            "at {width}px open drawer exposed to assistive tech"
        );
        assert!(!state.sidebar_backdrop_hidden, "at {width}px drawer shows scrim");
        assert!(state.sidebar_toggle_expanded, "at {width}px picker reports expanded");
        state.toggle_sidebar();
        assert!(
            !state.sidebar_open && state.sidebar_backdrop_hidden,
            "at {width}px picker closes drawer again"
        );
        assert!(
            state.sidebar_aria_hidden && state.sidebar_inert,
            "at {width}px closing drawer hides it from tab order"
        );

        state.toggle_details();
        assert!(!state.panel_collapsed, "at {width}px details toggle opens sheet");
        assert!(!state.details_backdrop_hidden, "at {width}px open sheet shows scrim");
        assert!(
            state.details_toggle_expanded && state.details_close_expanded,
            "at {width}px both details toggles report expanded"
        );
        assert_eq!(
            state.details_close_label, "Close",
            "at {width}px open sheet names its close action"
        );
        state.close_details();
        assert!(
            state.panel_collapsed && state.details_backdrop_hidden,
            "at {width}px closing restores scrim and hit testing"
        );
        assert_eq!(
            state.details_close_label, "Details",
            "at {width}px closed sheet names details again"
        );
        state.set_panel_open_externally();
        state.sync_details();
        assert!(
            !state.details_backdrop_hidden,
            "at {width}px selecting a task exposes sheet scrim"
        );

        state.toggle_more();
        assert!(!state.more_hidden, "at {width}px More opens menu");
        assert!(state.more_toggle_expanded, "at {width}px More reports expanded");
        state.click_import();
        assert!(state.imported, "at {width}px Open reaches import picker");
        assert!(state.more_hidden, "at {width}px Open closes menu");

        state.toggle_more();
        state.click_export();
        assert_eq!(
            state.exported.as_deref(),
            Some("xml"),
            "at {width}px Export reaches exportProject('xml')"
        );
        assert!(state.more_hidden, "at {width}px Export closes menu");

        state.toggle_more();
        state.escape();
        assert!(state.more_hidden, "at {width}px Escape closes More menu");
        assert!(
            !state.panel_collapsed,
            "at {width}px Escape closed only the menu"
        );
    }

    let mut desktop = MobileState::boot(false);
    assert!(desktop.default_view.is_none(), "desktop does not force mobile list default");
    desktop.open_sidebar();
    assert!(desktop.sidebar_open, "drawer helper still works when narrow window turns mobile");
    desktop.close_all();
    assert!(!desktop.sidebar_open, "leaving phone breakpoint closes every overlay");
}

#[test]
fn desktop_bottom_drawer_contract_i18n_smoke_and_test_runner() {
    let mobile_css = suite("project/project-mobile.css");
    assert_re(
        &mobile_css,
        r"\.project-app \.details-panel\s*\{[\s\S]*?bottom:\s*0",
        "task details drawer anchored bottom at desktop widths",
    );
    assert_re(
        &mobile_css,
        r"\.project-app \.details-panel\s*\{[\s\S]*?left:\s*0",
        "bottom drawer spans workspace width (left)",
    );
    assert_re(
        &mobile_css,
        r"\.project-app \.details-panel\s*\{[\s\S]*?right:\s*0",
        "bottom drawer spans workspace width (right)",
    );
    assert_re(
        &mobile_css,
        r"\.project-app \.details-panel\.collapsed\s*\{[\s\S]*?translateY\(110%\)",
        "collapsed desktop drawer slides off bottom edge",
    );
    assert_re(
        &mobile_css,
        r"\.project-app \.project-details-backdrop\s*\{[\s\S]*?inset:\s*0",
        "desktop drawer keeps backdrop",
    );

    let keys = [
        "project-more-actions",
        "project-mobile-actions",
        "project-action-details",
        "project-view-label",
        "project-view-gantt",
        "project-view-timeline",
        "project-view-list",
        "project-view-board",
        "project-view-resources",
    ];
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in keys {
            assert!(
                matches(&catalog, &format!("(?m)^{key}\\s*=")),
                "locale {locale} ships {key}"
            );
        }
    }

    let smoke = read("issues/app-contracts/app-smoke.toml");
    assert_re(
        &smoke,
        r"mobile\.project\][\s\S]*?touch_alternative[^\n]*#3749",
        "mobile app contract names #3749 touch alternatives",
    );
    let pkg: serde_json::Value =
        serde_json::from_str(&read("botui/package.json")).unwrap_or(serde_json::Value::Null);
    let test_script = pkg
        .get("scripts")
        .and_then(|value| value.get("test"))
        .and_then(|value| value.as_str())
        .unwrap_or("");
    assert!(
        test_script.contains("issue_3749_project_mobile_offline.js"),
        "npm test runs the #3749 contract"
    );
}
