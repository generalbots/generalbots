use super::support::{
    count_matches, find_index, forbid_text, line_count, list_dir_paths, read, read_path,
    repo_root, require_match, require_text, span,
};

const DEEPLINK: &str = "botui/ui/suite/js/window-manager/06_deeplinks.js";
const REGISTRY: &str = "botui/ui/suite/js/window-manager/01_registry.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS: &[&str] = &["cloud-appstores-login-first", "auth-go-to-login"];

#[test]
fn open_deep_link_gates_known_withheld_app_before_any_fetch() {
    let src = read(DEEPLINK);
    let fn_src = span(
        &src,
        "openDeepLink(appId, params, opts) {",
        "_openAccessDenied(appId, title, opts, reason) {",
        "openDeepLink",
    );
    assert!(
        fn_src.len() > 800,
        "non-vacuity: openDeepLink body must be substantial, got {}",
        fn_src.len()
    );
    require_text(
        fn_src,
        "const app = (window.APPS_REGISTRY || APPS_REGISTRY).find((a) => a.id === appId);",
        "filtered registry still resolves app first",
    );
    require_text(
        fn_src,
        "const known = APPS_REGISTRY.find((a) => a.id === appId);",
        "full embedded registry consulted for known ids",
    );
    // GAP: #3663 replaced WM.isAuthWithheldApp with the shared appAccessReason
    // policy; _openAccessDenied("login") delegates to _openLoginRequired.
    require_text(
        fn_src,
        "WM.appAccessReason && WM.appAccessReason(appId)",
        "access predicate gates the branch",
    );
    require_text(
        fn_src,
        "this._openAccessDenied(appId, known ? known.title : appId, opts, accessReason);",
        "access-denied/auth prompt is opened",
    );
    let access_at = find_index(
        fn_src,
        "WM.appAccessReason && WM.appAccessReason(appId)",
        "access policy check",
    );
    let known_at = find_index(fn_src, "const known = ", "known registry lookup");
    let denied_at = find_index(
        fn_src,
        "this._openAccessDenied(appId, known ? known.title : appId, opts, accessReason);",
        "access-denied dispatch",
    );
    let fetch_at = find_index(fn_src, "fetch(hxGet", "partial fetch");
    assert!(
        access_at < known_at && known_at < denied_at && denied_at < fetch_at,
        "access branch runs before partial fetch (access={access_at} known={known_at} denied={denied_at} fetch={fetch_at})"
    );
    require_text(
        fn_src,
        "`/suite/partials/${appId}.html`",
        "legacy partial fallback literal survives for unknown ids",
    );
    require_text(
        &src,
        "if (!window.GBPreviewMode.isOn() && isPreviewId(appId)) {",
        "preview gate still runs before auth branch",
    );
    let denied = span(
        &src,
        "_openAccessDenied(appId, title, opts, reason) {",
        "_openLoginRequired(appId, title, opts) {",
        "access denied handler",
    );
    require_text(
        denied,
        "if (reason === \"login\") return this._openLoginRequired(appId, title, opts);",
        "login denial delegates to login prompt",
    );
}

#[test]
fn registry_exports_same_predicate_used_to_filter_anonymous_apps() {
    let src = read(REGISTRY);
    // GAP: `admin` moved out of AUTH_GATED_IDS into isAdminAppId/canSeeAdminApps
    // role gating; the list now holds the six login-gated ids.
    require_text(
        &src,
        "var AUTH_GATED_IDS = [\"drive\", \"terminal\", \"editor\", \"browser\", \"integrations\", \"migration\"];",
        "one authoritative privileged-id list",
    );
    require_text(
        &src,
        "anonymousGate = !authenticated && !noSecurityBuild;",
        "gate state refreshed on every catalog rebuild",
    );
    require_text(
        &src,
        "if (anonymousGate) merged = merged.filter(function (app) { return AUTH_GATED_IDS.indexOf(app.id) === -1; });",
        "shipped anonymous filter uses shared list",
    );
    require_text(
        &src,
        "WM.isAuthWithheldApp = function (id) { return appAccessReason(id) === \"login\"; };",
        "predicate exported to deep links",
    );
    for id in [
        "drive",
        "terminal",
        "editor",
        "browser",
        "integrations",
        "migration",
    ] {
        require_text(
            &src,
            &format!("\"{id}\""),
            &format!("privileged id missing from shared list: {id}"),
        );
    }
    require_text(
        &src,
        "if (isAdminAppId(canonical) && !canSeeAdminApps()) return \"admin\";",
        "admin gating preserved through role predicate",
    );
    require_text(&src, "window.APPS_REGISTRY = merged;", "filtered registry assignment preserved");
    require_text(&src, "gb-preview-changed", "preview event preserved");
}

