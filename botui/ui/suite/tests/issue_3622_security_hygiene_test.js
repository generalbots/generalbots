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

if (failures > 0) {
  console.error(failures + " guard(s) failed");
  process.exit(1);
}
console.log("all issue 3622/3623/3624 guards passed");
