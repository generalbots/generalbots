use super::support::{require_match, require_text, suite};
const SIGN_IN_BASE: &str = "http://localhost:5000";
const DOC_HREF: &str = "http://localhost:3000/docs?app=docs";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureKind {
    Auth,
    Unavailable,
    NotFound,
}
impl FailureKind {
    fn as_str(self) -> &'static str {
        match self {
            FailureKind::Auth => "auth",
            FailureKind::Unavailable => "unavailable",
            FailureKind::NotFound => "notFound",
        }
    }
}
fn failure_kind(status: Option<u16>) -> FailureKind {
    match status {
        Some(401) | Some(403) => FailureKind::Auth,
        Some(404) => FailureKind::NotFound,
        _ => FailureKind::Unavailable,
    }
}
fn failure_of(kind: Option<FailureKind>) -> FailureKind {
    match kind {
        Some(FailureKind::Auth) => FailureKind::Auth,
        Some(FailureKind::NotFound) => FailureKind::NotFound,
        _ => FailureKind::Unavailable,
    }
}
fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || byte == b'-'
            || byte == b'_'
            || byte == b'.'
            || byte == b'~';
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
fn decode_component(text: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let raw = &text[index + 1..index + 3];
            let value = u8::from_str_radix(raw, 16)
                .map_err(|error| format!("bad escape {raw}: {error}"))?;
            out.push(value);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|error| format!("bad utf8: {error}"))
}
fn sign_in_return_url(base: &str, href: &str, wanted: &str) -> String {
    if href.is_empty() {
        return format!("{base}?redirect={}", encode_component("/"));
    }
    let mut target = href.to_string();
    let has_id = href.contains("?id=") || href.contains("&id=");
    if !wanted.is_empty() && !has_id {
        let joiner = if href.contains('?') { '&' } else { '?' };
        target.push(joiner);
        target.push_str("id=");
        target.push_str(&encode_component(wanted));
    }
    format!("{base}?redirect={}", encode_component(&target))
}
#[derive(Clone, Debug)]
struct RecoveryAction {
    tag: &'static str,
    kind: Option<&'static str>,
    label: String,
    href: Option<String>,
    min_height: &'static str,
}
#[derive(Clone, Debug)]
struct Recovery {
    kind: &'static str,
    role: &'static str,
    aria_live: &'static str,
    message: String,
    action: Option<RecoveryAction>,
}
fn render_state(
    kind: &str,
    href: &str,
    wanted: &str,
) -> Recovery {
    match kind {
        "loading" => Recovery {
            kind: "loading",
            role: "status",
            aria_live: "polite",
            message: "T:docs-loading".to_string(),
            action: None,
        },
        "auth" => Recovery {
            kind: "auth",
            role: "status",
            aria_live: "polite",
            message: "T:docs-auth-required".to_string(),
            action: Some(RecoveryAction {
                tag: "A",
                kind: None,
                label: "T:docs-sign-in".to_string(),
                href: Some(sign_in_return_url(SIGN_IN_BASE, href, wanted)),
                min_height: "36px",
            }),
        },
        _ => Recovery {
            kind: "unavailable",
            role: "status",
            aria_live: "polite",
            message: "T:docs-load-failed".to_string(),
            action: Some(RecoveryAction {
                tag: "BUTTON",
                kind: Some("button"),
                label: "T:docs-retry".to_string(),
                href: None,
                min_height: "36px",
            }),
        },
    }
}
#[derive(Clone, Debug)]
enum ListReply {
    Auth(u16),
    Unavailable(u16),
    Offline,
    Items(Vec<&'static str>),
}
struct StartupApp {
    wanted: String,
    href: String,
    recovery: Option<Recovery>,
    calls: Vec<String>,
    statuses: Vec<(String, bool)>,
    logs: Vec<String>,
    article_html: String,
    article_editable: bool,
    article_connected: bool,
    new_document: bool,
    rendered_list: bool,
    run: usize,
}
impl StartupApp {
    fn new(wanted: &str, href: &str) -> Self {
        let mut app = Self {
            wanted: wanted.to_string(),
            href: href.to_string(),
            recovery: None,
            calls: vec!["/api/docs/list".to_string()],
            statuses: Vec::new(),
            logs: Vec::new(),
            article_html: "<p>QA</p>".to_string(),
            article_editable: true,
            article_connected: true,
            new_document: false,
            rendered_list: false,
            run: 1,
        };
        app.recovery = Some(render_state("loading", &app.href, &app.wanted));
        app
    }
    fn begin_load(&mut self) -> usize {
        self.run += 1;
        self.calls.push("/api/docs/list".to_string());
        self.recovery = Some(render_state("loading", &self.href, &self.wanted));
        self.run
    }
    fn resolve_list(&mut self, run: usize, reply: ListReply) {
        if run != self.run {
            return;
        }
        match reply {
            ListReply::Auth(status) => {
                let kind = failure_kind(Some(status));
                self.recovery = Some(render_state(kind.as_str(), &self.href, &self.wanted));
            }
            ListReply::Unavailable(status) => {
                let kind = failure_of(Some(failure_kind(Some(status))));
                self.recovery = Some(render_state(kind.as_str(), &self.href, &self.wanted));
            }
            ListReply::Offline => {
                let kind = failure_of(None);
                self.recovery = Some(render_state(kind.as_str(), &self.href, &self.wanted));
            }
            ListReply::Items(items) => {
                if items.is_empty() {
                    self.calls.push("/api/docs/new".to_string());
                    self.calls.push("/api/docs/fragments/view".to_string());
                    self.new_document = true;
                    self.recovery = None;
                } else {
                    self.calls.push("/api/docs/fragments/doc-list".to_string());
                    self.rendered_list = true;
                    self.recovery = None;
                }
            }
        }
    }
    fn click_retry(&mut self) -> Result<usize, String> {
        let recovery = match &self.recovery {
            Some(state) => state,
            None => return Err("no recovery state to click".to_string()),
        };
        match &recovery.action {
            Some(action) if action.tag == "BUTTON" => Ok(self.begin_load()),
            _ => Err("recovery action is not a retry button".to_string()),
        }
    }
    fn set_save_status(&mut self, text: &str, is_error: bool) {
        self.statuses.push((text.to_string(), is_error));
    }
    fn user_facing(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(state) = &self.recovery {
            parts.push(state.message.clone());
        }
        parts.push(
            self.statuses
                .iter()
                .map(|(text, _)| text.clone())
                .collect::<Vec<String>>()
                .join(" | "),
        );
        parts.push(self.logs.join(" | "));
        parts.join(" | ")
    }
}
fn recovery(app: &StartupApp) -> Result<&Recovery, String> {
    match &app.recovery {
        Some(state) => Ok(state),
        None => Err("recovery state missing".to_string()),
    }
}
fn assert_no_internals(app: &StartupApp, label: &str) -> Result<(), String> {
    let copy = app.user_facing();
    if copy.contains("/api/") {
        return Err(format!("{label}: request path leaked in {copy:?}"));
    }
    if super::support::matches(&copy, r"\b(401|403|404|500|503)\b")? {
        return Err(format!("{label}: HTTP status leaked in {copy:?}"));
    }
    Ok(())
}
fn assert_recovery_shape(
    app: &StartupApp,
    kind: &str,
    label: &str,
) -> Result<(), String> {
    let state = recovery(app)?;
    assert_eq!(state.kind, kind, "{label}: recovery category");
    assert_eq!(state.role, "status", "{label}: status role");
    assert_eq!(state.aria_live, "polite", "{label}: polite live region");
    if let Some(action) = &state.action {
        assert_eq!(action.min_height, "36px", "{label}: touch-sized action");
    }
    Ok(())
}
fn assert_article_intact(app: &StartupApp, label: &str) -> Result<(), String> {
    assert_eq!(app.article_html, "<p>QA</p>", "{label}: article overwritten");
    assert!(app.article_editable, "{label}: article lost editability");
    assert!(app.article_connected, "{label}: article detached");
    Ok(())
}
fn assert_no_new_document(app: &StartupApp, label: &str) -> Result<(), String> {
    if app.new_document || app.calls.iter().any(|url| url.starts_with("/api/docs/new")) {
        return Err(format!("{label}: failed startup created a blank document"));
    }
    Ok(())
}
#[test]
fn loading_state_announces_progress_without_action() -> Result<(), String> {
    let app = StartupApp::new("", "http://localhost:3000/docs");
    let state = recovery(&app)?;
    assert_eq!(state.kind, "loading");
    assert_eq!(state.role, "status");
    assert_eq!(state.aria_live, "polite");
    assert_eq!(state.message, "T:docs-loading");
    assert!(state.action.is_none());
    assert_no_internals(&app, "loading")
}
#[test]
fn authentication_failures_render_sign_in_link() -> Result<(), String> {
    for status in [401_u16, 403_u16] {
        let mut app = StartupApp::new("doc-9", DOC_HREF);
        app.resolve_list(1, ListReply::Auth(status));
        let label = status.to_string();
        assert_eq!(app.calls.len(), 1, "{label}: only list requested");
        assert_eq!(app.calls[0], "/api/docs/list");
        assert_recovery_shape(&app, "auth", &label)?;
        let state = recovery(&app)?;
        assert_eq!(state.message, "T:docs-auth-required");
        let action = match &state.action {
            Some(action) => action,
            None => return Err(format!("{label}: sign-in action missing")),
        };
        assert_eq!(action.tag, "A");
        assert_eq!(action.label, "T:docs-sign-in");
        let href = match &action.href {
            Some(href) => href.clone(),
            None => return Err(format!("{label}: sign-in href missing")),
        };
        let prefix = format!("{SIGN_IN_BASE}?redirect=");
        assert!(href.starts_with(&prefix), "{label}: login target");
        let encoded = href.trim_start_matches(&prefix);
        assert_eq!(
            decode_component(encoded)?,
            "http://localhost:3000/docs?app=docs&id=doc-9",
            "{label}: return target"
        );
        assert_article_intact(&app, &label)?;
        assert_no_new_document(&app, &label)?;
        assert_eq!(app.statuses.len(), 0, "{label}: save status untouched");
        assert_no_internals(&app, &label)?;
        app.set_save_status("Saved", false);
        assert_recovery_shape(&app, "auth", &format!("{label} after toast"))?;
    }
    Ok(())
}
#[test]
fn retry_cases_render_button_and_send_one_retry() -> Result<(), String> {
    for (kind, reply) in [
        ("offline", ListReply::Offline),
        ("503", ListReply::Unavailable(503)),
    ] {
        let mut app = StartupApp::new("", "http://localhost:3000/docs");
        app.resolve_list(1, reply);
        assert_recovery_shape(&app, "unavailable", kind)?;
        let state = recovery(&app)?;
        assert_eq!(state.message, "T:docs-load-failed");
        let action = match &state.action {
            Some(action) => action,
            None => return Err(format!("{kind}: retry action missing")),
        };
        assert_eq!(action.tag, "BUTTON");
        assert_eq!(action.kind, Some("button"));
        assert_eq!(action.label, "T:docs-retry");
        assert_no_new_document(&app, kind)?;
        assert_eq!(app.statuses.len(), 0);
        assert_no_internals(&app, kind)?;
        let retry_run = app.click_retry()?;
        app.resolve_list(retry_run, ListReply::Unavailable(503));
        assert_eq!(app.calls.len(), 2, "{kind}: one activation, one request");
        assert_recovery_shape(&app, "unavailable", &format!("{kind} after failed retry"))?;
        assert_no_new_document(&app, &format!("{kind} after failed retry"))?;
        assert_no_internals(&app, &format!("{kind} after failed retry"))?;
    }
    Ok(())
}
#[test]
fn late_response_cannot_replace_newer_selection() -> Result<(), String> {
    let mut app = StartupApp::new("", "http://localhost:3000/docs");
    app.resolve_list(1, ListReply::Offline);
    let state = recovery(&app)?;
    match &state.action {
        Some(action) => assert_eq!(action.tag, "BUTTON"),
        None => return Err("late response: retry missing".to_string()),
    }
    let first_retry = app.click_retry()?;
    let second_retry = app.click_retry()?;
    app.resolve_list(second_retry, ListReply::Items(vec!["doc-1"]));
    assert_eq!(app.calls.len(), 4, "two list retries and one fragment request");
    assert!(app.recovery.is_none(), "newest activation clears recovery");
    assert!(app.rendered_list, "newest activation renders the file list");
    app.resolve_list(first_retry, ListReply::Items(Vec::new()));
    assert_eq!(app.calls.len(), 4, "late list response sends no request");
    assert_no_new_document(&app, "late response")?;
    assert!(app.recovery.is_none(), "late response restores no recovery");
    assert_no_internals(&app, "late response")
}
#[test]
fn success_and_empty_list_cases_match_startup_contract() -> Result<(), String> {
    let mut success = StartupApp::new("", "http://localhost:3000/docs");
    success.resolve_list(1, ListReply::Items(vec!["doc-1"]));
    assert!(success.recovery.is_none());
    assert!(success.rendered_list);
    assert_no_new_document(&success, "success")?;
    assert_eq!(success.statuses.len(), 0);
    let mut empty = StartupApp::new("", "http://localhost:3000/docs");
    empty.resolve_list(1, ListReply::Items(Vec::new()));
    assert!(empty.calls.iter().any(|url| url == "/api/docs/new"));
    assert!(empty.recovery.is_none());
    Ok(())
}
#[test]
fn docs_startup_recovery_source_contracts() -> Result<(), String> {
    let load = suite("docs/modules/00b_load_state.js")?;
    for needle in [
        "var DOCS_LOAD_FAILURE",
        "auth: \"auth\"",
        "unavailable: \"unavailable\"",
        "notFound: \"notFound\"",
        "function docsFailureKind(status)",
        "function docsFailureOf(error)",
        "function docsSignInReturnUrl(wanted)",
        "function docsSidebarScope()",
        "function docsStateAction(label, options)",
        "node.style.minHeight = \"36px\"",
        "box.setAttribute(\"data-docs-file-state\", current)",
        "box.setAttribute(\"role\", \"status\")",
        "box.setAttribute(\"aria-live\", \"polite\")",
        "docsStateT(\"docs-loading\"",
        "\"docs-auth-required\",",
        "docsStateT(\"docs-sign-in\"",
        "docsStateT(\"docs-load-failed\"",
        "docsStateT(\"docs-retry\"",
        "function docsShowLoadFailure(host, error, options)",
    ] {
        require_text(&load, needle, "docs load state")?;
    }
    let boot = suite("docs/modules/00_boot.js")?;
    for needle in [
        "function docsLoadFailure(error, wanted)",
        "docsShowLoadFailure(sidebarHost(), error",
        "signInUrl: docsSignInReturnUrl(wanted)",
        "onRetry: function () { loadDocs(wanted); }",
        "function loadDocs(wanted)",
        "var run = ++docsLoadRun;",
        "if (run !== docsLoadRun) return null;",
        "if (host) docsRenderFileState(host, \"loading\");",
        "return json(\"/api/docs/new\")",
        "console.warn(\"[docs] Sidebar refresh failed: \" + docsFailureOf(error));",
    ] {
        require_text(&boot, needle, "docs boot startup")?;
    }
    require_match(
        &boot,
        r"if \(run === docsLoadRun\) docsLoadFailure\(error, wanted\);",
        "stale startup failure is ignored",
    )
}