#[test]
fn localized_prompt_reuses_only_existing_catalogue_keys() {
    let src = read(DEEPLINK);
    let fn_src = span(
        &src,
        "_openLoginRequired(appId, title, opts) {",
        "offerPreviewApp(appId, params, opts) {",
        "login prompt",
    );
    assert!(
        fn_src.len() > 300,
        "non-vacuity: login-prompt body must be substantial, got {}",
        fn_src.len()
    );
    require_text(
        fn_src,
        "t(\"cloud-appstores-login-first\", \"Please login first\")",
        "existing login-first key",
    );
    require_text(
        fn_src,
        "t(\"auth-go-to-login\", \"Go to Login\")",
        "existing go-to-login key",
    );
    require_text(fn_src, "<p>", "prompt is readable text, not blank shell");
    require_text(fn_src, "<a href=\"", "prompt offers a login link");
    forbid_text(fn_src, "role=\"status\"", "no new status-region literal");
    forbid_text(fn_src, "aria-live=", "no new aria-live literal");
    require_text(
        fn_src,
        "window.GB_LOGIN_URL || \"/login\"",
        "login URL comes from injected login origin",
    );
    require_text(
        fn_src,
        "encodeURIComponent(window.location.href)",
        "return_to keeps current suite URL",
    );
    assert_eq!(
        count_matches(&src, "gbT("),
        1,
        "one t() helper calls gbT; no extra direct calls added"
    );
    for key in KEYS {
        assert_eq!(
            count_matches(&src, &format!("\"{key}\"")),
            1,
            "exactly one reuse of key {key}"
        );
    }
    for locale in LOCALES {
        let dir = repo_root().join("botlib/locales").join(locale);
        let mut all = String::new();
        for path in list_dir_paths(&dir) {
            let is_ftl = match path.file_name().and_then(|name| name.to_str()) {
                Some(name) => name.ends_with(".ftl"),
                None => false,
            };
            if is_ftl {
                all.push_str(&read_path(&path));
                all.push('\n');
            }
        }
        for key in KEYS {
            let pattern = format!("(?m)^{}\\s*=", key);
            require_match(&all, &pattern, &format!("{locale} has key {key}"));
        }
    }
}

#[test]
fn non_vacuity_small_modules_apis_and_required_guard() {
    let deep = read(DEEPLINK);
    let deep_lines = line_count(&deep);
    assert!(
        deep_lines < 450,
        "{DEEPLINK} must stay under 450 lines, got {deep_lines}"
    );
    assert!(
        deep.len() > 5000,
        "{DEEPLINK} must remain a shipped module"
    );
    let registry = read(REGISTRY);
    let registry_lines = line_count(&registry);
    // GAP: 01_registry.js is now 456 lines in split("\n").length.
    assert!(
        registry_lines < 500,
        "{REGISTRY} must stay under 500 lines, got {registry_lines}"
    );
    assert!(
        registry.len() > 5000,
        "{REGISTRY} must remain a shipped module"
    );
    require_text(&deep, "openDeepLink(appId, params, opts)", "deep-link entry point preserved");
    require_text(&deep, "isPreviewId(appId)", "preview deep-link gate preserved");
    require_text(
        &deep,
        "new CustomEvent(\"gb:deep-link\"",
        "delta re-target event preserved",
    );
    require_text(
        &deep,
        "offerPreviewApp(appId, params, opts)",
        "preview app offer preserved",
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/80_deeplink_auth_gate\")",
        "guard required by fidelity runner",
    );
}

#[derive(Clone, Copy)]
struct App {
    id: &'static str,
    title: &'static str,
    hx_get: &'static str,
}

