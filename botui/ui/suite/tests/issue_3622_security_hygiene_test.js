"use strict";
/*
 * #3622/#3623/#3624 — offline static guards for the logging/crypto/session
 * credential fixes. Run: node botui/ui/suite/tests/issue_3622_security_hygiene_test.js
 *
 * These are source guards, not a substitute for the Rust unit tests: they keep
 * a later refactor from quietly reintroducing a JWT in storage/URL, a token in
 * a log line, tool arguments/settings in INFO, or a short-circuiting secret
 * comparison.
 */
var fs = require("fs");
var path = require("path");

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var failures = 0;

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function check(label, fn) {
  try {
    fn();
    console.log("ok   " + label);
  } catch (error) {
    failures += 1;
    console.error("FAIL " + label + ": " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function absent(rel, pattern, label) {
  var text = read(rel);
  var hit = text.match(pattern);
  assert(!hit, label + " (found " + (hit && hit[0]) + " in " + rel + ")");
}

function present(rel, pattern, label) {
  assert(pattern.test(read(rel)), label + " (missing in " + rel + ")");
}

var LOGIN_PAGE = "botui/ui/suite/login-page.js";
var SUITE_RS = "botui/src/ui_server/suite.rs";
var PROXY_RS = "botui/src/ui_server/proxy.rs";
var WS_PROXY_RS = "botui/src/ui_server/ws_proxy_loop.rs";
var DEPLOY_RS = "botserver/crates/botdeployment/src/gateway_server/configure_gateway_routes.rs";
var BOOTSTRAP_RS = "botserver/crates/botcoredirectory/src/auth_routes/resend_2fa.rs";
var LOGIN_RS = "botserver/crates/botcoredirectory/src/auth_routes/login/mod.rs";
var LOGIN_COOKIE_RS = "botserver/crates/botcoredirectory/src/auth_routes/login/session_cookie.rs";
var TOOL_CALL_RS = "botserver/src/core/bot/ws/stream/tool_call.rs";
var ORG_RS = "botserver/src/main_module/routes/org_handlers/handle_get_organization.rs";
var CLOUD_LOGIN_RS = "botserver/crates/botcloud/src/api/login.rs";
var TOOLBAR_JS = "botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js";
var TASK_WS_JS = "botui/ui/suite/vibe/vibe-websocket.js";
var CLOUD_API_RS = "botserver/crates/botcloud/src/api/mod.rs";
var CLOUD_BYOK_RS = "botserver/crates/botcloud/src/api/byok.rs";
var CLOUD_LOGIN_HELPERS_RS = "botserver/crates/botcloud/src/api/login_helpers.rs";
var INTEGRATION_OAUTH_RS = "botserver/crates/botintegrations/src/oauth/callback.rs";
var EVENT_SUBSCRIPTION_RS = "botserver/crates/botevents/src/office/subscription.rs";
var LOCAL_ADMIN_RS = "botserver/crates/botcoredirectory/src/auth_routes/local_admin.rs";
var LOGIN_LOCAL_ADMIN_RS =
  "botserver/crates/botcoredirectory/src/auth_routes/login/local_admin.rs";
var SHEET_ADVANCED_RS = "botserver/crates/botsheet/src/handlers/advanced.rs";
var MEET_ROOM_JS = "botui/ui/suite/meet/modules/30_room.js";
var TERMINAL_JS = "botui/ui/suite/vibe/vibe-dialog-terminal.js";
var BROWSER_JS = "botui/ui/suite/vibe/vibe-dialog-browser.js";
var RUN_TRANSPORT_JS = "botui/ui/suite/vibe/run/04_transport.js";
var EVENTS_API_JS = "botui/ui/suite/events/00_api.js";
var TASKS_STATE_JS = "botui/ui/suite/tasks/tasks-state.js";
var TASKS_SCOPED_JS = "botui/ui/suite/tasks/tasks-scoped-state.js";
var API_CLIENT_JS = "botui/ui/suite/js/api-client.js";
var LOCK_SCREEN_JS = "botui/ui/suite/js/lock-screen.js";
var WORKSPACE_PREVIEW_RS =
  "botserver/crates/botvibe/src/projects_api/workspace_preview.rs";

check("#3622 login page never stores the JWT or appends it to the URL", function () {
  absent(LOGIN_PAGE,
    /(?:localStorage|sessionStorage)\.setItem\(\s*["']gb-(?:access-token|ws-token)/,
    "token storage write");
  absent(LOGIN_PAGE, /location\.replace\([^;]*[?&]" \+ ?"token=/, "JWT in a redirect URL");
});

check("#3622 login endpoint sets the HttpOnly cookie", function () {
  present(LOGIN_RS, /login_response_with_cookie/, "login cookie helper");
  present(LOGIN_COOKIE_RS, /HttpOnly/, "HttpOnly attribute");
});

check("#3622 bot-not-found page does not harvest a token", function () {
  absent(SUITE_RS, /go-default'\)\.href\s*=\s*'\/default\?token=/, "404 token link");
  absent(SUITE_RS, /\/default\?token=/, "404 token query");
});

check("#3622 proxy log redacts query credentials", function () {
  present(PROXY_RS, /redacted_proxy_target\(&target_url\)/, "redacted proxy target");
  present(PROXY_RS, /botsecurity_core::redaction::redact_secrets/, "shared redaction");
  present(WS_PROXY_RS, /redact_secrets\(&backend_url\)/, "redacted WS failure target");
  absent(WS_PROXY_RS, /Failed to connect to app WebSocket \{backend_url\}/, "raw WS URL log");
});

check("#3622 same-origin preview/WS hand-offs avoid token queries", function () {
  absent(TOOLBAR_JS, /\+\s*"\?token="|u\.search.*token=/, "preview token query");
  absent(TASK_WS_JS, /\?access_token=/, "task-progress token query");
});

check("#3622 follow-up meet/terminal sockets rely on the cookie", function () {
  absent(MEET_ROOM_JS, /\?token=/, "meet signaling token query");
  absent(MEET_ROOM_JS, /localStorage\.getItem\(\s*["']gb-access-token/,
    "meet reads a URL token from storage");
  absent(TERMINAL_JS, /[&?]token=/, "terminal WS token query");
  present(TERMINAL_JS, /capability=/, "terminal capability credential");
});

check("#3622 follow-up same-origin workspace iframes avoid token queries", function () {
  absent(BROWSER_JS, /token\s*\?\s*base\s*\+\s*"\?token="/,
    "browser dialog serve token query");
  absent(RUN_TRANSPORT_JS, /token\s*\?\s*base\s*\+\s*"\?token="/,
    "run transport serve token query");
  absent(BROWSER_JS, /localStorage\.getItem\("gb-access-token"\)/,
    "browser dialog reads the JWT from storage");
  absent(RUN_TRANSPORT_JS, /gb-access-token/,
    "run transport reads the JWT from storage");
});

check("#3622 follow-up event/task sockets avoid access_token queries", function () {
  absent(EVENTS_API_JS, /access_token=/, "events socket token query");
  absent(TASKS_STATE_JS, /access_token=/, "tasks state socket token query");
  absent(TASKS_SCOPED_JS, /access_token=/, "scoped tasks socket token query");
});

check("#3622 follow-up vm-preview never injects the JWT into the page", function () {
  absent(WORKSPACE_PREVIEW_RS, /&token=/, "preview asset token query");
  absent(WORKSPACE_PREVIEW_RS, /token_q/, "preview token shim value");
});

check("#3622 follow-up login responses do not persist gb-ws-token", function () {
  absent(API_CLIENT_JS, /setItem\(\s*["']gb-ws-token/,
    "api-client ws-token write");
  absent(API_CLIENT_JS, /setItem\(\s*AUTH_TOKEN_KEY/,
    "api-client access-token write");
  absent(LOCK_SCREEN_JS, /setItem\(\s*["']gb-ws-token/,
    "lock-screen ws-token write");
  absent(LOCK_SCREEN_JS, /setItem\(TOKEN_KEY/,
    "lock-screen access-token write");
});

check("#3623 tool arguments are not logged", function () {
  absent(TOOL_CALL_RS, /context_data: \{:\?\}/, "context_data log");
});

check("#3623 organization settings/contact values are not logged", function () {
  absent(ORG_RS, /Organization settings update: \{:\?\}/, "settings body log");
  absent(ORG_RS, /Organization contact update: \{:\?\}/, "contact body log");
});

check("#3622/#3623 no part of the JWT signing secret is logged", function () {
  absent(CLOUD_LOGIN_RS, /jwt_secret\[/, "jwt secret slice in a log");
  absent(CLOUD_LOGIN_RS, /secret fp/, "secret fingerprint label");
});

check("#3624 deploy keys are compared in constant time", function () {
  present(DEPLOY_RS, /constant_time::eq_str/, "constant-time compare");
  absent(DEPLOY_RS, /deploy_keys\.contains\(/, "Vec::contains comparison");
});

check("#3624 bootstrap secret is compared in constant time", function () {
  present(BOOTSTRAP_RS, /constant_time::eq_str/, "constant-time compare");
  absent(BOOTSTRAP_RS, /req\.bootstrap_secret\s*!=/, "short-circuit comparison");
});

check("#3624 cloud JWT and OAuth state signatures use a constant-time compare", function () {
  present(CLOUD_API_RS,
    /constant_time::eq_str\(sig_b64, &expected_sig\)/,
    "JWT signature compare");
  absent(CLOUD_API_RS, /sig_b64\s*!=\s*expected_sig/, "short-circuit JWT compare");
  present(CLOUD_BYOK_RS,
    /constant_time::eq_str\(&expected, parts\[2\]\)/,
    "OAuth state compare");
  absent(CLOUD_BYOK_RS,
    /jwt_sign_inner\([^)]*\)\s*!=\s*parts\[2\]/,
    "short-circuit OAuth state compare");
});

check("#3624 integration OAuth callback verifies its HMAC state in constant time", function () {
  present(INTEGRATION_OAUTH_RS,
    /constant_time::eq_str\(&expected, signature\)/,
    "state HMAC compare");
  absent(INTEGRATION_OAUTH_RS, /expected\s*!=\s*signature/, "short-circuit state HMAC");
});

check("#3624 webhook secrets are matched in constant time", function () {
  present(EVENT_SUBSCRIPTION_RS,
    /signing::constant_time_eq\(secret\.value\.as_bytes\(\), value\.as_bytes\(\)\)/,
    "constant-time secret compare");
  absent(EVENT_SUBSCRIPTION_RS, /secret\.value\s*==\s*value/, "short-circuit secret compare");
});

check("#3624 legacy admin password digests are compared in constant time", function () {
  present(LOCAL_ADMIN_RS,
    /constant_time::eq_str\(&salted_digest\(salt, password\), hash\)/,
    "salted digest compare");
  present(LOCAL_ADMIN_RS,
    /constant_time::eq_str\(file_password, password\)/,
    "legacy plaintext compare");
  present(LOGIN_LOCAL_ADMIN_RS,
    /constant_time::eq_str\(file_password, password\)/,
    "login legacy plaintext compare");
  absent(LOCAL_ADMIN_RS, /file_password\s*==\s*password/, "short-circuit plaintext compare");
  present(CLOUD_LOGIN_HELPERS_RS,
    /constant_time::eq_str\(&format!/,
    "legacy SHA-256 digest compare");
  absent(CLOUD_LOGIN_HELPERS_RS,
    /finalize\(\)\)\s*==\s*hash/,
    "short-circuit SHA-256 digest compare");
});

check("#3624 sheet protection password digests are compared in constant time", function () {
  present(SHEET_ADVANCED_RS,
    /constant_time::eq_str\(&provided_hash, hash\)/,
    "SHA-256 password compare");
  present(SHEET_ADVANCED_RS,
    /constant_time::eq_str\(&legacy, hash\)/,
    "legacy password compare");
  absent(SHEET_ADVANCED_RS,
    /provided_hash\s*!=\s*\*hash\s*&&\s*legacy\s*!=\s*\*hash/,
    "short-circuit password digest compare");
});

if (failures > 0) {
  console.error(failures + " guard(s) failed");
  process.exit(1);
}
console.log("all issue 3622/3623/3624 guards passed");
