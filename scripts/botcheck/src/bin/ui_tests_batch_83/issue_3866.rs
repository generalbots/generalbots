use super::support::{read, require_match, require_text, suite};

#[test]
fn edge_3866_docs_startup_recovery_keeps_article_and_guides_user() {
    let load_state = suite("docs/modules/00b_load_state.js");
    let boot = suite("docs/modules/00_boot.js");
    let locale = read("botlib/locales/en/ui-apps-runtime.ftl");

    require_text(&load_state, "auth: \"auth\"", "auth category");
    require_text(&load_state, "unavailable: \"unavailable\"", "unavailable category");
    require_text(&load_state, "notFound: \"notFound\"", "not-found category");
    require_text(&load_state, "if (code === 401 || code === 403) return DOCS_LOAD_FAILURE.auth;", "401/403 map to auth");
    require_text(&load_state, "if (code === 404) return DOCS_LOAD_FAILURE.notFound;", "404 maps to notFound");
    require_text(&load_state, "return DOCS_LOAD_FAILURE.unavailable;", "other failures are retryable");
    require_text(&load_state, "new Error(\"docs request failed\")", "transport error carries no endpoint");
    require_text(&load_state, "failure.docsFailure =", "request failure carries category only");
    assert!(!load_state.contains("failure.status"), "no HTTP status stored on failure");
    assert!(!load_state.contains("failure.url"), "no request URL stored on failure");
    require_text(&load_state, "window.GB_LOGIN_URL || \"/login\"", "login base from config");
    require_text(&load_state, "base + \"?redirect=\" + encodeURIComponent(href)", "redirect carries return address");
    require_text(&load_state, "if (id && !/[?&]id=/.test(href))", "wanted id added only when missing");
    require_text(&load_state, "\"id=\" + encodeURIComponent(id)", "wanted id encoded");
    require_text(&load_state, "function docsStateAction(label, options)", "single recovery action factory");
    require_text(&load_state, "node.className = \"docs-file-recovery-action\";", "recovery action class");
    require_text(&load_state, "node.style.minHeight = \"36px\";", "36px touch target");
    require_text(&load_state, "opts.href ? \"a\" : \"button\"", "sign-in link and retry button");
    require_text(&load_state, "box.setAttribute(\"data-docs-file-state\", current);", "state attribute");
    require_text(&load_state, "box.setAttribute(\"role\", \"status\");", "status role");
    require_text(&load_state, "box.setAttribute(\"aria-live\", \"polite\");", "polite live region");
    require_text(&load_state, "message.className = \"docs-file-state-message\";", "message class");
    require_text(&load_state, "\"docs-loading\", \"Loading documents…\"", "loading copy key");
    require_text(&load_state, "\"docs-auth-required\",", "auth copy key");
    require_text(&load_state, "\"docs-sign-in\", \"Sign in\"", "sign-in action key");
    require_text(&load_state, "\"docs-load-failed\",", "unavailable copy key");
    require_text(&load_state, "\"docs-retry\", \"Try again\"", "retry action key");
    require_text(&load_state, "if (host && kind !== DOCS_LOAD_FAILURE.notFound)", "notFound does not own files panel");
    require_text(&load_state, "message.textContent = docsStateT", "guidance comes from the catalog");

    require_text(&boot, "var run = ++docsLoadRun;", "each load gets a run token");
    require_text(&boot, "if (host) docsRenderFileState(host, \"loading\");", "loading announced before request");
    require_text(&boot, "if (run !== docsLoadRun) return null;", "late list response ignored");
    require_text(&boot, "docsShowLoadFailure(sidebarHost(), error, {", "failure renders in file area");
    require_text(&boot, "signInUrl: docsSignInReturnUrl(wanted),", "sign-in URL returns to document");
    require_text(&boot, "onRetry: function () { loadDocs(wanted); },", "retry reloads same document");
    require_text(&boot, "if (kind !== DOCS_LOAD_FAILURE.notFound) return;", "auth/offline failures leave save status alone");
    require_text(&boot, "console.warn(\"[docs] Sidebar refresh failed: \" + docsFailureOf(error));", "log carries category only");
    require_text(&boot, "if (items.length) {", "successful non-empty list skips creation");
    let new_at = boot.find("json(\"/api/docs/new\")");
    let list_at = boot.find("json(\"/api/docs/list\")");
    assert!(new_at.is_some() && list_at.is_some() && new_at > list_at, "new document only after list succeeds");
    require_match(&boot, r#"(?s)if \(items\.length\) \{\s*startBlank\(\);\s*return null;\s*\}\s*// Only a successful empty list may create the document\.\s*return json\("/api/docs/new"\)"#, "only empty successful list creates document");
    require_text(&boot, "status(docsT(\"docs-not-found\"", "notFound keeps its blank-document path");
    for key in ["docs-loading", "docs-auth-required", "docs-sign-in", "docs-load-failed", "docs-retry"] {
        require_match(&locale, &format!(r#"(?m)^{key}\s*=\s*.+$"#), &format!("English catalog {key}"));
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Auth,
        Unavailable,
        NotFound,
    }
    fn failure_kind(status: Option<u16>) -> Kind {
        match status {
            Some(401) | Some(403) => Kind::Auth,
            Some(404) => Kind::NotFound,
            _ => Kind::Unavailable,
        }
    }
    assert_eq!(failure_kind(Some(401)), Kind::Auth);
    assert_eq!(failure_kind(Some(403)), Kind::Auth);
    assert_eq!(failure_kind(Some(404)), Kind::NotFound);
    assert_eq!(failure_kind(Some(503)), Kind::Unavailable);
    assert_eq!(failure_kind(Some(500)), Kind::Unavailable);
    assert_eq!(failure_kind(None), Kind::Unavailable);
    assert_eq!(failure_kind(Some(0)), Kind::Unavailable);

    #[derive(Clone, Debug, PartialEq)]
    enum Action {
        None,
        Link { label: &'static str, href: String },
        Retry { label: &'static str },
    }
    #[derive(Clone, Debug, PartialEq)]
    struct View {
        state: &'static str,
        message: &'static str,
        action: Action,
        role: &'static str,
        live: &'static str,
        min_height: &'static str,
    }
    fn render_file_state(state: &str, sign_in_url: &str) -> View {
        let current = if state == "loading" || state == "auth" {
            state
        } else {
            "unavailable"
        };
        match current {
            "loading" => View {
                state: "loading",
                message: "T:docs-loading",
                action: Action::None,
                role: "status",
                live: "polite",
                min_height: "36px",
            },
            "auth" => View {
                state: "auth",
                message: "T:docs-auth-required",
                action: Action::Link {
                    label: "T:docs-sign-in",
                    href: sign_in_url.to_string(),
                },
                role: "status",
                live: "polite",
                min_height: "36px",
            },
            _ => View {
                state: "unavailable",
                message: "T:docs-load-failed",
                action: Action::Retry {
                    label: "T:docs-retry",
                },
                role: "status",
                live: "polite",
                min_height: "36px",
            },
        }
    }
    let loading_view = render_file_state("loading", "");
    assert_eq!(loading_view.message, "T:docs-loading");
    assert_eq!(loading_view.action, Action::None);
    let failed_view = render_file_state("unavailable", "");
    assert_eq!(failed_view.message, "T:docs-load-failed");
    assert_eq!(
        failed_view.action,
        Action::Retry {
            label: "T:docs-retry"
        }
    );
    assert_eq!(failed_view.role, "status");
    assert_eq!(failed_view.live, "polite");
    assert_eq!(failed_view.min_height, "36px");

    fn encode(text: &str) -> String {
        let mut out = String::new();
        for byte in text.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char)
                }
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
    fn decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = match std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    Ok(value) => value,
                    Err(_) => "",
                };
                match u8::from_str_radix(hex, 16) {
                    Ok(value) => {
                        out.push(value);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    fn sign_in_return_url(base: &str, href: &str, wanted: &str) -> String {
        let base = if base.is_empty() { "/login" } else { base };
        if href.is_empty() {
            return format!("{base}?redirect={}", encode("/"));
        }
        let mut target = href.to_string();
        if !wanted.is_empty() && !target.contains("?id=") && !target.contains("&id=") {
            target.push_str(if target.contains('?') { "&id=" } else { "?id=" });
            target.push_str(&encode(wanted));
        }
        format!("{base}?redirect={}", encode(&target))
    }
    let sign_in = sign_in_return_url(
        "http://localhost:5000",
        "http://localhost:3000/docs?app=docs",
        "doc-9",
    );
    assert!(sign_in.starts_with("http://localhost:5000?redirect="));
    let encoded = &sign_in["http://localhost:5000?redirect=".len()..];
    assert_eq!(
        decode(encoded),
        "http://localhost:3000/docs?app=docs&id=doc-9"
    );
    let existing_id = sign_in_return_url("http://localhost:5000", "http://localhost:3000/docs?id=doc-1", "doc-9");
    assert_eq!(
        decode(&existing_id["http://localhost:5000?redirect=".len()..]),
        "http://localhost:3000/docs?id=doc-1"
    );
    let no_href = sign_in_return_url("", "", "doc-9");
    assert_eq!(no_href, "/login?redirect=%2F");
    let auth_view = render_file_state("auth", &sign_in);
    assert_eq!(auth_view.message, "T:docs-auth-required");
    match &auth_view.action {
        Action::Link { label, href } => {
            assert_eq!(*label, "T:docs-sign-in");
            assert_eq!(*href, sign_in);
        }
        _ => assert!(matches!(&auth_view.action, Action::Link { .. }), "auth offers sign-in link"),
    }

    struct Loader {
        next_run: u32,
        current_run: u32,
        calls: Vec<&'static str>,
        recovery: Option<&'static str>,
        file_list: bool,
        created_new: usize,
        save_status_updates: usize,
        blank_started: bool,
    }
    impl Loader {
        fn new() -> Self {
            Self {
                next_run: 0,
                current_run: 0,
                calls: Vec::new(),
                recovery: None,
                file_list: false,
                created_new: 0,
                save_status_updates: 0,
                blank_started: false,
            }
        }
        fn start(&mut self) -> u32 {
            self.next_run += 1;
            self.current_run = self.next_run;
            self.calls.push("/api/docs/list");
            self.recovery = Some("loading");
            self.current_run
        }
        fn fail(&mut self, run: u32, kind: Kind) {
            if run != self.current_run {
                return;
            }
            match kind {
                Kind::Auth => self.recovery = Some("auth"),
                Kind::Unavailable => self.recovery = Some("unavailable"),
                Kind::NotFound => {
                    self.blank_started = true;
                    self.recovery = None;
                }
            }
        }
        fn succeed(&mut self, run: u32, items_empty: bool, wanted: bool) -> bool {
            if run != self.current_run {
                return false;
            }
            self.file_list = true;
            self.recovery = None;
            if items_empty && !wanted {
                self.calls.push("/api/docs/new");
                self.created_new += 1;
            } else if !items_empty {
                self.calls.push("fragment");
            }
            true
        }
    }

    for status in [401u16, 403u16] {
        let mut loader = Loader::new();
        let run = loader.start();
        loader.fail(run, failure_kind(Some(status)));
        assert_eq!(loader.calls, vec!["/api/docs/list"]);
        assert_eq!(loader.recovery, Some("auth"));
        assert_eq!(loader.created_new, 0);
        assert_eq!(loader.save_status_updates, 0);
        let view = render_file_state("auth", &sign_in);
        assert_eq!(view.message, "T:docs-auth-required");
    }
    for failure in [None, Some(503u16)] {
        let mut loader = Loader::new();
        let run = loader.start();
        loader.fail(run, failure_kind(failure));
        assert_eq!(loader.recovery, Some("unavailable"));
        assert_eq!(loader.save_status_updates, 0);
        let retry = loader.start();
        loader.fail(retry, Kind::Unavailable);
        assert_eq!(loader.calls.len(), 2);
        assert_eq!(loader.recovery, Some("unavailable"));
        assert_eq!(loader.created_new, 0);
    }
    let mut late = Loader::new();
    let first = late.start();
    late.fail(first, Kind::Unavailable);
    let older_retry = late.start();
    let newest_retry = late.start();
    assert!(late.succeed(newest_retry, false, false));
    assert_eq!(late.calls.len(), 4);
    assert_eq!(late.recovery, None);
    assert!(late.file_list);
    assert!(!late.succeed(older_retry, true, false));
    assert_eq!(late.calls.len(), 4);
    assert_eq!(late.created_new, 0);
    assert_eq!(late.recovery, None);
    let mut empty = Loader::new();
    let run = empty.start();
    assert!(empty.succeed(run, true, false));
    assert_eq!(empty.calls, vec!["/api/docs/list", "/api/docs/new"]);
    assert_eq!(empty.created_new, 1);
    assert_eq!(empty.recovery, None);
    let mut not_found = Loader::new();
    let run = not_found.start();
    not_found.fail(run, failure_kind(Some(404)));
    assert!(not_found.blank_started);
    assert_eq!(not_found.created_new, 0);
}
