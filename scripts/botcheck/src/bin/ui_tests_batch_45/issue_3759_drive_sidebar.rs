use super::support::OrAssert;
use super::support::{css_blocks, matches, norm_ws, regex, require_match, require_text, suite};
use std::collections::BTreeMap;

fn find_rule(css: &str, selector: &str) -> Option<String> {
    css_blocks(css)
        .into_iter()
        .find(|(rule_selector, _)| {
            norm_ws(rule_selector.as_str()) == norm_ws(selector)
        })
        .map(|(_, body)| body)
}

fn find_rule_containing(css: &str, text: &str) -> Option<String> {
    css_blocks(css)
        .into_iter()
        .find(|(selector, _)| selector.contains(text))
        .map(|(_, body)| body)
}

fn has(block: &Option<String>, pattern: &str, label: &str) {
    let body = block
        .as_ref()
        .unwrap_or_else(|| { assert!(false, "{label}: rule not found"); loop {} });
    assert!(
        matches(body, pattern),
        "{label}: block was: {}",
        norm_ws(body.as_str())
    );
}

#[derive(Clone, Debug)]
struct SidebarController {
    storage: BTreeMap<String, String>,
    width: f64,
    last_narrow: bool,
    state: String,
    aria_expanded: bool,
    title: String,
    i18n_title: String,
    app_narrow_class: bool,
    focus_on_toggle: bool,
}

const STORE_KEY: &str = "gb.drive.sidebar.collapsed";
const NARROW_MAX: f64 = 720.0;

impl SidebarController {
    fn new(width: f64, storage: BTreeMap<String, String>) -> Self {
        let narrow = width > 0.0 && width < NARROW_MAX;
        let mut controller = Self {
            storage,
            width,
            last_narrow: narrow,
            state: String::new(),
            aria_expanded: true,
            title: String::new(),
            i18n_title: String::new(),
            app_narrow_class: false,
            focus_on_toggle: false,
        };
        let collapsed = controller.read_collapsed();
        let expanded = if narrow { false } else { !collapsed };
        controller.apply(expanded, false);
        controller
    }

    fn read_collapsed(&self) -> bool {
        self.storage.get(STORE_KEY).map(String::as_str) == Some("1")
    }

    fn save_collapsed(&mut self, collapsed: bool) {
        self.storage
            .insert(STORE_KEY.to_string(), if collapsed { "1" } else { "0" }.to_string());
    }

    fn is_narrow(&self) -> bool {
        self.width > 0.0 && self.width < NARROW_MAX
    }

    fn set_expanded(&mut self, expanded: bool) {
        self.aria_expanded = expanded;
        let key = if expanded {
            "action-collapse"
        } else {
            "action-expand"
        };
        self.i18n_title = key.to_string();
        self.title = if expanded { "Collapse" } else { "Expand" }.to_string();
    }

    fn apply(&mut self, expanded: bool, persist: bool) {
        let narrow = self.is_narrow();
        self.app_narrow_class = narrow;
        let overlay = narrow && expanded;
        self.state = if overlay {
            "overlay"
        } else if expanded {
            "expanded"
        } else {
            "collapsed"
        }
        .to_string();
        self.set_expanded(expanded);
        if persist && !narrow {
            self.save_collapsed(!expanded);
        }
    }

    fn toggle_click(&mut self) {
        let open = if self.is_narrow() {
            self.state == "overlay"
        } else {
            self.state == "expanded"
        };
        self.apply(!open, true);
    }

    fn outside_click(&mut self, inside_sidebar_or_toggle: bool) {
        if self.state != "overlay" || inside_sidebar_or_toggle {
            return;
        }
        self.apply(false, false);
    }

    fn escape(&mut self) {
        if self.state != "overlay" {
            return;
        }
        self.apply(false, false);
        self.focus_on_toggle = true;
    }

    fn resize(&mut self, width: f64) {
        self.width = width;
        self.focus_on_toggle = false;
        let narrow = self.is_narrow();
        if narrow == self.last_narrow {
            return;
        }
        self.last_narrow = narrow;
        let collapsed = self.read_collapsed();
        self.apply(if narrow { false } else { !collapsed }, false);
    }
}

