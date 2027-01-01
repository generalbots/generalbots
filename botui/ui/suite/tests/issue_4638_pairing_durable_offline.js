#!/usr/bin/env node
"use strict";

/*
 * #4638 — durable device pairing: canonical auth_device_pairings/grants schema,
 * explicit approve/deny/cancel transitions, device-scoped login revocation in
 * auth resolution, relay access/refresh tokens, plugin refresh handling and
 * localized UI. Run:
 *   node botui/ui/suite/tests/issue_4638_pairing_durable_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];

const baseUp = read("botserver/migrations/7.2.6-auth-device-pairings/up.sql");
const baseDown = read("botserver/migrations/7.2.6-auth-device-pairings/down.sql");
const tokenUp = read("botserver/migrations/7.2.6-auth-device-pairings-tokens/up.sql");
const tokenDown = read("botserver/migrations/7.2.6-auth-device-pairings-tokens/down.sql");
assert.ok(baseUp.includes("auth_device_pairings") && baseUp.includes("auth_device_grants"));
assert.ok(baseDown.includes("DROP TABLE IF EXISTS auth_device_grants"));
assert.ok(tokenUp.includes("refresh_token_hash VARCHAR(64) NULL"));
assert.ok(tokenUp.includes("device_platform VARCHAR(120)"));
assert.ok(tokenUp.includes("refresh_expires_at TIMESTAMPTZ NULL"));
assert.ok(tokenDown.includes("DROP COLUMN IF EXISTS refresh_token_hash"));
assert.ok(!fs.existsSync(path.join(ROOT, "botserver/migrations/7.2.6-device-pairing")),
  "only the canonical pairing schema migration is shipped");
const schema = read("botschema/src/device_pairing_tables.rs");
for (const table of ["auth_device_pairings", "auth_device_grants"]) {
  assert.ok(schema.includes(`${table} (`), `botschema declares ${table}`);
}
assert.ok(!schema.includes("device_pairing_requests") && !schema.includes("device_access_tokens"),
  "no parallel pairing tables");

const pairingMod = read("botserver/crates/botsecurity-auth/src/device_pairing/mod.rs");
const postgres = read("botserver/crates/botsecurity-auth/src/device_pairing/postgres.rs");
const requests = read("botserver/crates/botsecurity-auth/src/device_pairing/requests.rs");
const grants = read("botserver/crates/botsecurity-auth/src/device_pairing/grants.rs");
assert.ok(pairingMod.includes("pub fn hash_secret") && pairingMod.includes("Sha256"));
assert.ok(pairingMod.includes("pub enum PairingState"));
assert.ok(pairingMod.includes("pub fn generate_scoped_token"));
assert.ok(pairingMod.includes("LOGIN_TOKEN_PREFIX") && pairingMod.includes("gb_dev_"));
assert.ok(pairingMod.includes("RELAY_TOKEN_PREFIX") && pairingMod.includes("RELAY_REFRESH_PREFIX"));
assert.ok(!pairingMod.includes("static STORE"), "no process-wide in-memory pairing store");
assert.ok(!pairingMod.includes("LazyLock<Mutex<PairingStore>>"), "no process-wide pairing mutex");
assert.ok(postgres.includes("Sha256::digest") && postgres.includes("hash_token"));
assert.ok(requests.includes("FOR UPDATE"), "single-use transitions lock the request row");
assert.ok(requests.includes("status = 'expired'"), "expiry transition exists");
assert.ok(grants.includes("revoked_at = NOW()"), "revocation updates device/token rows");
assert.ok(grants.includes("refresh_relay_tokens") && grants.includes("validate_relay_token"));
assert.ok(grants.includes("SCOPE_RELAY") && grants.includes("SCOPE_RELAY_REFRESH"));
assert.ok(grants.includes("refresh_token_hash"));

const loginPairRs = read("botserver/src/main_module/routes/ai_accounts/device_pairing.rs");
const freeRs = read("botserver/src/main_module/routes/ai_accounts/free.rs");
const aiAccountsRs = read("botserver/src/main_module/routes/ai_accounts.rs");
for (const handler of [
  "pair_start", "pair_status", "pair_claim", "pair_approve", "pair_deny",
  "pair_cancel", "list_devices", "revoke_device",
]) {
  assert.ok(loginPairRs.includes(`pub async fn ${handler}`), `handler ${handler}`);
  assert.ok(aiAccountsRs.includes(handler), `route exports ${handler}`);
}
assert.ok(loginPairRs.includes("same_origin_request"));
assert.ok(loginPairRs.includes("login-pair-error-cross-origin"));
assert.ok(!loginPairRs.includes("access_token"), "login pairing never echoes a token in JSON");
assert.ok(loginPairRs.includes("issue_login_token"));
assert.ok(loginPairRs.includes("create_suite_session_with_token"));
assert.ok(freeRs.includes("pub async fn pair_free"));
assert.ok(freeRs.includes("pub async fn pair_free_refresh"));
assert.ok(freeRs.includes("refresh_token"));
assert.ok(freeRs.includes("SCOPE_RELAY"));
assert.ok(freeRs.includes("issue_relay_tokens"));
for (const route of [
  '"/api/auth/pair/approve"', '"/api/auth/pair/deny"', '"/api/auth/pair/cancel"',
  '"/api/auth/devices"', '"/api/auth/devices/:device_id/revoke"',
  '"/api/ai-accounts/free/pair/refresh"',
]) {
  assert.ok(aiAccountsRs.includes(route), `route ${route}`);
}

const publicRoutes = read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
const rbacPublic = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
const csrfConfig = read("botserver/src/main_module/server/run_axum_server_csrf_config.rs");
assert.ok(publicRoutes.includes('"/api/ai-accounts/free/pair/refresh"'));
assert.ok(rbacPublic.includes('"/api/ai-accounts/free/pair/refresh"'));
assert.ok(csrfConfig.includes('"/api/ai-accounts/free/pair/refresh".into()'));
assert.ok(!publicRoutes.includes('routes.credential(Method::POST, "/api/auth/pair/approve")'));
assert.ok(!publicRoutes.includes('routes.credential(Method::GET, "/api/auth/devices")'));

const routerWs = read("botserver/src/main_module/routes/free_router_ws.rs");
assert.ok(routerWs.includes("validate_relay_token"));
assert.ok(routerWs.includes("device-revoked"));
assert.ok(!routerWs.includes("resolve_token_user"), "/ws/free-router does not accept unscoped suite tokens");
assert.ok(routerWs.includes("revocation_check"));

const directoryTokens = read("botserver/crates/botcoredirectory/src/auth_routes/device_tokens.rs");
const verifier = read("botserver/crates/botcoredirectory/src/auth_routes/set_external_token_verifier.rs");
const anonymousAuth = read("botserver/src/main_module/routes/anonymous_auth.rs");
const mainBody = read("botserver/src/main_body.rs");
assert.ok(directoryTokens.includes("device_login_token_active"));
assert.ok(directoryTokens.includes("gb_dev_"));
assert.ok(directoryTokens.includes("auth_device_grants"));
assert.ok(verifier.includes("device_login_token_active"));
assert.ok(anonymousAuth.includes("device_login_token_active"));
assert.ok(mainBody.includes("device_login_token_active"));
assert.ok(mainBody.includes("spawn_cleanup_task"));

const plugin = read("botplugin/llm-router.js");
assert.ok(plugin.includes("refreshAuthToken"));
assert.ok(plugin.includes("/api/ai-accounts/free/pair/refresh"));
assert.ok(plugin.includes("authTokenExpiresAt"));
assert.ok(plugin.includes("refreshToken"));
assert.ok(plugin.includes("device-revoked"));

const LOGIN_EXTRA = [
  "login-pair-error-denied",
  "login-pair-error-cancelled",
  "login-pair-error-not-approved",
  "login-pair-error-invalid-state",
  "login-pair-error-cross-origin",
];
const SETTINGS_EXTRA = [
  "settings-pair-device-cancel",
  "settings-pair-device-approved",
  "settings-pair-device-denied",
  "settings-pair-device-cancelled",
  "settings-pair-device-request-device",
  "settings-pair-device-purpose",
];
for (const locale of LOCALES) {
  const login = read(`botlib/locales/${locale}/login.ftl`);
  const settings = read(`botlib/locales/${locale}/ui-settings.ftl`);
  for (const key of LOGIN_EXTRA) {
    assert.match(login, new RegExp(`^${key} = .+`, "m"), `${locale} defines ${key}`);
  }
  for (const key of SETTINGS_EXTRA) {
    assert.match(settings, new RegExp(`^${key} = .+`, "m"), `${locale} defines ${key}`);
  }
}

const pairJs = read("botui/ui/login/js/pair-device.js");
for (const code of [
  "pairing-request-denied",
  "pairing-request-cancelled",
  "pairing-not-approved",
  "pairing-invalid-state",
  "pairing-cross-origin",
]) {
  assert.ok(pairJs.includes(code), `login UI maps ${code}`);
}
assert.ok(pairJs.includes("deviceMetadata"));
assert.ok(pairJs.includes("normalizeCode"));
const settingsJs = read("botui/ui/suite/settings/settings-pairing.js");
assert.ok(settingsJs.includes("/api/auth/pair/cancel"));
assert.ok(settingsJs.includes("data-pair-device-cancel"));
assert.ok(settingsJs.includes("request_id"));
assert.ok(settingsJs.includes("settings-pair-device-denied"));
assert.ok(settingsJs.includes("settings-pair-device-cancelled"));

const botbook = read("botbook/src/07-user-interface/apps/auth.md");
for (const phrase of [
  "SHA-256",
  "/api/auth/pair/approve",
  "/api/auth/pair/deny",
  "/api/auth/pair/cancel",
  "/api/auth/devices",
  "/api/auth/devices/:device_id/revoke",
  "/api/ai-accounts/free/pair/refresh",
  "/ws/free-router",
  "relay-scoped",
]) {
  assert.ok(botbook.includes(phrase), `BotBook documents ${phrase}`);
}
assert.ok(botbook.includes("auth_device_pairings") === false,
  "BotBook stays user-facing without internal table names");

const nodes = {};
const requestsLog = [];
const node = (id) => nodes[id] ||= {
  textContent: "", innerHTML: "", hidden: true, disabled: false, style: {},
  attrs: {}, events: {},
  getAttribute(k) { return this.attrs[k]; },
  setAttribute(k, v) { this.attrs[k] = v; },
  addEventListener(name, fn) { this.events[name] = fn; },
  closest() { return null; },
};
const sandbox = {
  document: {
    cookie: "csrf_token=abc",
    getElementById: node,
    addEventListener() {},
  },
  location: { href: "https://suite.example.test/suite/settings/index.html", origin: "https://suite.example.test" },
  localStorage: { getItem: () => null, setItem: () => {} },
  fetch: (url, options) => {
    requestsLog.push({ url, options });
    const body = url.includes("/status")
      ? { active: true, status: "approved", request_id: "r1", request: { expires_at: new Date(Date.now() + 300000).toISOString() } }
      : url.includes("/cancel")
        ? { success: true, status: "cancelled", request_id: "r1" }
        : { success: true, status: "approved", request_id: "r1",
            pairing: { code: "PAIR-LOGN-4638", expires_in: 300, expires_at: new Date(Date.now() + 300000).toISOString() } };
    return Promise.resolve({ ok: true, json: () => Promise.resolve(body) });
  },
  console,
  setInterval: () => 1,
  clearInterval() {},
  Date,
};
sandbox.window = sandbox;
vm.runInNewContext(settingsJs, sandbox);
(async () => {
  sandbox.GBSettingsPairing.start();
  await new Promise(setImmediate);
  await sandbox.GBSettingsPairing.cancel();
  const cancel = requestsLog.find((entry) => entry.url === "/api/auth/pair/cancel");
  assert.ok(cancel, "cancel calls the explicit cancel endpoint");
  assert.match(cancel.options.body, /"request_id":"r1"/);
  assert.match(nodes["settings-pair-device-status"].textContent, /cancelled/i);
  console.log("issue 4638 durable pairing: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
