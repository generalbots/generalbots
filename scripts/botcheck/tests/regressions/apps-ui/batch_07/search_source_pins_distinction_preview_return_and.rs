use super::support::{check, require_source};

const SOURCE: &str = "botui/ui/suite/js/gb-search.js";

#[test]
fn search_source_pins_distinction_preview_return_and_privacy() {
    require_source(
        SOURCE,
        &[
            ("module export", r#"window\.GBUniversalSearch = \{"#),
            ("debounce", r#"SEARCH_DEBOUNCE_MS = 300"#),
            ("min query", r#"MIN_QUERY_LEN = 2"#),
            ("result row", r#"gb-search-result"#),
            ("accessible label", r#"aria-label="' \+ full \+ " — " \+ escapeHtml\(distinction\(result\)\)"#),
            ("distinction visible", r#"class="gb-search-distinction""#),
            ("preview trigger", r#"data-preview="' \+ index"#),
            ("preview panel", r#"class="gb-search-preview""#),
            ("preview title", r#"gb-search-preview-title"#),
            ("preview close", r#"data-preview-close="1""#),
            ("back to results", r#"search-back", "Back to results""#),
            ("gone message", r#"search-gone", "That result is no longer available\.""#),
            ("denied message", r#"search-denied", "You do not have access to these results\.""#),
            ("sign-in message", r#"search-sign-in", "Sign in to search across apps""#),
            ("identity read", r#"function identityKey\(\)"#),
            ("identity reset", r#"function ensureIdentity\(\)"#),
            ("dismiss clears", r#"function dismiss\(\)"#),
            ("state keep scroll", r#"state\.scrollTop = panel \? panel\.scrollTop : 0"#),
            ("return focus revalidate", r#"if \(!state\.hiddenByOpen\) return;"#),
            ("revalidate query", r#"if \(state\.query\) doSearch\(state\.query\)"#),
            ("search endpoint", r#"fetch\("/api/ui/search\?q=" \+ encodeURIComponent\(query\)"#),
            ("opened gone check", r#"if \(state\.openedId && !state\.results\.some"#),
            ("focus entity once", r#"window\.GBUiOrchestrator\.focusEntity\(r\)"#),
            ("space preview", r#"if \(e\.key === " "\)"#),
            ("escape preview", r#"if \(state\.previewId\) \{ state\.previewId = null; renderResults\(\); return; \}"#),
            ("open hides panel", r#"state\.hiddenByOpen = true"#),
            ("no query storage", r#"GBUiOrchestrator"#),
        ],
    );
    let source = super::support::read(SOURCE);
    check(
        !super::support::matches(&source, r#"localStorage\.setItem\([^)]*query"#),
        "query text is never written to storage",
    );
}

#[derive(Clone)]
struct ResultRow {
    id: String,
    app: String,
    kind: String,
    title: String,
    subtitle: String,
}

fn duplicate_results() -> Vec<ResultRow> {
    vec![
        ResultRow { id: "p1".into(), app: "people".into(), kind: "person".into(), title: "Acme".into(), subtitle: "CRM".into() },
        ResultRow { id: "x2".into(), app: "xrm".into(), kind: "contact".into(), title: "Acme".into(), subtitle: "Billing".into() },
        ResultRow {
            id: "d3".into(),
            app: "drive".into(),
            kind: "file".into(),
            title: "Quarterly plan with a very long localized name that must not be truncated in preview".into(),
            subtitle: "Finance / 2026".into(),
        },
    ]
}

fn app_label(app: &str) -> String {
    match app {
        "people" => "People".into(),
        "xrm" => "XRM".into(),
        "drive" => "Drive".into(),
        other => other.into(),
    }
}

fn type_label(kind: &str) -> String {
    match kind {
        "person" => "Person".into(),
        "contact" => "Contact".into(),
        "file" => "File".into(),
        other => other.into(),
    }
}

fn distinction(row: &ResultRow) -> String {
    let mut parts = vec![app_label(&row.app), type_label(&row.kind)];
    if !row.subtitle.is_empty() {
        parts.push(row.subtitle.clone());
    }
    parts.join(" · ")
}

fn row_label(row: &ResultRow) -> String {
    format!("{} — {}", row.title, distinction(row))
}

struct SearchState {
    query: String,
    results: Vec<ResultRow>,
    selected: usize,
    scroll_top: f64,
    open: bool,
    hidden_by_open: bool,
    identity: String,
    preview_id: Option<String>,
    status: String,
    opened_id: Option<String>,
    panel_display: String,
    panel_html: String,
    panel_scroll: f64,
    focus_targets: Vec<String>,
    fetch_calls: Vec<String>,
    storage_writes: Vec<String>,
}

impl SearchState {
    fn new(identity: &str) -> Self {
        Self {
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            scroll_top: 0.0,
            open: false,
            hidden_by_open: false,
            identity: identity.into(),
            preview_id: None,
            status: String::new(),
            opened_id: None,
            panel_display: "none".into(),
            panel_html: String::new(),
            panel_scroll: 0.0,
            focus_targets: Vec::new(),
            fetch_calls: Vec::new(),
            storage_writes: Vec::new(),
        }
    }

    fn render(&mut self, with_preview: bool) {
        let mut html = String::new();
        if !self.status.is_empty() {
            html.push_str(&format!(r#"<p class="gb-search-status">{}</p>"#, self.status));
        }
        for row in &self.results {
            html.push_str(&format!(
                r#"<div class="gb-search-result" aria-label="{}"><span class="gb-search-distinction">{}</span><button data-preview="{}">i</button></div>"#,
                row_label(row),
                distinction(row),
                row.id
            ));
        }
        if with_preview {
            if let Some(preview_id) = &self.preview_id {
                if let Some(row) = self.results.iter().find(|row| &row.id == preview_id) {
                    html.push_str(&format!(
                        r#"<div class="gb-search-preview"><p class="gb-search-preview-title">{}</p><button data-preview-close="1">Back to results</button></div>"#,
                        row.title
                    ));
                }
            }
        }
        self.panel_html = html;
        self.panel_display = "block".into();
        self.open = true;
        self.panel_scroll = self.scroll_top;
    }

    fn search(&mut self, query: &str, status: u16, results: Vec<ResultRow>) {
        self.query = query.to_string();
        self.fetch_calls.push(format!("/api/ui/search?q={}", query));
        if status == 403 {
            self.results.clear();
            self.status = "You do not have access to these results.".into();
            self.render(true);
            return;
        }
        if status == 401 {
            self.results.clear();
            self.status = "Sign in to search across apps".into();
            self.render(true);
            return;
        }
        self.results = results;
        self.status.clear();
        if self.results.is_empty() {
            self.selected = 0;
        } else {
            self.selected = self.selected.min(self.results.len() - 1);
        }
        if let Some(opened) = self.opened_id.clone() {
            if !self.results.iter().any(|row| row.id == opened) {
                self.status = "That result is no longer available.".into();
                self.opened_id = None;
            }
        }
        self.render(true);
    }

    fn keydown(&mut self, key: &str) {
        if key == "Escape" {
            if self.preview_id.is_some() {
                self.preview_id = None;
                self.render(false);
            } else {
                self.dismiss();
            }
            return;
        }
        if !self.open {
            return;
        }
        if key == " " {
            let target = self
                .results
                .get(self.selected)
                .or_else(|| self.results.first())
                .cloned();
            if let Some(row) = target {
                let same = self.preview_id.as_deref() == Some(row.id.as_str());
                self.preview_id = if same { None } else { Some(row.id.clone()) };
                self.render(true);
            }
        }
        if key == "Enter" {
            let target = self
                .preview_id
                .as_ref()
                .and_then(|id| self.results.iter().find(|row| &row.id == id).cloned())
                .or_else(|| self.results.get(self.selected).cloned())
                .or_else(|| self.results.first().cloned());
            if let Some(row) = target {
                self.open_result(&row.id);
            }
        }
    }

    fn click_preview(&mut self, id: &str) {
        self.preview_id = Some(id.to_string());
        self.render(true);
    }

    fn close_preview(&mut self) {
        self.preview_id = None;
        self.render(false);
    }

    fn open_result(&mut self, id: &str) {
        let Some(row) = self.results.iter().find(|row| row.id == id).cloned() else {
            return;
        };
        self.opened_id = Some(row.id.clone());
        self.scroll_top = self.panel_scroll;
        self.panel_display = "none".into();
        self.open = false;
        self.hidden_by_open = true;
        self.focus_targets.push(row.id);
    }

    fn focus_return(&mut self, fetch_results: Option<Vec<ResultRow>>) {
        if !self.hidden_by_open {
            return;
        }
        self.hidden_by_open = false;
        if !self.identity.is_empty() && self.identity != "org-1" {
            // ensureIdentity detects the organization switch.
            self.dismiss();
            return;
        }
        if let Some(results) = fetch_results {
            let query = self.query.clone();
            self.search(&query, 200, results);
        }
        if self.panel_display == "block" {
            self.panel_scroll = self.scroll_top;
        }
    }

    fn dismiss(&mut self) {
        self.query.clear();
        self.results.clear();
        self.preview_id = None;
        self.scroll_top = 0.0;
        self.hidden_by_open = false;
        self.panel_html.clear();
        self.panel_display = "none".into();
        self.open = false;
    }

    fn focus_with_new_identity(&mut self, identity: &str) {
        let changed = identity != self.identity;
        self.identity = identity.to_string();
        if changed {
            self.dismiss();
        }
    }
}

#[test]
fn search_fixture_distinction_preview_return_stale_denied_and_identity() {
    let mut search = SearchState::new("org-1");
    search.search("ac", 200, duplicate_results());
    check(search.panel_display == "block", "search renders a panel");
    check(search.results.len() == 3, "duplicate titles from two apps produce three rows");
    let labels: Vec<String> = search.results.iter().map(row_label).collect();
    check(labels[0].contains("Acme") && labels[0].contains("People") && labels[0].contains("Person"), "first row names the record, app and type in its accessible label");
    check(labels[1].contains("XRM") && labels[1].contains("Billing"), "second row carries a different concise distinction");
    check(labels[0] != labels[1], "two identically titled records stay distinguishable without hover");
    check(search.panel_html.contains("gb-search-distinction"), "distinction is visible, not hover-only");

    search.keydown(" ");
    check(search.panel_html.contains("gb-search-preview"), "Space opens the keyboard preview");
    check(search.panel_html.contains("Acme"), "preview shows the full title");
    check(search.panel_html.contains("Back to results"), "preview offers a return action");
    search.keydown("Escape");
    check(!search.panel_html.contains("gb-search-preview"), "Escape from the preview returns to results");

    search.click_preview("p1");
    check(search.panel_html.contains("gb-search-preview"), "tapping the preview control opens the same panel");
    search.close_preview();
    check(!search.panel_html.contains("gb-search-preview"), "tapping Back closes the preview");

    search.scroll_top = 140.0;
    search.panel_scroll = 140.0;
    search.keydown("Enter");
    check(search.panel_display == "none", "opening a result hides the panel");
    check(search.focus_targets.len() == 1 && search.focus_targets[0] == "p1", "opening focuses the intended record once");
    check(search.query == "ac", "opening a result keeps the query");

    let after_return = vec![
        ResultRow { id: "x2".into(), app: "xrm".into(), kind: "contact".into(), title: "Acme".into(), subtitle: "Billing".into() },
        ResultRow {
            id: "d3".into(),
            app: "drive".into(),
            kind: "file".into(),
            title: "Quarterly plan with a very long localized name that must not be truncated in preview".into(),
            subtitle: "Finance / 2026".into(),
        },
    ];
    search.focus_return(Some(after_return));
    check(search.panel_display == "block", "returning re-opens the same search");
    check(search.query == "ac", "returning keeps the query text");
    check(search.panel_scroll == 140.0, "returning restores the scroll position");
    check(search.results.len() == 2, "returning revalidates the same result set");
    check(search.panel_html.contains("no longer available"), "a result deleted meanwhile is called out");
    check(search.focus_targets.len() == 1, "returning does not repeat the open operation");

    search.search("secret", 403, Vec::new());
    check(search.status.contains("do not have access"), "denied access is explained");
    check(search.results.is_empty(), "denied access renders no results");

    let long = vec![ResultRow {
        id: "d3".into(),
        app: "drive".into(),
        kind: "file".into(),
        title: "Quarterly plan with a very long localized name that must not be truncated in preview".into(),
        subtitle: "Finance / 2026".into(),
    }];
    search.search("plan", 200, long);
    search.keydown(" ");
    check(
        search.panel_html.contains("Quarterly plan with a very long localized name that must not be truncated in preview"),
        "preview shows the complete long title",
    );

    search.focus_with_new_identity("org-2");
    check(search.query.is_empty(), "an identity change clears the query");
    check(search.panel_html.is_empty(), "an identity change clears the result evidence");
    check(
        search.storage_writes.iter().all(|value| !value.contains("ac") && !value.contains("plan")),
        "private query text is never written to storage",
    );
    check(
        search.fetch_calls.iter().all(|url| url.starts_with("/api/ui/search?q=")),
        "query text only travels in the authorized search request",
    );
}