#[test]
fn explorer_sidebar_markup_and_css_pin_rail_and_overlay_contract() {
    let html = suite("drive/drive.html");
    let drive_css = suite("drive/drive.css");
    let sidebar_css = suite("drive/styles/explorer-sidebar.css");
    let mobile_css = suite("drive/styles/drive-mobile.css");
    let modals_css = suite("drive/styles/modals.css");
    let root_css = suite("drive/styles/layout-partials/01_root.css");
    let identity_css = suite("css/drive-identity.css");

    let toggle_tag = regex(r#"<button[^>]*id="toggle-drive-sidebar"[^>]*>"#)
        .find(&html)
        .map(|found| found.as_str().to_string())
        .or_assert("collapse control exists in drive.html");
    require_match(&toggle_tag, r#"aria-controls="drive-sidebar""#, "control owns sidebar");
    require_match(&toggle_tag, r#"aria-expanded="true""#, "control starts expanded");
    let aside_start = html.find("<aside class=\"drive-sidebar\"").or_assert("sidebar aside");
    let aside_end = html[aside_start..].find("</aside>").or_assert("aside closes") + aside_start + 8;
    require_text(
        &html[aside_start..aside_end],
        "id=\"drive-sidebar\"",
        "owned sidebar is in shipped markup",
    );
    require_text(
        &html,
        "<script data-drive-sidebar-controller>",
        "drive.html ships the sidebar controller",
    );
    require_text(
        &html,
        "var STORE_KEY = \"gb.drive.sidebar.collapsed\";",
        "controller storage key",
    );
    require_text(&html, "var NARROW_MAX = 720;", "controller narrow threshold");
    require_text(
        &html,
        "app.classList.toggle(\"drive-sidebar-narrow\", narrow);",
        "controller toggles narrow class",
    );
    require_text(&html, "sidebar.setAttribute(\"data-drive-sidebar\"", "controller writes state");
    require_text(&html, "event.key !== \"Escape\"", "Escape closes narrow overlay");
    require_text(&html, "toggle.focus()", "Escape returns focus");

    let rail_token = regex(r"--drive-sidebar-rail-width:\s*(\d+)px")
        .captures(&root_css)
        .and_then(|caps| caps.get(1))
        .and_then(|value| value.as_str().parse::<u32>().ok())
        .or_assert("collapsed rail token");
    assert_eq!(rail_token, 56);
    let expanded_width = regex(r"(?s):root\s+\.drive-sidebar\s*\{.*?width:\s*(\d+)px")
        .captures(&identity_css)
        .and_then(|caps| caps.get(1))
        .and_then(|value| value.as_str().parse::<u32>().ok())
        .or_assert("expanded sidebar width");
    assert_eq!(expanded_width, 232);

    let collapsed = find_rule(
        &sidebar_css,
        "#drive-app .drive-sidebar[data-drive-sidebar=\"collapsed\"]",
    );
    has(
        &collapsed,
        r"width:\s*var\(--drive-sidebar-rail-width\)",
        "explicit collapse sets rail width",
    );
    has(
        &collapsed,
        r"min-width:\s*var\(--drive-sidebar-rail-width\)",
        "explicit collapse pins rail minimum",
    );
    has(
        &collapsed,
        r"flex:\s*0 0 var\(--drive-sidebar-rail-width\)",
        "explicit collapse gives rail flex basis",
    );
    has(
        &find_rule(&sidebar_css, "#drive-app #toggle-drive-sidebar"),
        r"min-inline-size:\s*44px",
        "collapse control keeps 44px target",
    );
    has(
        &find_rule_containing(
            &sidebar_css,
            "#drive-app .drive-sidebar[data-drive-sidebar=\"collapsed\"] :is(",
        ),
        r"clip-path:\s*inset\(50%\)",
        "rail labels are visually hidden, not removed",
    );

    assert!(
        !matches(&sidebar_css, r"container-type:\s*inline-size"),
        "sidebar contract avoids container containment"
    );
    let narrow_rail = find_rule_containing(
        &sidebar_css,
        "#drive-app.drive-sidebar-narrow .drive-sidebar:not([data-drive-sidebar=\"overlay\"])",
    );
    has(
        &narrow_rail,
        r"width:\s*var\(--drive-sidebar-rail-width\)",
        "narrow app auto-collapses sidebar",
    );
    has(
        &narrow_rail,
        r"flex:\s*0 0 var\(--drive-sidebar-rail-width\)",
        "automatic rail owns flex basis",
    );
    assert!(
        !narrow_rail
            .as_ref()
            .map(|body| matches(body, r"display:\s*none"))
            .unwrap_or(false),
        "narrow sidebar is not removed from layout"
    );
    let narrow_overlay = find_rule_containing(
        &sidebar_css,
        "#drive-app.drive-sidebar-narrow .drive-sidebar[data-drive-sidebar=\"overlay\"]",
    );
    has(
        &narrow_overlay,
        r"position:\s*absolute",
        "explicit expand is an absolute overlay",
    );
    has(&narrow_overlay, r"width:\s*232px", "overlay keeps 232px width");
    has(&narrow_overlay, r"z-index:\s*40", "overlay paints above files");
    has(
        &find_rule_containing(
            &sidebar_css,
            ".gb-window-narrow #drive-app .drive-sidebar:not([data-drive-sidebar=\"overlay\"])",
        ),
        r"width:\s*var\(--drive-sidebar-rail-width\)",
        "window-shell fallback auto-collapses",
    );
    has(
        &find_rule_containing(
            &sidebar_css,
            ".gb-window-narrow #drive-app .drive-sidebar[data-drive-sidebar=\"overlay\"]",
        ),
        r"position:\s*absolute",
        "window-shell fallback keeps overlay contract",
    );
    assert!(
        !matches(
            &mobile_css,
            r"#drive-app \.drive-sidebar\s*\{\s*display:\s*none"
        ),
        "drive-mobile.css no longer hides sidebar"
    );
    assert!(
        !matches(&modals_css, r"\.drive-sidebar\s*\{\s*display:\s*none"),
        "modals.css no longer hides sidebar"
    );
    assert!(
        drive_css.contains("styles/explorer-sidebar.css"),
        "drive.css loads explorer sidebar contract"
    );
    assert!(
        drive_css.find("styles/drive-mobile.css").or_assert("mobile css")
            < drive_css
                .find("styles/explorer-sidebar.css")
                .or_assert("explorer css"),
        "sidebar contract loads after narrow toolbar rules"
    );

    let frame = 360.0;
    let rail = rail_token as f64;
    let files = frame - rail;
    let old_files = frame - expanded_width as f64;
    let file_content = files - 24.0 * 2.0;
    assert_eq!(files + rail, frame);
    assert!(files / frame >= 0.6);
    assert!(file_content / frame >= 0.6);
    assert!(old_files / frame < 0.6);
    assert_eq!(files, 304.0);
    assert!(390.0 - rail >= 390.0 * 0.6);
}

#[test]
fn explorer_sidebar_controller_toggles_auto_collapses_and_remembers_preference() {
    let mut wide = SidebarController::new(1200.0, BTreeMap::new());
    assert_eq!(wide.state, "expanded");
    assert!(wide.aria_expanded);

    wide.toggle_click();
    assert_eq!(wide.state, "collapsed");
    assert!(!wide.aria_expanded);
    assert_eq!(
        wide.storage.get(STORE_KEY).map(String::as_str),
        Some("1"),
        "collapse persists wide preference"
    );
    assert_eq!(wide.i18n_title, "action-expand");
    assert_eq!(wide.title, "Expand");

    wide.toggle_click();
    assert_eq!(wide.state, "expanded");
    assert!(wide.aria_expanded);
    assert_eq!(wide.storage.get(STORE_KEY).map(String::as_str), Some("0"));

    wide.resize(360.0);
    assert_eq!(wide.state, "collapsed", "360px auto-collapses to icon rail");
    assert!(wide.app_narrow_class);
    assert!(!wide.aria_expanded);

    wide.toggle_click();
    assert_eq!(wide.state, "overlay");
    assert!(wide.aria_expanded);
    assert_eq!(
        wide.storage.get(STORE_KEY).map(String::as_str),
        Some("0"),
        "opening narrow overlay does not overwrite wide preference"
    );

    wide.toggle_click();
    assert_eq!(wide.state, "collapsed");

    wide.toggle_click();
    wide.escape();
    assert_eq!(wide.state, "collapsed", "Escape closes narrow overlay");
    assert!(wide.focus_on_toggle, "Escape returns focus to collapse control");

    wide.toggle_click();
    wide.outside_click(false);
    assert_eq!(wide.state, "collapsed", "clicking outside closes narrow overlay");

    wide.resize(1200.0);
    assert_eq!(wide.state, "expanded", "widening restores expanded preference");
    assert!(!wide.app_narrow_class);

    let mut stored = BTreeMap::new();
    stored.insert(STORE_KEY.to_string(), "1".to_string());
    let mut remembered = SidebarController::new(1200.0, stored);
    remembered.resize(360.0);
    remembered.resize(1200.0);
    assert_eq!(remembered.state, "collapsed", "widening restores collapsed preference");

    let mut born_narrow = SidebarController::new(360.0, BTreeMap::new());
    assert_eq!(born_narrow.state, "collapsed");
    assert!(born_narrow.app_narrow_class);
    assert!(!born_narrow.aria_expanded);
    born_narrow.toggle_click();
    assert_eq!(born_narrow.state, "overlay");
    assert_eq!(
        born_narrow.storage.get(STORE_KEY),
        None,
        "born-narrow overlay does not invent a wide preference"
    );
}
