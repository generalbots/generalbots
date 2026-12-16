//! Offline Rust regression checks for #4174, #4176 and #4185.
//!
//! These read the shipped sources only; no browser, node or Python process is
//! started.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn line_count(text: &str) -> usize {
    text.lines().count()
}

#[test]
fn lists_detail_trap_skips_hidden_fields_and_supports_i18n_params() {
    let detail = read("botui/ui/suite/lists/modules/10_lists_detail.js");
    assert!(
        detail.contains("function fallbackT(key, fallback, params)"),
        "fallbackT accepts params"
    );
    assert!(
        detail.contains("split(\"{\" + name + \"}\")"),
        "fallbackT substitutes placeholders"
    );
    assert!(
        detail.contains("function isFocusable(el, root)"),
        "focus trap filters visibility"
    );
    assert!(
        detail.contains("String(el.type || \"\").toLowerCase() === \"hidden\""),
        "hidden inputs skipped"
    );
    assert!(
        detail.contains("node.style.display === \"none\""),
        "collapsed groups skipped"
    );
    assert!(
        detail.contains("isFocusable(el, openModal)"),
        "focus trap uses visibility filter"
    );
    assert!(
        detail.contains("function onQueryInput(event)"),
        "manual query clear hook exists"
    );
    assert!(
        detail.contains("hidden.value = \"\""),
        "manual query clears stale segment"
    );
    assert!(
        line_count(&detail) <= 450,
        "detail module stays under 450 lines"
    );
}

#[test]
fn lists_save_form_preserves_structured_segments_for_dynamic_lists() {
    let lists = read("botui/ui/suite/lists/lists.js");
    assert!(
        lists.contains("JSON.parse(data.segment_json)"),
        "parses hidden segment JSON"
    );
    assert!(
        lists.contains("if (segment && payload.list_type === 'dynamic') payload.segment = segment;"),
        "attaches structured segment only for dynamic lists"
    );
    assert!(line_count(&lists) <= 450, "lists.js stays under 450 lines");
    let html = read("botui/ui/suite/lists/lists.html");
    assert!(
        html.contains("id=\"list-form-segment-json\""),
        "form ships hidden segment field"
    );
}

#[test]
fn lists_members_fallback_shows_loading_and_ignores_stale_responses() {
    let fallback = read("botui/ui/suite/lists/modules/06b_members_fallback.js");
    assert!(
        fallback.contains("lists-members-loading"),
        "loading copy uses the catalog key"
    );
    assert!(
        fallback.contains("role=\"status\""),
        "loading state is announced"
    );
    assert_eq!(
        fallback
            .matches("membersListId && String(id) !== String(membersListId)")
            .count(),
        3,
        "response, JSON and error paths all drop stale list loads"
    );
}

#[test]
fn settings_provider_picker_uses_stored_key_for_hint_and_provider_hint_on_save() {
    let providers = read("botui/ui/suite/settings/settings-model-providers.js");
    assert!(
        providers.contains(": (storedKey ? t(\"mdl-prov-key-again\""),
        "stored account key drives the stored-key hint"
    );
    assert!(
        providers.contains("if (p) body.provider = p.id;"),
        "saving a provider sends its id hint"
    );
    assert!(
        providers.contains("C.saveConfig(body, el.querySelector(\"#gbProvSave\"))"),
        "save keeps the confirmation callback"
    );
    let key_models = read("botui/ui/suite/settings/settings-model-key-models.js");
    assert!(
        key_models.contains("has_key: !!String(ctx.key() || \"\").trim() || storedKey()"),
        "whitespace-only key is not saved as a stored key"
    );
}

#[test]
fn login_signup_uses_bounded_same_origin_request_and_single_busy_guard() {
    let auth = read("botui/ui/login/js/cloud-auth.js");
    assert!(
        auth.contains("credentials: 'same-origin'"),
        "auth requests send same-origin credentials"
    );
    assert!(
        auth.contains("cache: 'no-store'"),
        "auth requests bypass cache"
    );
    assert!(
        auth.contains("const res = await authRequestPath(`${API_BASE}/auth/signup`, {"),
        "signup uses the bounded auth request path"
    );
    assert!(
        !auth.contains("await fetch(`${API_BASE}/auth/signup`"),
        "signup does not bypass timeout"
    );
    assert!(
        auth.contains("var loginBusy = false, signupBusy = false;"),
        "signup has its own busy guard"
    );
    assert!(
        auth.contains("if (signupBusy) return;"),
        "double signup submits are ignored"
    );
    assert!(
        auth.contains("isAbort(err)"),
        "signup reports timeouts distinctly"
    );
    assert!(
        auth.contains("data.detail || data.message || data.error"),
        "backend message fallback is surfaced"
    );
}

#[test]
fn login_proxy_error_contract_and_cloud_url_resolution_stay_safe() {
    let proxy = read("botui/src/ui_server/proxy.rs");
    assert!(
        proxy.contains("\"error\": \"proxy_error\""),
        "stable proxy error code"
    );
    assert!(
        proxy.contains("\"error_code\": \"backend_unavailable\""),
        "stable unavailable code"
    );
    assert!(
        !proxy.contains("format!(\"Proxy error: {e}\")"),
        "raw reqwest error is not exposed"
    );
    assert!(
        proxy.contains("fn proxy_unavailable_response()"),
        "shared safe response builder"
    );

    for page in ["botui/ui/login/index.html", "botui/ui/login/signup.html"] {
        let html = read(page);
        assert!(
            !html.contains("http://localhost:4000"),
            "{page} has no hard-coded cloud origin"
        );
        assert!(
            !html.contains("http://localhost:5858"),
            "{page} has no loopback backend port"
        );
        assert!(
            html.contains("if (/^login\\./i.test(u.hostname))"),
            "{page} maps login host to cloud"
        );
        assert!(
            html.contains("if (u.port === '5000') u.port = '4000';"),
            "{page} maps login port"
        );
    }

    let auth = read("botui/ui/login/js/cloud-auth.js");
    assert!(
        auth.contains("login-error-service-unavailable"),
        "login uses localized outage key"
    );
    assert!(
        auth.contains("signup-error-service-unavailable"),
        "signup uses localized outage key"
    );
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/login.ftl"));
        assert!(
            catalog.contains("\nlogin-error-service-unavailable = "),
            "{locale} defines login outage copy"
        );
        assert!(
            catalog.contains("\nsignup-error-service-unavailable = "),
            "{locale} defines signup outage copy"
        );
    }
}
