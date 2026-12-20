use super::support::{require_absent, require_match, suite};

const SOURCE: &str = "fraud/fraud.js";

#[derive(Clone, Debug)]
struct Tab {
    name: &'static str,
    active: bool,
    panel_active: bool,
}

#[derive(Clone, Debug)]
struct Window {
    tabs: Vec<Tab>,
    modal_active: bool,
}

impl Window {
    fn new() -> Self {
        Self {
            tabs: vec![
                Tab {
                    name: "transactions",
                    active: true,
                    panel_active: true,
                },
                Tab {
                    name: "rules",
                    active: false,
                    panel_active: false,
                },
            ],
            modal_active: false,
        }
    }

    fn click_tab(&mut self, name: &str) {
        for tab in &mut self.tabs {
            tab.active = false;
            tab.panel_active = false;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.name == name) {
            tab.active = true;
            tab.panel_active = true;
        }
    }

    fn tab(&self, name: &str) -> &Tab {
        match self.tabs.iter().find(|tab| tab.name == name) {
            Some(tab) => tab,
            None => {
                assert!(false, "tab exists: {name}");
                loop {}
            }
        }
    }

    fn click_close(&mut self) {
        self.modal_active = false;
    }
}

#[test]
fn fraud_source_scopes_tab_and_modal_work_to_the_owning_window() {
    let source = suite(SOURCE);
    require_match(
        &source,
        r#"function appScope\(el\)\s*\{\s*return \(el && el\.closest &&\s*\(el\.closest\('\[data-app-id\], \[data-gb-window-app\], \[id\^="window-body-"\], \.gb-app'\)\)\) \|\| document;"#,
        "appScope resolves the closest app window",
    );
    require_match(
        &source,
        r"const fraudRoot = appScope\(document\.currentScript\);",
        "each loaded module keeps its own root",
    );
    require_match(
        &source,
        r"fraudRoot\.querySelectorAll\('\.tab'\)\.forEach",
        "tabs are bound inside the owning root",
    );
    require_match(
        &source,
        r"fraudRoot\.querySelectorAll\('\.tab'\)\.forEach\(t => t\.classList\.remove\('active'\)\)",
        "tab switching resets only that window's tabs",
    );
    require_match(
        &source,
        r"fraudRoot\.querySelectorAll\('\.tab-panel'\)\.forEach",
        "tab panels are toggled inside the owning root",
    );
    require_match(
        &source,
        r"const panel = fraudRoot\.querySelector\(`#panel-\$\{tab\.dataset\.tab\}`\)",
        "panel lookup stays inside the owning root",
    );
    require_match(
        &source,
        r"fraudRoot\.querySelectorAll\('\[data-close\]'\)\.forEach",
        "close controls are bound inside the owning root",
    );
    require_match(
        &source,
        r"const modal = fraudRoot\.querySelector\(`#\$\{btn\.dataset\.close\}`\)",
        "modal dismissal resolves the modal inside the owning root",
    );
    require_match(
        &source,
        r"fraudRoot\.querySelectorAll\('\.modal-overlay'\)\.forEach",
        "overlay dismissal is bound inside the owning root",
    );

    require_absent(
        &source,
        r#"document\.querySelectorAll\(['"]\.tab['"]"#,
        "no global tab binding",
    );
    require_absent(
        &source,
        r#"document\.querySelectorAll\(['"]\.tab-panel['"]"#,
        "no global panel lookup",
    );
    require_absent(
        &source,
        r#"document\.querySelectorAll\(['"]\[data-close\]['"]"#,
        "no global close binding",
    );
    require_absent(
        &source,
        r#"document\.querySelectorAll\(['"]\.modal-overlay['"]"#,
        "no global overlay binding",
    );
}

#[test]
fn multi_window_fixture_keeps_sibling_window_state_untouched() {
    let mut window_a = Window::new();
    let mut window_b = Window::new();

    assert!(window_a.tab("transactions").active, "window A starts on transactions");
    assert!(window_b.tab("transactions").active, "window B starts on transactions");

    window_b.click_tab("rules");

    assert!(window_b.tab("rules").active, "B rule tab became active");
    assert!(!window_b.tab("transactions").active, "B transactions tab deactivated");
    assert!(window_b.tab("rules").panel_active, "B rules panel shown");
    assert!(!window_b.tab("transactions").panel_active, "B transactions panel hidden");

    assert!(window_a.tab("transactions").active, "A transactions tab stayed active");
    assert!(!window_a.tab("rules").active, "A rule tab was not activated");
    assert!(window_a.tab("transactions").panel_active, "A transactions panel stayed shown");
    assert!(!window_a.tab("rules").panel_active, "A rules panel was not shown");

    window_a.modal_active = true;
    window_b.modal_active = true;
    window_b.click_close();

    assert!(!window_b.modal_active, "B modal dismissed by its own close button");
    assert!(window_a.modal_active, "A modal stayed open after B was dismissed");
}
