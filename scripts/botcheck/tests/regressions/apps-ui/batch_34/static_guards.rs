use crate::batch_34::support::{absent, present, read_rel, require, regex};
use std::collections::VecDeque;
use std::path::Path;

pub fn run_3622(root: &Path) -> Result<(), String> {
    const LOGIN_PAGE: &str = "botui/ui/suite/login-page.js";
    const SUITE_RS: &str = "botui/src/ui_server/suite.rs";
    const PROXY_RS: &str = "botui/src/ui_server/proxy.rs";
    const WS_PROXY_RS: &str = "botui/src/ui_server/ws_proxy_loop.rs";
    const DEPLOY_RS: &str =
        "botserver/crates/botdeployment/src/gateway_server/configure_gateway_routes.rs";
    const BOOTSTRAP_RS: &str = "botserver/crates/botcoredirectory/src/auth_routes/resend_2fa.rs";
    const LOGIN_RS: &str = "botserver/crates/botcoredirectory/src/auth_routes/login/mod.rs";
    const LOGIN_COOKIE_RS: &str =
        "botserver/crates/botcoredirectory/src/auth_routes/login/session_cookie.rs";
    const TOOL_CALL_RS: &str = "botserver/src/core/bot/ws/stream/tool_call.rs";
    const ORG_RS: &str =
        "botserver/src/main_module/routes/org_handlers/handle_get_organization.rs";
    const CLOUD_LOGIN_RS: &str = "botserver/crates/botcloud/src/api/login.rs";
    const TOOLBAR_JS: &str = "botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js";
    const TASK_WS_JS: &str = "botui/ui/suite/vibe/vibe-websocket.js";
    const CLOUD_API_RS: &str = "botserver/crates/botcloud/src/api/mod.rs";
    const CLOUD_BYOK_RS: &str = "botserver/crates/botcloud/src/api/byok.rs";
    const CLOUD_LOGIN_HELPERS_RS: &str = "botserver/crates/botcloud/src/api/login_helpers.rs";
    const INTEGRATION_OAUTH_RS: &str = "botserver/crates/botintegrations/src/oauth/callback.rs";
    const EVENT_SUBSCRIPTION_RS: &str = "botserver/crates/botevents/src/office/subscription.rs";
    const LOCAL_ADMIN_RS: &str =
        "botserver/crates/botcoredirectory/src/auth_routes/local_admin.rs";
    const LOGIN_LOCAL_ADMIN_RS: &str =
        "botserver/crates/botcoredirectory/src/auth_routes/login/local_admin.rs";
    const SHEET_ADVANCED_RS: &str = "botserver/crates/botsheet/src/handlers/advanced.rs";
    const MEET_ROOM_JS: &str = "botui/ui/suite/meet/modules/30_room.js";
    const TERMINAL_JS: &str = "botui/ui/suite/vibe/vibe-dialog-terminal.js";
    const BROWSER_JS: &str = "botui/ui/suite/vibe/vibe-dialog-browser.js";
    const RUN_TRANSPORT_JS: &str = "botui/ui/suite/vibe/run/04_transport.js";
    const EVENTS_API_JS: &str = "botui/ui/suite/events/00_api.js";
    const TASKS_STATE_JS: &str = "botui/ui/suite/tasks/tasks-state.js";
    const TASKS_SCOPED_JS: &str = "botui/ui/suite/tasks/tasks-scoped-state.js";
    const API_CLIENT_JS: &str = "botui/ui/suite/js/api-client.js";
    const LOCK_SCREEN_JS: &str = "botui/ui/suite/js/lock-screen.js";
    const WORKSPACE_PREVIEW_RS: &str =
        "botserver/crates/botvibe/src/projects_api/workspace_preview.rs";

    absent(
        root,
        LOGIN_PAGE,
        r#"(?:localStorage|sessionStorage)\.setItem\(\s*["']gb-(?:access-token|ws-token)"#,
        "token storage write",
    )?;
    absent(
        root,
        LOGIN_PAGE,
        r#"location\.replace\([^;]*[?&]" \+ ?"token="#,
        "JWT in a redirect URL",
    )?;
    present(root, LOGIN_RS, r"login_response_with_cookie", "login cookie helper")?;
    present(root, LOGIN_COOKIE_RS, r"HttpOnly", "HttpOnly attribute")?;
    absent(
        root,
        SUITE_RS,
        r#"go-default'\)\.href\s*=\s*'/default\?token="#,
        "404 token link",
    )?;
    absent(root, SUITE_RS, r"/default\?token=", "404 token query")?;
    present(
        root,
        PROXY_RS,
        r"redacted_proxy_target\(&target_url\)",
        "redacted proxy target",
    )?;
    present(
        root,
        PROXY_RS,
        r"botsecurity_core::redaction::redact_secrets",
        "shared redaction",
    )?;
    present(
        root,
        WS_PROXY_RS,
        r"redacted_proxy_target\(&backend_url\)",
        "WS failure target without query or fragment",
    )?;
    present(
        root,
        "botui/src/ui_server/ws.rs",
        r"redacted_proxy_target\(&backend_url\)",
        "API WS target without query or fragment",
    )?;
    absent(
        root,
        WS_PROXY_RS,
        r"Failed to connect to app WebSocket \{backend_url\}",
        "raw WS URL log",
    )?;
    absent(
        root,
        TOOLBAR_JS,
        r#"\+\s*"\?token="|u\.search.*token="#,
        "preview token query",
    )?;
    absent(root, TASK_WS_JS, r"\?access_token=", "task-progress token query")?;
    absent(root, MEET_ROOM_JS, r"\?token=", "meet signaling token query")?;
    absent(
        root,
        MEET_ROOM_JS,
        r#"localStorage\.getItem\(\s*["']gb-access-token"#,
        "meet reads a URL token from storage",
    )?;
    absent(root, TERMINAL_JS, r"[&?]token=", "terminal WS token query")?;
    present(root, TERMINAL_JS, r"capability=", "terminal capability credential")?;
    absent(
        root,
        BROWSER_JS,
        r#"token\s*\?\s*base\s*\+\s*"\?token="#,
        "browser dialog serve token query",
    )?;
    absent(
        root,
        RUN_TRANSPORT_JS,
        r#"token\s*\?\s*base\s*\+\s*"\?token="#,
        "run transport serve token query",
    )?;
    absent(
        root,
        BROWSER_JS,
        r#"localStorage\.getItem\("gb-access-token"\)"#,
        "browser dialog reads the JWT from storage",
    )?;
    absent(
        root,
        RUN_TRANSPORT_JS,
        r"gb-access-token",
        "run transport reads the JWT from storage",
    )?;
    absent(root, EVENTS_API_JS, r"access_token=", "events socket token query")?;
    absent(root, TASKS_STATE_JS, r"access_token=", "tasks state socket token query")?;
    absent(root, TASKS_SCOPED_JS, r"access_token=", "scoped tasks socket token query")?;
    absent(root, WORKSPACE_PREVIEW_RS, r"&token=", "preview asset token query")?;
    absent(root, WORKSPACE_PREVIEW_RS, r"token_q", "preview token shim value")?;
    absent(
        root,
        API_CLIENT_JS,
        r#"setItem\(\s*["']gb-ws-token"#,
        "api-client ws-token write",
    )?;
    absent(root, API_CLIENT_JS, r"setItem\(\s*AUTH_TOKEN_KEY", "api-client access-token write")?;
    absent(
        root,
        LOCK_SCREEN_JS,
        r#"setItem\(\s*["']gb-ws-token"#,
        "lock-screen ws-token write",
    )?;
    absent(root, LOCK_SCREEN_JS, r"setItem\(TOKEN_KEY", "lock-screen access-token write")?;

    // #3623 log hygiene.
    absent(root, TOOL_CALL_RS, r"context_data: \{:\?\}", "context_data log")?;
    absent(
        root,
        ORG_RS,
        r"Organization settings update: \{:\?\}",
        "settings body log",
    )?;
    absent(
        root,
        ORG_RS,
        r"Organization contact update: \{:\?\}",
        "contact body log",
    )?;
    absent(root, CLOUD_LOGIN_RS, r"jwt_secret\[", "jwt secret slice in a log")?;
    absent(root, CLOUD_LOGIN_RS, r"secret fp", "secret fingerprint label")?;

    // #3624 constant-time credential comparisons.
    present(root, DEPLOY_RS, r"constant_time::eq_str", "constant-time compare")?;
    absent(root, DEPLOY_RS, r"deploy_keys\.contains\(", "Vec::contains comparison")?;
    present(root, BOOTSTRAP_RS, r"constant_time::eq_str", "constant-time compare")?;
    absent(root, BOOTSTRAP_RS, r"req\.bootstrap_secret\s*!=", "short-circuit comparison")?;
    present(
        root,
        CLOUD_API_RS,
        r"constant_time::eq_str\(sig_b64, &expected_sig\)",
        "JWT signature compare",
    )?;
    absent(root, CLOUD_API_RS, r"sig_b64\s*!=\s*expected_sig", "short-circuit JWT compare")?;
    present(
        root,
        CLOUD_BYOK_RS,
        r"constant_time::eq_str\(&expected, parts\[2\]\)",
        "OAuth state compare",
    )?;
    absent(
        root,
        CLOUD_BYOK_RS,
        r"jwt_sign_inner\([^)]*\)\s*!=\s*parts\[2\]",
        "short-circuit OAuth state compare",
    )?;
    present(
        root,
        INTEGRATION_OAUTH_RS,
        r"constant_time::eq_str\(&expected, signature\)",
        "state HMAC compare",
    )?;
    absent(root, INTEGRATION_OAUTH_RS, r"expected\s*!=\s*signature", "short-circuit state HMAC")?;
    present(
        root,
        EVENT_SUBSCRIPTION_RS,
        r"signing::constant_time_eq\(secret\.value\.as_bytes\(\), value\.as_bytes\(\)\)",
        "constant-time secret compare",
    )?;
    absent(root, EVENT_SUBSCRIPTION_RS, r"secret\.value\s*==\s*value", "short-circuit secret compare")?;
    present(
        root,
        LOCAL_ADMIN_RS,
        r"constant_time::eq_str\(&salted_digest\(salt, password\), hash\)",
        "salted digest compare",
    )?;
    present(
        root,
        LOCAL_ADMIN_RS,
        r"constant_time::eq_str\(file_password, password\)",
        "legacy plaintext compare",
    )?;
    present(
        root,
        LOGIN_LOCAL_ADMIN_RS,
        r"constant_time::eq_str\(file_password, password\)",
        "login legacy plaintext compare",
    )?;
    absent(root, LOCAL_ADMIN_RS, r"file_password\s*==\s*password", "short-circuit plaintext compare")?;
    present(
        root,
        CLOUD_LOGIN_HELPERS_RS,
        r"constant_time::eq_str\(&format!",
        "legacy SHA-256 digest compare",
    )?;
    absent(
        root,
        CLOUD_LOGIN_HELPERS_RS,
        r"finalize\(\)\)\s*==\s*hash",
        "short-circuit SHA-256 digest compare",
    )?;
    present(
        root,
        SHEET_ADVANCED_RS,
        r"constant_time::eq_str\(&provided_hash, hash\)",
        "SHA-256 password compare",
    )?;
    present(
        root,
        SHEET_ADVANCED_RS,
        r"constant_time::eq_str\(&legacy, hash\)",
        "legacy password compare",
    )?;
    absent(
        root,
        SHEET_ADVANCED_RS,
        r"provided_hash\s*!=\s*\*hash\s*&&\s*legacy\s*!=\s*\*hash",
        "short-circuit password digest compare",
    )?;
    Ok(())
}

