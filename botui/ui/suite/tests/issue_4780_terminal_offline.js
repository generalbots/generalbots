#!/usr/bin/env node
"use strict";

/* #4780 — offline Terminal UAT guards: cookie/CSRF transport, honest runtime
 * unavailable state, reconnect/session list, command audit read/list and the
 * deterministic fixture. Run: node botui/ui/suite/tests/issue_4780_terminal_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const AUTH = read("botui/ui/suite/terminal/modules/00a_terminal_auth.js");
const SESSION = read("botui/ui/suite/js/terminal-session.js");
const TABS = read("botui/ui/suite/terminal/modules/02_terminal_tabs.js");
const CONN = read("botui/ui/suite/terminal/modules/02a_terminal_connection.js");
const HISTORY = read("botui/ui/suite/terminal/modules/03_history.js");
const HTML = read("botui/ui/suite/terminal/terminal.html");
const PARTIAL = read("botui/ui/suite/partials/terminal.html");
const FIXTURE = JSON.parse(read("botui/ui/suite/terminal/tests/fixtures/sample_sessions.json"));

// Direct terminal pages must load the cookie-session security bootstrap and
// CSRF-aware transport before any create/kill POST runs.
for (const source of [HTML, PARTIAL]) {
  assert.ok(source.includes("standalone-security-bootstrap.js"), "standalone cookie/CSRF bootstrap loaded");
  assert.ok(source.includes("00a_terminal_auth.js"), "terminal transport auth loaded");
  assert.ok(source.includes("03_history.js"), "terminal history panel loaded");
}
assert.ok(HTML.includes("02a_terminal_connection.js"), "terminal connection module loaded");
assert.ok(HTML.includes("termHistoryBtn"), "history button present");
assert.ok(HTML.includes("termReconnectBtn"), "reconnect button present");
assert.ok(PARTIAL.includes("termHistoryBtn"), "desktop history button present");

// Cookie-only browser sessions echo the readable double-submit token and retry
// once after refreshing it; Bearer tokens remain handled by GBSecurity.
for (const needle of ["csrf_token", "X-CSRF-Token", "csrf_validation_failed", "credentials", "/api/auth"]) {
  assert.ok(AUTH.includes(needle), "auth transport includes " + needle);
}
for (const source of [SESSION, TABS, CONN, HISTORY]) {
  assert.ok(source.includes("GBTerminalAuth") || source.includes("credentials"), "transport uses shared auth");
}
assert.ok(SESSION.includes('agent_runtime_unavailable'), "session maps runtime-unavailable refusal");
assert.ok(SESSION.includes('terminal-error-csrf'), "session maps CSRF refusal");
assert.ok(TABS.includes("reconnectCurrent"), "standalone terminal exposes reconnect");
assert.ok(TABS.includes("openHistory"), "standalone terminal opens history");

// Server routes: authenticated status, persisted history/audit read, saved
// sessions in list, and honest runtime refusal before spawning a PTY.
const mod = read("botserver/src/api/terminal/routes/mod.rs");
for (const route of [
  '"/api/terminal/status"',
  '"/api/terminal/history"',
  '"/api/terminal/audit/:id"'
]) assert.ok(mod.includes(route), "route registered: " + route);
const status = read("botserver/src/api/terminal/routes/status.rs");
assert.ok(status.includes("runtime_state"), "status reports runtime state");
assert.ok(status.includes("agent_backend_unavailable"), "status reports unavailable reason");
const create = read("botserver/src/api/terminal/routes/create.rs");
assert.ok(create.includes("agent_runtime_unavailable"), "create refuses unavailable runtime");
assert.ok(create.includes("runtime_refusal"), "create checks runtime before PTY");
const handlers = read("botserver/src/api/terminal/routes/handlers.rs");
assert.ok(handlers.includes("saved_sessions"), "list returns persisted saved sessions");
assert.ok(handlers.includes("persisted_available"), "list reports persistence availability");
const store = read("botserver/src/api/terminal/routes/audit_store.rs");
assert.ok(store.includes("FROM terminal_audit"), "audit store reads terminal_audit");
assert.ok(store.includes("GROUP BY session_id"), "saved sessions derive from persisted rows");
const auditHandler = read("botserver/src/main_module/routes/computer_use_routes/audit.rs");
const terminalAuditHandler = auditHandler.split("pub async fn terminal_audit")[1].split("pub(super) struct BrowserAuditRow")[0];
assert.ok(!terminalAuditHandler.includes("Default::default()"), "audit DB error is not hidden as empty");
assert.ok(terminalAuditHandler.includes("SERVICE_UNAVAILABLE"), "audit DB failure is an honest error");
const agentAuth = read("botserver/crates/botagent/src/api/auth.rs");
assert.ok(agentAuth.includes("gb-access-token"), "agent VM status accepts session cookie");
assert.ok(agentAuth.includes("cookie_token"), "cookie fallback resolves same verifier");
const historyHandler = read("botserver/src/api/terminal/routes/history.rs");
assert.ok(historyHandler.includes("audit_store::list_entries"), "history lists persisted audit");
assert.ok(historyHandler.includes("audit_store::read_entry"), "audit entry read endpoint is wired");

// Runtime behavior of the shared transport helper.
const window = {
  gbT: (key, fallback, params) => String(fallback || key).replace(/\{ (\w+) \}/g, (m, k) => params && params[k] != null ? params[k] : m),
  productConfig: {
    terminal_available: true,
    agent_runtime_state: "runtime_not_installed",
    agent_backend_unavailable: "agent workspace unavailable: `incus` was not found on PATH"
  }
};
const document = { cookie: "theme=default; csrf_token=signed.nonce.value" };
const context = vm.createContext({ window, document, console, fetch: async () => { throw new Error("offline"); } });
vm.runInContext(AUTH, context);
const headers = window.GBTerminalAuth.headers(true);
assert.strictEqual(headers["Content-Type"], "application/json");
assert.strictEqual(headers["X-CSRF-Token"], "signed.nonce.value");
const runtime = window.GBTerminalAuth.runtimeMessage();
assert.ok(/incus/.test(runtime), "runtime message carries operator reason: " + runtime);
assert.strictEqual(window.GBTerminalAuth.runtimeMessage({ runtime_available: false, runtime_state: "runtime_not_installed" }).length > 10, true);

// Fixture: deterministic rows, no VM success, no secrets, idempotent keys.
const ids = new Set();
const sessions = new Set();
for (const row of FIXTURE.terminal_audit) {
  assert.ok(!ids.has(row.id), "audit id unique");
  ids.add(row.id);
  sessions.add(row.session_id);
  assert.ok(["approved", "denied"].includes(row.decision), "honest decision");
  assert.ok(!/password|secret|bearer|token=/i.test(JSON.stringify(row)), "no secret in fixture row");
}
assert.ok(FIXTURE.saved_sessions.length >= 1, "saved session fixture present");
assert.ok([...sessions].includes(FIXTURE.saved_sessions[0].session_id), "saved session matches audit rows");
assert.ok(!JSON.stringify(FIXTURE).includes("vm_started"), "fixture does not fake VM start");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const ftl = read("botlib/locales/" + locale + "/suite-system.ftl");
  for (const key of [
    "terminal-runtime-unavailable =",
    "terminal-error-auth-required =",
    "terminal-error-csrf =",
    "terminal-history-open =",
    "terminal-history-title =",
    "terminal-history-commands ="
  ]) {
    assert.ok(ftl.includes(key), locale + " missing " + key);
  }
}

console.log("#4780 terminal offline checks passed");