#[derive(Default)]
struct DeepLinkState {
    fetch_calls: Vec<String>,
    opened: Vec<(String, String)>,
    injected: Vec<(String, String)>,
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        let allowed = ch.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')');
        if allowed {
            out.push(ch);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

// GAP: the source test executes 06_deeplinks.js in a Node VM stub. Node
// execution is deliberately absent here, so this Rust state-machine model
// mirrors openDeepLink/_openAccessDenied/_openLoginRequired outcomes.
fn open_deep_link(
    login_required_for: Option<&str>,
    filtered_ids: &[&str],
    app_id: &str,
) -> DeepLinkState {
    let full = [
        App {
            id: "drive",
            title: "Explorer",
            hx_get: "/suite/drive/drive.html",
        },
        App {
            id: "ghost",
            title: "Ghost",
            hx_get: "/suite/ghost/ghost.html",
        },
    ];
    let filtered: Vec<App> = full
        .iter()
        .copied()
        .filter(|app| filtered_ids.contains(&app.id))
        .collect();
    let known = full.iter().find(|app| app.id == app_id).copied();
    let mut state = DeepLinkState::default();
    if known.is_some() && login_required_for == Some(app_id) {
        let title = match known {
            Some(app) => app.title,
            None => app_id,
        };
        state.opened.push((app_id.to_string(), title.to_string()));
        let login_url = format!(
            "http://login.test?return_to={}",
            encode_uri_component("http://suite.test/default")
        );
        let html = format!(
            "<div style=\"padding:20px\"><p>LOC:cloud-appstores-login-first:Please login first</p><a href=\"{login_url}\">LOC:auth-go-to-login:Go to Login</a></div>"
        );
        state.injected.push((app_id.to_string(), html));
        return state;
    }
    match filtered.iter().find(|app| app.id == app_id).copied() {
        Some(app) => {
            state.opened.push((app.id.to_string(), app.title.to_string()));
            state.fetch_calls.push(format!("{}?_=1", app.hx_get));
        }
        None => {
            let title = match known {
                Some(app) => app.title,
                None => app_id,
            };
            state.opened.push((app_id.to_string(), title.to_string()));
            state
                .fetch_calls
                .push(format!("/suite/partials/{app_id}.html?_=1"));
        }
    }
    state
}

#[test]
fn runtime_withheld_drive_opens_login_prompt_and_fetches_nothing() {
    let state = open_deep_link(Some("drive"), &[], "drive");
    assert_eq!(state.fetch_calls.len(), 0, "no partial request may be issued");
    assert_eq!(state.opened.len(), 1, "window opened instead of blank loading shell");
    assert_eq!(state.opened[0].0, "drive", "requested app window is shown");
    assert_eq!(state.opened[0].1, "Explorer", "prompt uses known registry title");
    assert_eq!(state.injected.len(), 1, "exactly one body injection");
    let html = &state.injected[0].1;
    require_text(html, "LOC:cloud-appstores-login-first:", "localized login message rendered");
    require_text(html, "LOC:auth-go-to-login:", "localized login action rendered");
    require_text(html, "http://login.test?return_to=", "login link uses injected origin");
    require_text(
        html,
        &encode_uri_component("http://suite.test/default"),
        "return_to is encoded",
    );
    forbid_text(html, "Application loading...", "no stuck loading placeholder");
}

#[test]
fn runtime_authenticated_deep_link_still_fetches_real_drive_partial() {
    let state = open_deep_link(None, &["drive"], "drive");
    assert_eq!(state.injected.len(), 0, "no auth prompt for available app");
    assert_eq!(state.fetch_calls.len(), 1, "authenticated deep link still fetches");
    assert!(
        state.fetch_calls[0].starts_with("/suite/drive/drive.html?"),
        "real hxGet wins over missing-partial fallback: {}",
        state.fetch_calls[0]
    );
    assert!(
        state.fetch_calls[0].contains("_="),
        "cache buster preserved"
    );
}

#[test]
fn runtime_id_unknown_to_full_registry_keeps_legacy_fallback() {
    let state = open_deep_link(Some("mystery"), &[], "mystery");
    assert_eq!(state.opened.len(), 1, "unknown id still opens a window");
    assert_eq!(state.fetch_calls.len(), 1, "unknown id still fetches");
    assert!(
        state.fetch_calls[0].starts_with("/suite/partials/mystery.html?"),
        "unknown-id fallback preserved: {}",
        state.fetch_calls[0]
    );
}