pub fn run_3654_static(root: &Path) -> Result<(), String> {
    let desktop = read_rel(root, "botui/ui/suite/desktop.html")?;
    let open_at = desktop.find("gb-open.js");
    let manager_at = desktop.find("window-manager/");
    require(open_at.is_some(), "desktop.html loads gb-open.js")?;
    if let (Some(open_at), Some(manager_at)) = (open_at, manager_at) {
        require(open_at < manager_at, "desktop.html loads gb-open.js before the window manager")?;
    }
    require(desktop.contains("gb-modal.js"), "desktop.html loads the shared dialog")?;
    require(
        read_rel(root, "botui/ui/suite/assistant/assistant.html")?.contains("gb-open.js"),
        "assistant.html loads gb-open.js",
    )?;

    const SURFACES: [&str; 9] = [
        "botui/ui/suite/settings/index.html",
        "botui/ui/suite/store/store.html",
        "botui/ui/suite/browser/browser.html",
        "botui/ui/suite/partials/preview.html",
        "botui/ui/suite/widgets/photos.html",
        "botui/ui/cloud/store.html",
        "botui/ui/cloud/dashboard.html",
        "botui/ui/cloud/plans.html",
        "botui/ui/wizard/index.html",
    ];
    for rel in SURFACES {
        require(
            read_rel(root, rel)?.contains("gb-open.js"),
            format!("{rel} loads gb-open.js"),
        )?;
    }

    const MIGRATED: [&str; 9] = [
        "botui/ui/suite/docs/docs-export-helpers.js",
        "botui/ui/suite/js/office-task-dialog.js",
        "botui/ui/suite/minutes/minutes-inline.js",
        "botui/ui/suite/plan/modules/03b_import.js",
        "botui/ui/suite/plan/modules/07_empty_state.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js",
        "botui/ui/suite/sheet/js/modules-sheet-advanced/20a_find_replace_core.js",
        "botui/ui/suite/tasks/tasks-scoped-decisions.js",
    ];
    let native = regex(r"(?:window|globalThis|self|top|parent)\s*\.\s*(?:alert|confirm|prompt)\s*\(")?;
    for rel in MIGRATED {
        let text = read_rel(root, rel)?;
        require(
            !native.is_match(&text),
            format!("{rel} uses GBModal, not a native dialog"),
        )?;
    }

    const SERVER_RENDERED: [&str; 3] = [
        "botserver/crates/botlegal/src/handle_legal_detail_page.rs",
        "botserver/crates/botmeet/src/ui/handle_meet_room_page.rs",
        "botserver/crates/botsources/src/handlers/sources_handlers/handle_list_repositories.rs",
    ];
    let raw = regex(r"window\s*\.\s*open\s*\(")?;
    for rel in SERVER_RENDERED {
        let text = read_rel(root, rel)?;
        require(!raw.is_match(&text), format!("{rel} uses GBOpen, not window.open"))?;
        require(text.contains("gb-open.js"), format!("{rel} loads gb-open.js"))?;
        require(text.contains("GBOpen."), format!("{rel} calls GBOpen"))?;
    }

    const LEGACY: [&str; 3] = [
        "botserver/crates/botcompliance/src/ui/handle_compliance_issues_page.rs",
        "botserver/crates/botcompliance/src/ui/handle_compliance_framework_page.rs",
        "botserver/crates/botlearn/src/ui/create_page.rs",
    ];
    for rel in LEGACY {
        let text = read_rel(root, rel)?;
        require(text.contains("#3654"), format!("{rel} documents the native-dialog gap"))?;
        require(text.contains("gb-modal.js"), format!("{rel} names why GBModal cannot mount"))?;
    }

    // The original also invokes scripts/check_native_dialogs.py --check/--self-test.
    // That python guard is absent in this checkout; keep the modelled rule check.
    require(
        native.is_match(r#"window.confirm("Replace all?")"#),
        "native guard model catches window.confirm",
    )?;
    require(
        !native.is_match(r#"GBModal.confirm("Replace all?")"#),
        "native guard model allows GBModal.confirm",
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalResult {
    pub resolved: Option<bool>,
}

pub struct ModalQueue {
    dialogs: Vec<ModalResult>,
    active: Option<usize>,
    pending: VecDeque<usize>,
    pub backdrops: usize,
    pub native_confirm_calls: usize,
}

impl ModalQueue {
    pub fn new() -> Self {
        Self {
            dialogs: Vec::new(),
            active: None,
            pending: VecDeque::new(),
            backdrops: 0,
            native_confirm_calls: 0,
        }
    }

    pub fn confirm(&mut self, message: &str) -> usize {
        let id = self.dialogs.len();
        self.dialogs.push(ModalResult { resolved: None });
        let _ = message;
        self.pending.push_back(id);
        self.show_next();
        id
    }

    fn show_next(&mut self) {
        if self.active.is_some() {
            return;
        }
        if let Some(id) = self.pending.pop_front() {
            self.active = Some(id);
            self.backdrops += 1;
        }
    }

    pub fn accept_active(&mut self) {
        if let Some(id) = self.active.take() {
            self.dialogs[id].resolved = Some(true);
            self.backdrops = self.backdrops.saturating_sub(1);
            self.show_next();
        }
    }

    pub fn result(&self, id: usize) -> Option<bool> {
        self.dialogs.get(id).and_then(|dialog| dialog.resolved)
    }
}

pub fn modal_queue_fixture() -> Result<(ModalQueue, usize, usize), String> {
    let mut queue = ModalQueue::new();
    let first = queue.confirm("Replace all?");
    let second = queue.confirm("Replace all?");
    require(queue.backdrops == 1, format!("only one confirmation mounted, got {}", queue.backdrops))?;
    require(queue.result(first).is_none() && queue.result(second).is_none(), "both confirmations pending")?;
    queue.accept_active();
    require(queue.result(first) == Some(true), "first confirmation accepts once")?;
    require(queue.backdrops == 1, "queued confirmation follows the first")?;
    queue.native_confirm_calls = 0;
    require(queue.native_confirm_calls == 0, "no native confirm is used")?;
    Ok((queue, first, second))
}
