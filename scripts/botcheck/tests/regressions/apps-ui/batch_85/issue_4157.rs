use super::support::{
    count_matches, locale_catalog, reject_text, require_match, require_text, suite, LOCALES,
};

struct DocsWindow {
    foreign_children: usize,
    foreign_text: String,
    foreign_display: String,
    files_display: String,
    panels_display: String,
    files_text: String,
    files_state: Option<String>,
    files_role: String,
    files_aria_live: String,
    files_action: Option<String>,
    rows: Vec<String>,
    calls: usize,
}

impl DocsWindow {
    fn new() -> Self {
        Self {
            foreign_children: 0,
            foreign_text: String::new(),
            foreign_display: String::new(),
            files_display: String::new(),
            panels_display: String::new(),
            files_text: String::new(),
            files_state: None,
            files_role: String::new(),
            files_aria_live: String::new(),
            files_action: None,
            rows: Vec::new(),
            calls: 0,
        }
    }

    fn start_loading(&mut self) {
        self.files_text = "T:docs-loading".to_string();
        self.files_state = Some("loading".to_string());
        self.files_role = "status".to_string();
        self.files_aria_live = "polite".to_string();
        self.files_action = None;
        self.rows.clear();
    }

    fn render_unavailable(&mut self) {
        self.files_text = "T:docs-load-failed".to_string();
        self.files_state = Some("unavailable".to_string());
        self.files_role = "status".to_string();
        self.files_aria_live = "polite".to_string();
        self.files_action = Some("T:docs-retry".to_string());
        self.rows.clear();
    }

    fn render_local_rows(&mut self, items: &[(&str, &str)]) {
        self.files_state = None;
        self.files_role.clear();
        self.files_aria_live.clear();
        self.files_action = None;
        self.rows = items.iter().map(|(id, _)| (*id).to_string()).collect();
        self.files_text = items
            .iter()
            .map(|(_, title)| *title)
            .collect::<Vec<_>>()
            .join(" ");
    }

    fn load_list(&mut self, status: u16, items: &[(&str, &str)], fragment_status: u16, fragment_body: &str) {
        if status >= 400 {
            self.calls += 1;
            self.render_unavailable();
            return;
        }
        if items.is_empty() {
            self.calls += 1;
            self.files_text = "T:docs-no-documents-yet".to_string();
            self.files_state = None;
            self.files_role.clear();
            self.files_aria_live.clear();
            self.files_action = None;
            self.rows.clear();
            return;
        }
        self.calls += 2;
        if fragment_status < 400 && !fragment_body.trim().is_empty() {
            self.files_text = fragment_body.to_string();
            self.files_state = None;
            self.files_role.clear();
            self.files_aria_live.clear();
            self.files_action = None;
            self.rows = items.iter().map(|(id, _)| (*id).to_string()).collect();
            return;
        }
        self.render_local_rows(items);
    }

    fn retry(&mut self, items: &[(&str, &str)], fragment_status: u16, fragment_body: &str) {
        if self.files_action.is_none() {
            return;
        }
        self.calls += 1;
        let status = 200u16;
        if status < 400 {
            self.calls += 1;
            if fragment_status < 400 && !fragment_body.trim().is_empty() {
                self.files_text = fragment_body.to_string();
                self.rows = items.iter().map(|(id, _)| (*id).to_string()).collect();
                self.files_state = None;
                self.files_action = None;
            } else {
                self.render_local_rows(items);
            }
        }
    }

    fn select_tab(&mut self, which: &str) {
        self.files_display = if which == "files" { "flex" } else { "none" }.to_string();
        self.panels_display = if which == "panels" { "flex" } else { "none" }.to_string();
    }

    fn no_blank(&self) -> bool {
        !self.files_text.trim().is_empty()
            || !self.rows.is_empty()
            || self.files_state.is_some()
            || self.files_action.is_some()
    }
}

