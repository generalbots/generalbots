use super::support::{contains_all, suite};
fn escape_html(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}
fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
#[derive(Clone, Debug)]
struct Row {
    app: &'static str,
    kind: &'static str,
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    url: &'static str,
}
#[derive(Default)]
struct SearchState {
    query: String,
    results: Vec<Row>,
    app_filter: String,
    selected: i32,
    status: String,
    open: bool,
    display: &'static str,
    timer: Option<u32>,
    timer_delay: u32,
    fetches: Vec<(String, Option<String>)>,
    input_value: String,
}
impl SearchState {
    fn new() -> Self {
        SearchState { display: "none", selected: -1, ..SearchState::default() }
    }
    fn mount(&mut self) {
        self.selected = -1;
    }
    fn on_input(&mut self, value: &str) {
        self.input_value = value.to_string();
        let query = value.trim().to_string();
        self.timer = None;
        if query.chars().count() < 2 {
            self.close_panel();
            return;
        }
        self.timer = Some(1);
        self.timer_delay = 300;
    }
    fn flush_timers(&mut self, token: Option<&str>) {
        if let Some(_) = self.timer.take() {
            let query = self.input_value.trim().to_string();
            self.query = query.clone();
            let auth = token.map(|value| format!("Bearer {value}"));
            self.fetches
                .push((format!("/api/ui/search?q={}", encode_component(&query)), auth));
        }
    }
    fn render(&mut self, status: &str, results: Vec<Row>) {
        self.results = results;
        self.status = status.to_string();
        self.display = "block";
        self.open = true;
        self.selected = if self.results.is_empty() { -1 } else { 0 };
    }
    fn close_panel(&mut self) {
        self.open = false;
        self.display = "none";
    }
    fn dismiss(&mut self) {
        self.timer = None;
        self.query.clear();
        self.results.clear();
        self.app_filter.clear();
        self.selected = -1;
        self.close_panel();
        self.input_value.clear();
    }
    fn filtered(&self) -> Vec<&Row> {
        if self.app_filter.is_empty() {
            self.results.iter().collect()
        } else {
            self.results
                .iter()
                .filter(|row| row.app == self.app_filter.as_str())
                .collect()
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
enum OpenOutcome {
    WindowDeepLink { app: &'static str, person_id: &'static str, owner_id: &'static str },
    Orchestrator(&'static str),
    External(&'static str),
    None,
}
fn open_result(row: &Row, has_window_manager: bool, has_orchestrator: bool) -> OpenOutcome {
    if (row.kind == "person" || row.kind == "contact")
        && !row.id.is_empty()
        && has_window_manager
    {
        return OpenOutcome::WindowDeepLink {
            app: row.app,
            person_id: row.id,
            owner_id: "search",
        };
    }
    if has_orchestrator {
        return OpenOutcome::Orchestrator(row.kind);
    }
    OpenOutcome::External(row.url)
}
fn status_message(status: i32) -> &'static str {
    match status {
        401 => "Sign in to search across apps",
        403 => "You do not have access to these results.",
        other => {
            assert!(false, "unexpected status {other}");
            ""
        }
    }
}
#[test]
fn universal_search_mount_debounce_and_endpoint_contract() {
    let search = suite("js/gb-search.js");
    contains_all(&search, &[
        "if (window.GBUniversalSearch) return;",
        "window.GBUniversalSearch = {",
        "mount: mount,",
        "close: dismiss,",
        "hide: closePanel,",
        "var SEARCH_DEBOUNCE_MS = 300;",
        "var MIN_QUERY_LEN = 2;",
        "input.addEventListener(\"input\", onInput);",
        "input.addEventListener(\"keydown\", onKeyDown);",
        "clearTimeout(timer);",
        "if (q.length < MIN_QUERY_LEN) {",
        "timer = setTimeout(function () { doSearch(q); }, SEARCH_DEBOUNCE_MS);",
        "fetch(\"/api/ui/search?q=\" + encodeURIComponent(query), options)",
        "window.GBSession.fetch.bind(window.GBSession)",
        "credentials: \"same-origin\"",
        "scope === identityKey()",
        "window.addEventListener(\"gb:session:cleared\", dismiss)",
    ], "search mount/debounce");
    assert!(!search.contains("gb-access-token"), "search delegates credential access");
    let mut state = SearchState::new();
    state.mount();
    state.on_input("a");
    assert_eq!(state.timer, None, "short query schedules nothing");
    assert!(state.fetches.is_empty(), "short query never fetches");
    state.on_input("");
    assert_eq!(state.timer, None, "empty query schedules nothing");
    assert!(state.fetches.is_empty());
    state.on_input("termination notice");
    assert_eq!(state.timer, Some(1), "one debounce timer expected");
    assert_eq!(state.timer_delay, 300, "shipped debounce delay");
    state.flush_timers(Some("fixed-token"));
    assert_eq!(state.fetches.len(), 1);
    assert_eq!(state.fetches[0].0, "/api/ui/search?q=termination%20notice");
    assert_eq!(state.fetches[0].1.as_deref(), Some("Bearer fixed-token"));
}
#[test]
fn universal_search_grouping_deeplink_and_orchestrator_contract() {
    let search = suite("js/gb-search.js");
    contains_all(&search, &[
        "people: \"People\",",
        "drive: \"Drive\",",
        "person: \"Person\",",
        "file: \"File\",",
        "panel.id = \"gb-search-panel\";",
        "panel.className = \"gb-search-panel\";",
        "panel.style.display = \"none\";",
        "p.style.display = \"block\";",
        "class=\"gb-search-result",
        "class=\"gb-search-group\"",
        "node.onclick = function () {",
        "var index = parseInt(node.getAttribute(\"data-index\"), 10);",
        "window.WindowManager.openDeepLink(r.app, { person_id: r.id }, { ownerId: \"search\" });",
        "(r.type === \"person\" || r.type === \"contact\") &&",
        "if (window.GBUiOrchestrator) {",
        "window.GBUiOrchestrator.focusEntity(r);",
        "return;",
        "window.GBOpen.external(r.url);",
    ], "search render/open");
    let rows = vec![
        Row { app: "people", kind: "person", id: "p-1", title: "Ada Lovelace",
            subtitle: "ada@example.test", url: "/suite/people/people.html" },
        Row { app: "drive", kind: "file", id: "f-1", title: "Q3 variance.xlsx",
            subtitle: "/finance", url: "/suite/drive/drive.html" },
    ];
    let mut state = SearchState::new();
    state.mount();
    state.on_input("termination");
    state.flush_timers(Some("fixed-token"));
    state.render("", rows.clone());
    assert_eq!(state.display, "block");
    assert_eq!(state.results.len(), 2, "one clickable result per row");
    assert_eq!(state.results[0].title, "Ada Lovelace");
    assert!(state.results.iter().any(|row| row.app == "people"));
    assert!(state.results.iter().any(|row| row.app == "drive"));
    let person = open_result(&rows[0], true, false);
    assert_eq!(person, OpenOutcome::WindowDeepLink {
        app: "people", person_id: "p-1", owner_id: "search",
    });
    let file = open_result(&rows[1], true, true);
    assert_eq!(file, OpenOutcome::Orchestrator("file"));
    let external = open_result(&rows[1], false, false);
    assert_eq!(external, OpenOutcome::External("/suite/drive/drive.html"));
}
#[test]
fn universal_search_panel_escape_auth_and_stale_contract() {
    let search = suite("js/gb-search.js");
    contains_all(&search, &[
        "if (r.status === 401) {",
        "state.status = t(\"search-sign-in\", \"Sign in to search across apps\");",
        "if (r.status === 403) {",
        "state.status = t(\"search-denied\", \"You do not have access to these results.\");",
        "escapeHtml(t(\"search-no-results\", \"No results found\")) + \" '\" + escapeHtml(state.query)",
        "function escapeHtml(s)",
        "if (e.key === \"Escape\") {",
        "if (state.previewId) { state.previewId = null; renderResults(); return; }",
        "dismiss();",
        "if (panel) panel.style.display = \"none\";",
        "state.query = \"\";",
        "state.results = [];",
        "if (panel) panel.innerHTML = \"\";",
        "if (input) input.value = \"\";",
        "state.open = true;",
        "state.status = t(\"search-gone\", \"That result is no longer available.\");",
        "state.status = t(\"search-unavailable\", \"Search service unavailable\");",
    ], "search escape/states");
    let mut state = SearchState::new();
    state.mount();
    state.on_input("termination");
    state.flush_timers(Some("fixed-token"));
    state.render("", vec![Row { app: "people", kind: "person", id: "p-1",
        title: "Ada Lovelace", subtitle: "ada@example.test", url: "/suite/people/people.html" }]);
    assert_eq!(state.display, "block");
    state.dismiss();
    assert_eq!(state.display, "none", "Escape closes panel");
    assert!(state.query.is_empty());
    assert!(state.results.is_empty());
    assert!(state.input_value.is_empty());
    let mut unauthorized = SearchState::new();
    unauthorized.mount();
    unauthorized.on_input("termination");
    unauthorized.flush_timers(None);
    unauthorized.render(status_message(401), Vec::new());
    assert_eq!(unauthorized.display, "block", "401 hint visible");
    assert_eq!(unauthorized.status, "Sign in to search across apps");
    assert!(unauthorized.results.is_empty());
    assert!(status_message(401).contains("Sign in to search"));
    let marker = "<img src=x>";
    let html = format!("<p class=\"gb-search-empty\">No results found '{}'</p>", escape_html(marker));
    assert!(html.contains("&lt;img"));
    assert!(!html.contains(marker));
    let mut stale = SearchState::new();
    stale.mount();
    stale.on_input("termination");
    assert_eq!(stale.timer, Some(1), "first query schedules debounce");
    stale.on_input("t");
    assert_eq!(stale.timer, None, "short query clears pending timer");
    stale.flush_timers(Some("fixed-token"));
    assert!(stale.fetches.is_empty(), "stale query never reached API");
    assert_eq!(stale.input_value, "t", "input shows shortened query");
    assert!(!stale.open, "panel stays closed");
    let mut filtered = SearchState::new();
    filtered.results = vec![
        Row { app: "people", kind: "person", id: "p-1", title: "Ada", subtitle: "", url: "/people" },
        Row { app: "drive", kind: "file", id: "f-1", title: "Variance", subtitle: "", url: "/drive" },
    ];
    filtered.app_filter = "drive".to_string();
    assert_eq!(filtered.filtered().len(), 1);
    assert_eq!(filtered.filtered()[0].app, "drive");
}
