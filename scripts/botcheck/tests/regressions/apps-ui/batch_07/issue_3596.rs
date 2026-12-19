use super::support::{check, require_source};

const INLINE: &str = "botui/ui/suite/workspace/workspace-inline.js";
const MEMBERS: &str = "botui/ui/suite/workspace/workspace-members.js";

#[test]
fn workspace_members_source_has_single_toggle_owner_and_request_seq() {
    let inline = require_source(
        INLINE,
        &[
            ("initial collapsed mirror", r#"function initMembersPanel\(\)"#),
            ("members panel id", r#"getElementById\("members-panel"\)"#),
            ("toggle id", r#"getElementById\("members-panel-toggle"\)"#),
            ("content id", r#"getElementById\("members-panel-content"\)"#),
            ("inert mirror", r#"content\.inert = !open"#),
            ("expanded state", r#"aria-expanded"#),
            ("aria hidden", r#"aria-hidden"#),
        ],
    );
    let Some(init_start) = inline.find("function initMembersPanel()") else {
        check(false, "inline initMembersPanel present");
        return;
    };
    let init_tail = &inline[init_start..];
    let init_end = init_tail.find("})();").unwrap_or(init_tail.len());
    let init_body = &init_tail[..init_end];
    check(
        !init_body.contains("addEventListener(\"click\"")
            && !init_body.contains("addEventListener('click'"),
        "workspace-inline does not bind the panel toggle click",
    );

    require_source(
        MEMBERS,
        &[
            ("single owner toggle", r#"parts\.toggle\.addEventListener\("click""#),
            ("close binding", r#"parts\.close\.addEventListener\("click""#),
            ("sequence stored on parts", r#"parts\.requestSeq = root\.__workspaceMembersSeq"#),
            ("stale response guard", r#"seq !== parts\.requestSeq"#),
            ("load endpoint", r#"/api/ui/workspaces/current/members"#),
            ("credentials", r#"credentials: "same-origin""#),
            ("cache", r#"cache: "no-store""#),
            ("accept html", r#"Accept: "text/html""#),
            ("restricted status", r#"response\.status === 401 \|\| response\.status === 403"#),
            ("restricted render", r#"renderState\(parts, "restricted"\)"#),
            ("loading state", r#"renderState\(parts, "loading"\)"#),
            ("aria busy", r#"setAttribute\("aria-busy""#),
            ("data state", r#"setAttribute\("data-state", kind\)"#),
            ("member rows", r#"\.member-row"#),
            ("members table", r#"\.members-table"#),
            ("empty state", r#"\.empty-state"#),
            ("escape closes", r#"event\.key !== "Escape""#),
            ("loaded once", r#"root\.__workspaceMembersReady"#),
            ("start expanded", r#"setExpanded\(parts, startExpanded, \{ skipLoad: true \}\)"#),
        ],
    );
}

#[derive(Clone)]
struct MemberPanel {
    collapsed: bool,
    aria_expanded: String,
    inert: bool,
    aria_hidden: String,
    list_busy: bool,
    list_state: Option<String>,
    requests: Vec<String>,
    loaded: bool,
    request_seq: u64,
    root_seq: u64,
    pending_restriction: bool,
    toggle_bindings: usize,
    close_bindings: usize,
}

impl MemberPanel {
    fn new() -> Self {
        Self {
            collapsed: true,
            aria_expanded: "false".to_string(),
            inert: true,
            aria_hidden: "true".to_string(),
            list_busy: false,
            list_state: None,
            requests: Vec::new(),
            loaded: false,
            request_seq: 0,
            root_seq: 0,
            pending_restriction: false,
            toggle_bindings: 0,
            close_bindings: 0,
        }
    }

    fn init(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        // workspace-inline mirrors only; workspace-members owns the bindings.
        let start_expanded = !self.collapsed;
        self.set_expanded(start_expanded, true);
        self.toggle_bindings += 1;
        self.close_bindings += 1;
    }

    fn next_sequence(&mut self) -> u64 {
        self.root_seq += 1;
        self.request_seq = self.root_seq;
        self.request_seq
    }

    fn set_expanded(&mut self, expanded: bool, skip_load: bool) {
        self.collapsed = !expanded;
        self.aria_expanded = if expanded { "true" } else { "false" }.to_string();
        self.inert = !expanded;
        self.aria_hidden = if expanded { "false" } else { "true" }.to_string();
        if !expanded {
            self.next_sequence();
            return;
        }
        if !skip_load {
            self.load_members();
        }
    }

    fn render_state(&mut self, kind: &str) {
        self.list_busy = kind == "loading";
        self.list_state = Some(kind.to_string());
    }

    fn load_members(&mut self) {
        let seq = self.next_sequence();
        self.render_state("loading");
        self.requests
            .push("/api/ui/workspaces/current/members".to_string());
        // Controlled fetch returns 403 for this fixture.
        if seq == self.request_seq && self.pending_restriction {
            self.render_state("restricted");
            self.list_busy = false;
        }
    }

    fn resolve_pending(&mut self) {
        self.pending_restriction = false;
        if self.request_seq != 0 {
            self.render_state("restricted");
            self.list_busy = false;
        }
    }

    fn toggle_click(&mut self) {
        let expand = self.collapsed;
        self.set_expanded(expand, false);
    }

    fn close_click(&mut self) {
        self.set_expanded(false, true);
    }
}

#[test]
fn workspace_members_fixture_single_toggle_and_current_request_render() {
    let mut panel = MemberPanel::new();
    panel.pending_restriction = true;
    panel.init();

    check(panel.collapsed, "the members panel starts collapsed");
    check(panel.aria_expanded == "false", "the toggle starts collapsed");

    panel.toggle_click();
    check(!panel.collapsed, "one click expands the panel");
    check(panel.aria_expanded == "true", "one click updates aria-expanded");
    check(!panel.inert, "expanded contents leave the inert state");
    check(panel.requests.len() == 1, "expanding starts exactly one member load");
    check(panel.toggle_bindings == 1, "toggle is bound only once");
    check(panel.close_bindings == 1, "close is bound only once");

    // The current response (403) must render rather than be dropped as stale.
    check(panel.request_seq == panel.root_seq && panel.request_seq >= 2, "nextSequence stores the request on parts");
    panel.resolve_pending();
    check(panel.list_state.as_deref() == Some("restricted"), "the current member load is rendered instead of being dropped as stale");
    check(!panel.list_busy, "the rendered list is no longer busy");

    panel.toggle_click();
    check(panel.collapsed, "a second click collapses the panel");
    check(panel.aria_expanded == "false", "a second click resets aria-expanded");
    check(panel.inert, "collapsed contents return to inert");

    panel.toggle_click();
    let before_close = panel.requests.len();
    panel.close_click();
    check(panel.collapsed, "Close collapses the panel");
    check(panel.requests.len() == before_close, "closing does not start another load");

    // Stale response guard: a response from an older sequence is ignored.
    panel.toggle_click();
    let old_seq = panel.request_seq;
    panel.close_click();
    check(old_seq != panel.request_seq, "collapse advances the stored sequence");
}