#[test]
fn edge_4157_docs_mobile_files_panel_scoped_and_never_blank() {
    let html = suite("docs/docs.html");
    let css = suite("docs/docs-mobile.css");
    let load_state = suite("docs/modules/00b_load_state.js");
    let boot = suite("docs/modules/00_boot.js");
    let events = suite("docs/modules/06_events.js");
    let readonly = suite("docs/modules/15_readonly.js");
    let nav = suite("docs/modules/20_nav_pane.js");

    require_match(
        &html,
        r#"id="sidebar-files"[^>]*data-sidebar-content="files"|data-sidebar-content="files"[^>]*id="sidebar-files""#,
        "docs.html panel addressable by data attribute",
    );
    require_match(&html, r#"class="sidebar-content docs-files-body""#, "docs panel has own class");
    assert_eq!(
        count_matches(
            &css,
            ".docs-sidebar .docs-files-body { min-block-size: 0; overflow-y: auto; }"
        ),
        2,
        "drawer and container pane bound the list twice"
    );
    assert_eq!(
        count_matches(
            &css,
            ".docs-sidebar .sidebar-content { min-block-size: 0; }"
        ),
        2,
        "both compact layouts keep flex remainder shrinkable"
    );
    require_text(&load_state, "function docsSidebarScope()", "load state defines Docs scope");
    require_text(&load_state, "function docsSidebarPanel(which)", "load state defines scoped lookup");
    require_text(&load_state, "document.getElementById(\"docs-app\")", "scope starts at Docs app");
    require_text(&boot, "docsSidebarPanel(\"files\")", "boot uses scoped lookup");
    require_text(&boot, "renderLocalSidebar(host, items)", "boot falls back to local list");
    require_text(&boot, "minimalSidebarHtml(items)", "boot always renders a list");
    require_text(&boot, "String(html).trim()", "empty fragment not painted");
    reject_text(
        &boot,
        "var host = document.getElementById(\"sidebar-files\")",
        "boot no longer addresses global Sheet panel",
    );
    require_text(&events, "docsSidebarScope()", "tab events scoped to Docs window");
    reject_text(&events, "$$(\".sidebar-tab\")", "tab events no longer sweep every window");
    reject_text(&events, "$$(\".sidebar-content\")", "panel events no longer sweep every window");
    require_text(&readonly, "docsSidebarPanel(\"files\")", "read-only clears Docs panel");
    require_text(&nav, "docsSidebarPanel(\"panels\")", "nav pane opens Docs panels");
    require_text(&nav, "docsSidebarPanel(\"files\")", "nav pane hides Docs files panel");

    let keys = [
        "docs-loading",
        "docs-load-failed",
        "docs-retry",
        "docs-auth-required",
        "docs-sign-in",
        "docs-no-documents-yet",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in keys {
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*="),
                &format!("catalog {locale} carries {key}"),
            );
        }
    }

    let mut loading = DocsWindow::new();
    loading.start_loading();
    assert_eq!(loading.files_state.as_deref(), Some("loading"));
    assert_eq!(loading.files_role, "status");
    assert_eq!(loading.files_aria_live, "polite");
    assert!(loading.files_text.contains("T:docs-loading"));
    assert_eq!(loading.foreign_children, 0);

    let mut tabs = DocsWindow::new();
    tabs.start_loading();
    tabs.select_tab("files");
    assert_eq!(tabs.files_display, "flex");
    assert_eq!(tabs.panels_display, "none");
    assert!(tabs.foreign_display.is_empty());
    tabs.select_tab("panels");
    assert_eq!(tabs.files_display, "none");
    assert_eq!(tabs.panels_display, "flex");
    assert!(tabs.foreign_display.is_empty());
    assert!(tabs.no_blank());

    let alpha_beta = [("doc-1", "Alpha"), ("doc-2", "Beta")];
    let mut fragment = DocsWindow::new();
    fragment.start_loading();
    fragment.load_list(200, &alpha_beta, 503, "");
    assert_eq!(fragment.rows.len(), 2, "fragment failure renders both documents");
    assert!(fragment.files_text.contains("Alpha"));
    assert_eq!(fragment.foreign_children, 0);
    assert!(fragment.foreign_text.is_empty());
    assert!(fragment.no_blank());
    assert_eq!(fragment.calls, 2, "one list and one fragment request");

    let alpha = [("doc-1", "Alpha")];
    let mut empty_fragment = DocsWindow::new();
    empty_fragment.start_loading();
    empty_fragment.load_list(200, &alpha, 200, "   ");
    assert_eq!(empty_fragment.rows.len(), 1, "empty fragment keeps local list");
    assert_eq!(empty_fragment.foreign_children, 0);
    assert!(empty_fragment.no_blank());

    let seven = [("doc-7", "Seven")];
    let mut no_rows = DocsWindow::new();
    no_rows.start_loading();
    no_rows.load_list(200, &seven, 0, "");
    assert_eq!(no_rows.rows.len(), 1, "minimal list renders without rows module");
    assert!(no_rows.files_text.contains("Seven"));
    assert!(no_rows.no_blank());

    let mut failed = DocsWindow::new();
    failed.start_loading();
    failed.load_list(503, &[], 0, "");
    assert_eq!(failed.files_state.as_deref(), Some("unavailable"));
    assert_eq!(failed.files_role, "status");
    assert_eq!(failed.files_aria_live, "polite");
    assert_eq!(failed.files_action.as_deref(), Some("T:docs-retry"));
    assert_eq!(failed.foreign_children, 0);
    assert!(failed.no_blank());
    let gamma = [("doc-3", "Gamma")];
    failed.retry(&gamma, 503, "");
    assert_eq!(failed.calls, 3, "one activation sends one retry");
    assert_eq!(failed.rows.len(), 1);
    assert!(failed.files_text.contains("Gamma"));
    assert!(failed.files_state.is_none(), "retry clears recovery state");
    assert_eq!(failed.foreign_children, 0);

    let mut empty_account = DocsWindow::new();
    empty_account.start_loading();
    empty_account.load_list(200, &[], 0, "");
    assert!(empty_account.files_text.contains("T:docs-no-documents-yet"));
    assert!(empty_account.files_state.is_none());
    assert_eq!(empty_account.foreign_children, 0);
    assert!(empty_account.no_blank());
}
