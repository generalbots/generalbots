//! Offline Rust regression checks for #4174, #4176, #4185 and #4503.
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
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "read {}: {error}", path.display());
            String::new()
        }
    }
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

#[path = "ui_issue_regressions/banking_4445.rs"]
mod banking_4445;

#[test]
fn vibe_commit_failure_never_pushes_and_selected_commit_is_isolated() {
    let data = read("botui/ui/suite/vibe/dialog-git/04_data.js");
    let commit_ui = read("botui/ui/suite/vibe/dialog-git/03_commit.js");
    let handlers = read("botserver/crates/botgit/src/handlers.rs");
    let commit = read("botserver/crates/botgit/src/commit.rs");

    assert!(
        commit_ui.contains("M.commit(false)"),
        "Commit button commits selected files"
    );
    assert!(
        commit_ui.contains("M.commit(true)"),
        "Commit & Push button commits selected files before push"
    );

    let success_marker = "data.success === true || data.status === \"success\"";
    let push_marker = "if (andPush) M.pushBranch();";
    let failure_marker = "vibe-git-commit-failed";
    let success_pos = match data.find(success_marker) {
        Some(pos) => pos,
        None => {
            assert!(false, "commit success branch missing");
            0
        }
    };
    let push_pos = match data.find(push_marker) {
        Some(pos) => pos,
        None => {
            assert!(false, "push call missing");
            0
        }
    };
    let failure_pos = match data.find(failure_marker) {
        Some(pos) => pos,
        None => {
            assert!(false, "commit failure branch missing");
            0
        }
    };
    assert!(
        success_pos < push_pos && push_pos < failure_pos,
        "push only runs inside the successful commit branch"
    );
    let failure_tail = data.get(failure_pos..).unwrap_or("");
    let failure_branch = failure_tail.split(".finally(").next().unwrap_or("");
    assert!(
        !failure_branch.contains("pushBranch"),
        "failed commit (including stage failure) never invokes push"
    );
    assert!(
        !failure_branch.contains("msg.value = \"\""),
        "failed commit preserves the commit message"
    );
    assert!(
        !failure_branch.contains("M.state.staged = {}"),
        "failed commit preserves the file selection"
    );

    assert!(
        handlers.contains("commit::commit_request"),
        "git_commit delegates to the isolated commit operation"
    );
    assert!(
        !handlers.contains("add.unwrap_or_else("),
        "handler no longer folds stage errors into a successful commit"
    );
    assert!(
        commit.contains("GIT_INDEX_FILE"),
        "selected staging uses an isolated index"
    );
    assert!(
        commit.contains("read-tree"),
        "isolated index is seeded from HEAD"
    );
    assert!(
        commit.contains("Err(error) => return failure_body(error.clone(), error)"),
        "stage failure returns immediately with the actual error"
    );
}
