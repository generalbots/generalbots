#!/usr/bin/env node
"use strict";

/*
 * #4638 — Login & Free AI browser pairing: QR/device authorization generated
 * from an already signed-in General Bots page.
 *
 * Deterministic offline regression covering the committed fixture, all ten
 * locale catalogs, the settings/login pairing UI, and the server pairing
 * contracts. Run:
 *   node botui/ui/suite/tests/issue_4638_login_free_ai_pairing_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const LOGIN_KEYS = [
  "login-pair-toggle",
  "login-pair-title",
  "login-pair-help",
  "login-pair-code-label",
  "login-pair-code-placeholder",
  "login-pair-submit",
  "login-pair-cancel",
  "login-pair-cancelled",
  "login-pair-signing-in",
  "login-pair-success",
  "login-pair-free-ai-code",
  "login-pair-error-empty",
  "login-pair-error-invalid",
  "login-pair-error-expired",
  "login-pair-error-unavailable",
  "login-pair-error-failed",
];

const SETTINGS_KEYS = [
  "settings-ai-pair-qr-alt",
  "settings-ai-pair-open",
  "settings-ai-pair-expires",
  "settings-pair-device-title",
  "settings-pair-device-desc",
  "settings-pair-device-action-title",
  "settings-pair-device-action-desc",
  "settings-pair-device-start",
  "settings-pair-device-regenerate",
  "settings-pair-device-code-label",
  "settings-pair-device-open",
  "settings-pair-device-expires",
  "settings-pair-device-expired",
  "settings-pair-device-claimed",
  "settings-pair-device-inactive",
  "settings-pair-device-error",
  "settings-pair-device-unavailable",
  "settings-pair-device-qr-alt",
];

function assertKeys(catalog, keys, label) {
  for (const key of keys) {
    assert.match(
      catalog,
      new RegExp(`^${key.replace(/-/g, "\\-")} = .+`, "m"),
      `${label} must define ${key}`
    );
  }
}

// 1. Deterministic fixture (same codes/user/expiry on every read; seed is idempotent).
const fixtureRaw = read("botserver/crates/botsecurity-auth/fixtures/device_pairing_4638.json");
const fixture = JSON.parse(fixtureRaw);
assert.strictEqual(fixture.issue, 4638);
assert.strictEqual(fixture.ttl_seconds, 600);
assert.strictEqual(fixture.login.code, "PAIR-LOGN-4638");
assert.strictEqual(fixture.free_ai.code, "PAIR-FREE-4638");
assert.notStrictEqual(fixture.login.code, fixture.free_ai.code);
assert.strictEqual(fixture.login.user_id, fixture.free_ai.user_id);
assert.strictEqual(fixture.login.user_id, "11111111-1111-4111-8111-111111111111");
assert.strictEqual(fixture.login.expires_at, 1800000000);
assert.strictEqual(fixture.free_ai.expires_at, 1800000000);
assert.strictEqual(JSON.stringify(JSON.parse(fixtureRaw)), JSON.stringify(fixture));
for (const entry of [fixture.login, fixture.free_ai]) {
  assert.match(entry.code, /^[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/);
  assert.ok(entry.code.replace(/[^A-Z0-9]/g, "").length <= 12, "codes stay scannable");
}

const pairingMod = read("botserver/crates/botsecurity-auth/src/device_pairing/mod.rs");
const fixtureMod = read("botserver/crates/botsecurity-auth/src/device_pairing/fixture.rs");
const pairingTests = read("botserver/crates/botsecurity-auth/src/device_pairing/tests.rs");
assert.ok(pairingMod.includes("pub enum PairingKind"));
assert.ok(/Login\s*,/.test(pairingMod));
assert.ok(/FreeAi\s*,/.test(pairingMod));
assert.ok(pairingMod.includes('"login"') && pairingMod.includes('"free-ai"'));
assert.ok(pairingMod.includes("pub fn seed("));
assert.ok(pairingMod.includes("pub fn claim("));
assert.ok(pairingMod.includes("CODE_TTL_SECS: i64 = 10 * 60"));
assert.ok(fixtureMod.includes("DEVICE_PAIRING_FIXTURE_JSON"));
assert.ok(fixtureMod.includes("seed_fixture_in"));
assert.ok(fixtureMod.includes("reset_and_seed_fixture_in"));
assert.ok(pairingTests.includes("seed_fixture_in(&mut store, &fixture)"));
assert.ok(pairingTests.includes("committed_fixture_is_valid_and_seeding_is_idempotent"));
for (const forbidden of ["#[allow", ".unwrap(", ".expect(", "panic!(", "todo!(", "unimplemented!("]) {
  assert.ok(!pairingMod.includes(forbidden), `pairing store must not contain ${forbidden}`);
  assert.ok(!fixtureMod.includes(forbidden), `fixture module must not contain ${forbidden}`);
  assert.ok(!pairingTests.includes(forbidden), `pairing tests must not contain ${forbidden}`);
}

// 2. Backend contracts: server-generated QR, login claim sets HttpOnly cookie,
//    public route + CSRF same-origin exemption are declared.
const freeRs = read("botserver/src/main_module/routes/ai_accounts/free.rs");
const loginPairRs = read("botserver/src/main_module/routes/ai_accounts/device_pairing.rs");
const aiAccountsRs = read("botserver/src/main_module/routes/ai_accounts.rs");
const publicRoutes = read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
const rbacPublic = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
const csrfConfig = read("botserver/src/main_module/server/run_axum_server_csrf_config.rs");

assert.ok(freeRs.includes("qrcode::QrCode::new"));
assert.ok(freeRs.includes("verification_uri_complete"));
assert.ok(freeRs.includes("qr_svg"));
assert.ok(freeRs.includes("PairingKind::FreeAi"));
assert.ok(freeRs.includes("login_base_url"));
assert.ok(freeRs.includes("GB_LOGIN_URL"));
assert.ok(freeRs.includes("free::pairing_payload") || freeRs.includes("pairing_payload("));
assert.ok(loginPairRs.includes("/api/auth/pair/start") || aiAccountsRs.includes("/api/auth/pair/start"));
assert.ok(loginPairRs.includes("pub async fn pair_start"));
assert.ok(loginPairRs.includes("pub async fn pair_status"));
assert.ok(loginPairRs.includes("pub async fn pair_claim"));
assert.ok(loginPairRs.includes("HttpOnly"));
assert.ok(loginPairRs.includes("SameSite=Lax"));
assert.ok(loginPairRs.includes("create_suite_session"));
assert.ok(!loginPairRs.includes("access_token"), "login pairing response must not echo a token");
assert.ok(aiAccountsRs.includes('"/api/auth/pair/start"'));
assert.ok(aiAccountsRs.includes('"/api/auth/pair/status"'));
assert.ok(aiAccountsRs.includes('"/api/auth/pair/claim"'));
assert.ok(aiAccountsRs.includes('"/api/ai-accounts/free/pair"'));
assert.ok(publicRoutes.includes('routes.credential(Method::POST, "/api/auth/pair/claim")'));
assert.ok(rbacPublic.includes('RoutePermission::new("/api/auth/pair/claim", "POST", "").with_anonymous(true)'));
assert.ok(csrfConfig.includes('"/api/auth/pair/claim".into()'));
assert.ok(csrfConfig.includes("origin_check_paths"));
assert.ok(!/(api\.qrserver|chart\.googleapis|cdn\.)/i.test(freeRs), "QR generation stays local without a CDN or external QR service");

// 3. All ten locale catalogs define the new keys.
for (const locale of LOCALES) {
  assertKeys(read(`botlib/locales/${locale}/login.ftl`), LOGIN_KEYS, `${locale}/login.ftl`);
  assertKeys(read(`botlib/locales/${locale}/ui-settings.ftl`), SETTINGS_KEYS, `${locale}/ui-settings.ftl`);
}
for (const locale of ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const login = read(`botlib/locales/${locale}/login.ftl`);
  assert.ok(login.includes("login-pair-free-ai-code = ") && login.includes("{ $code }"), `${locale} Free AI code placeholder`);
  const settings = read(`botlib/locales/${locale}/ui-settings.ftl`);
  assert.ok(settings.includes("settings-ai-pair-expires = ") && settings.includes("{ $minutes }"), `${locale} expiry placeholder`);
}

// 4. Login page: code/QR panel wired to the claim endpoint.
const loginIndex = read("botui/ui/login/index.html");
const pairJs = read("botui/ui/login/js/pair-device.js");
const pairCss = read("botui/ui/login/js/pair-device.css");
assert.ok(!/<style[\s>]/i.test(loginIndex), "login page keeps no inline style block");
assert.ok(loginIndex.includes('/js/pair-device.css?v=1'));
assert.ok(loginIndex.includes('/js/pair-device.js'));
assert.ok(loginIndex.includes('id="pair-device-toggle"'));
assert.ok(loginIndex.includes('id="pair-device-panel"'));
assert.ok(loginIndex.includes('id="pair-device-form"'));
assert.ok(loginIndex.includes('id="pair-device-code"'));
assert.ok(loginIndex.includes('id="pair-device-status"'));
assert.ok(loginIndex.includes('id="pair-device-cancel"') && loginIndex.includes('type="button"'), "login pairing offers an explicit cancel action");
assert.ok(loginIndex.includes('role="status" aria-live="polite"'));
for (const key of LOGIN_KEYS.slice(0, 6)) {
  assert.ok(loginIndex.includes(`"${key}"`), `login page uses ${key}`);
}
assert.ok(pairJs.includes("/api/auth/pair/claim"));
assert.ok(pairJs.includes("window.GBPairDevice"));
assert.ok(pairJs.includes("purpose") && pairJs.includes("free-ai"));
assert.ok(pairJs.includes("login-pair-free-ai-code"));
assert.ok(pairJs.includes("login-pair-error-invalid"));
assert.ok(pairJs.includes("credentials: \"same-origin\""));
assert.ok(pairJs.includes("AbortController"));
assert.ok(pairJs.includes("history.replaceState"));
assert.ok(pairJs.includes('addEventListener("localeChanged"'), "pairing status refreshes on locale change");
assert.ok(pairJs.includes("refreshLocale") && pairJs.includes("setLocalizedStatus"), "dynamic pairing copy has locale refresh");
assert.ok(!/localStorage\.setItem\(["'](?:management_token|gb-access-token)/.test(pairJs),
  "login pairing never writes a session token to localStorage");
const stripCssComments = (text) => text.replace(/\/\*[\s\S]*?\*\//g, "");
assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(stripCssComments(pairCss)), "login pairing CSS uses identity tokens, not hex colors");
assert.ok(pairCss.includes("var(--id-focus)"));
assert.ok(pairCss.includes("var(--id-line)"));

// 5. Settings → AI accounts: QR plus manual-code fallback.
const aiAccountsJs = read("botui/ui/suite/settings/settings-ai-accounts.js");
assert.ok(aiAccountsJs.includes("function pairingOf"));
assert.ok(aiAccountsJs.includes("function pairingHtml"));
assert.ok(aiAccountsJs.includes("account.pairing_code"), "keeps manual pairing_code fallback");
assert.ok(aiAccountsJs.includes("safeSvg(pairing.qr_svg)"));
assert.ok(aiAccountsJs.includes("settings-ai-pair-qr-alt"));
assert.ok(aiAccountsJs.includes("settings-ai-pair-open"));
assert.ok(aiAccountsJs.includes("data-ai-pairing-slot"));
assert.ok(aiAccountsJs.includes("X-CSRF-Token"));
assert.ok(aiAccountsJs.includes('credentials: "same-origin"'));

// 6. Settings → Security: signed-in page generates the login device QR/code.
const securityPartial = read("botui/ui/suite/settings/partials/01_profile_security.html");
const settingsIndex = read("botui/ui/suite/settings/index.html");
const pairingSettingsJs = read("botui/ui/suite/settings/settings-pairing.js");
const pairingSettingsCss = read("botui/ui/suite/settings/settings-pairing.css");
assert.ok(securityPartial.includes('id="security-pairing-card"'));
assert.ok(securityPartial.includes('id="settings-pair-device-start"'));
assert.ok(securityPartial.includes('id="settings-pair-device-result"'));
assert.ok(securityPartial.includes('id="settings-pair-device-status"'));
assert.ok(securityPartial.includes('role="status" aria-live="polite"'));
for (const key of ["settings-pair-device-title", "settings-pair-device-desc", "settings-pair-device-start"]) {
  assert.ok(securityPartial.includes(`data-i18n="${key}"`), `security partial uses ${key}`);
}
assert.ok(settingsIndex.includes('/suite/settings/settings-pairing.js?v=3'));
assert.ok(settingsIndex.includes('/suite/settings/settings-pairing.css?v=2'));
assert.match(pairingSettingsCss, /\.settings-pair-device-result\[hidden\]\s*\{\s*display: none;/);
assert.match(pairingSettingsCss, /#security-pairing-card :is\(button, a\)\s*\{[^}]*min-block-size: 44px;/);
assert.ok(pairingSettingsJs.includes("/api/auth/pair/start"));
assert.ok(pairingSettingsJs.includes("/api/auth/pair/status"));
assert.ok(pairingSettingsJs.includes("window.GBSettingsPairing"));
assert.ok(pairingSettingsJs.includes("settings-pair-device-inactive"));
assert.ok(pairingSettingsJs.includes("safeSvg(pairing.qr_svg)"));
assert.ok(pairingSettingsJs.includes("X-CSRF-Token"));
assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(stripCssComments(pairingSettingsCss)), "pairing settings CSS uses identity tokens");
assert.ok(!/localStorage\.setItem/.test(pairingSettingsJs), "settings pairing stores no token");

// 6b. Durable PostgreSQL pairing state and paired-device revocation.
const migrationUp = read("botserver/migrations/7.2.6-auth-device-pairings/up.sql");
const migrationTokens = read("botserver/migrations/7.2.6-auth-device-pairings-tokens/up.sql");
const pgPairing = read("botserver/crates/botsecurity-auth/src/device_pairing/postgres.rs");
const pgRequests = read("botserver/crates/botsecurity-auth/src/device_pairing/requests.rs");
const pgGrants = read("botserver/crates/botsecurity-auth/src/device_pairing/grants.rs");
const postgresContract = pgPairing + "\n" + pgGrants;
const deviceTokens = read("botserver/crates/botcoredirectory/src/auth_routes/device_tokens.rs");
const mainBody = read("botserver/src/main_body.rs");
assert.ok(pairingMod.includes("pub mod postgres"));
assert.ok(pairingMod.includes("hash_pairing_code") && pairingMod.includes("grant_is_revoked"));
assert.ok(migrationUp.includes("auth_device_pairings") && migrationUp.includes("auth_device_grants"));
assert.ok(migrationUp.includes("code_hash VARCHAR(64) NOT NULL UNIQUE"));
assert.ok(migrationUp.includes("token_hash VARCHAR(64) NOT NULL UNIQUE"));
assert.ok(migrationUp.includes("revoked_at TIMESTAMPTZ NULL"));
assert.ok(migrationUp.includes("WHERE status = 'pending'"), "single pending request per user/purpose");
assert.ok(migrationTokens.includes("refresh_token_hash VARCHAR(64) NULL"));
assert.ok(migrationTokens.includes("device_platform VARCHAR(120)"));
assert.ok(!fs.existsSync(path.join(ROOT, "botserver/migrations/7.2.6-device-pairing")), "single canonical pairing schema only");
assert.ok(pgPairing.includes("Sha256::digest") && pgPairing.includes("hash_token"));
assert.ok(postgresContract.includes("grant_is_revoked") && postgresContract.includes("revoke_grant"));
assert.ok(postgresContract.includes("list_grants") && postgresContract.includes("record_grant"));
assert.ok(pgRequests.includes("FOR UPDATE"), "single-use transitions lock the request row");
assert.ok(pgRequests.includes("status = 'claimed'") && pgRequests.includes("expires_at > NOW()") || pgRequests.includes("row.expires_at <= Utc::now()"));
assert.ok(!/create_pairing_code\(|active_pairing_code\(|claim_pairing_code\(/.test(freeRs),
  "free AI routes use the durable store, not the process-local store");
assert.ok(!/create_pairing_code\(|active_pairing_code\(|claim_pairing_code\(/.test(loginPairRs),
  "login routes use the durable store, not the process-local store");
assert.ok(loginPairRs.includes("pair_deny") && loginPairRs.includes("list_devices") && loginPairRs.includes("revoke_device"));
assert.ok(loginPairRs.includes("/api/auth/pair/deny") || aiAccountsRs.includes("/api/auth/pair/deny"));
assert.ok(aiAccountsRs.includes("/api/auth/devices") && aiAccountsRs.includes("/api/auth/pair/devices"));
assert.ok(aiAccountsRs.includes('"/api/ai-accounts/free/pair/refresh"'));
assert.ok(freeRs.includes("issue_relay_tokens") && freeRs.includes("pair_free_refresh"));
assert.ok(loginPairRs.includes("issue_login_token") && loginPairRs.includes("device_label"));
assert.ok(deviceTokens.includes("device_login_token_active") && deviceTokens.includes("gb_dev_"));
assert.ok(mainBody.includes("device_login_token_active"));
const freeRouterWs = read("botserver/src/main_module/routes/free_router_ws.rs");
assert.ok(freeRouterWs.includes("validate_relay_token") && freeRouterWs.includes("touch_grant"));
assert.ok(freeRouterWs.includes("device-revoked") && freeRouterWs.includes("revocation_check"));
assert.ok(!freeRouterWs.includes("resolve_token_user"), "/ws/free-router accepts only scoped relay tokens");
const pluginRouter = read("botplugin/llm-router.js");
assert.ok(pluginRouter.includes("/api/ai-accounts/free/pair/refresh"));
assert.ok(pluginRouter.includes("refreshAuthToken") && pluginRouter.includes("authTokenExpiresAt"));
assert.ok(pluginRouter.includes("device-revoked") && pluginRouter.includes("refreshToken"));
assert.ok(publicRoutes.includes('routes.credential(Method::POST, "/api/auth/pair/deny")'));
assert.ok(rbacPublic.includes('RoutePermission::new("/api/auth/pair/deny", "POST", "").with_anonymous(true)'));
assert.ok(publicRoutes.includes('routes.credential(Method::POST, "/api/ai-accounts/free/pair/refresh")'));
assert.ok(csrfConfig.includes('"/api/auth/pair/deny".into()'));
assert.ok(csrfConfig.includes('"/api/ai-accounts/free/pair/refresh".into()'));
assert.ok(securityPartial.includes('id="settings-pair-devices"'));
assert.ok(pairingSettingsJs.includes("/api/auth/pair/devices"));
assert.ok(pairingSettingsJs.includes("/revoke"));
assert.ok(pairingSettingsJs.includes("data-pair-device-revoke"));
assert.ok(pairingSettingsJs.includes("loadDevices") && pairingSettingsJs.includes("revokeDevice"));
assert.ok(pairJs.includes("/api/auth/pair/deny"));
assert.ok(pairJs.includes("device_label") && pairJs.includes("device_name") && pairJs.includes("platform"));
assert.ok(pairJs.includes("pairing-request-denied") && pairJs.includes("pairing-cross-origin"));
for (const locale of LOCALES) {
  const settingsCatalog = read(`botlib/locales/${locale}/ui-settings.ftl`);
  for (const key of [
    "settings-pair-device-list-title",
    "settings-pair-device-list-empty",
    "settings-pair-device-unknown",
    "settings-pair-device-purpose-login",
    "settings-pair-device-purpose-free-ai",
    "settings-pair-device-last-seen",
    "settings-pair-device-revoke",
    "settings-pair-device-revoked",
    "settings-pair-device-load-failed",
  ]) {
    assert.ok(settingsCatalog.includes(`${key} = `), `${locale} missing ${key}`);
  }
}

// 7. BotBook documents the behavior.
const botbook = read("botbook/src/07-user-interface/apps/auth.md");
assert.ok(botbook.includes("Device pairing (#4638)"));
assert.ok(botbook.includes("/api/auth/pair/start"));
assert.ok(botbook.includes("/api/auth/pair/claim"));
assert.ok(botbook.includes("Free AI browser pairing"));
assert.ok(botbook.includes("auth_device_pairings") === false, "BotBook stays user-facing without internal table names");
assert.ok(botbook.includes("SHA-256") && botbook.includes("/api/auth/pair/deny") && botbook.includes("/api/auth/pair/devices"));

// 8. Pure JS helpers load and normalize codes deterministically.
const vm = require("vm");
const pairSandbox = {
  document: { readyState: "loading", cookie: "", getElementById: () => null, addEventListener: () => {} },
  location: {
    href: "https://login.generalbots.example/login?pair=PAIR-LOGN-4638&purpose=free-ai",
    origin: "https://login.generalbots.example",
    pathname: "/login",
    search: "?pair=PAIR-LOGN-4638&purpose=free-ai",
    hash: "",
  },
  history: { replaceState: () => {} },
  URL,
  URLSearchParams,
  AbortController,
  setTimeout,
  clearTimeout,
  console,
  localStorage: { removeItem: () => {}, setItem: () => {} },
  sessionStorage: { removeItem: () => {} },
  fetch: () => Promise.resolve({ ok: true, text: () => Promise.resolve("{}") }),
};
pairSandbox.window = pairSandbox;
vm.runInNewContext(pairJs, pairSandbox);
assert.strictEqual(pairSandbox.GBPairDevice.normalizeCode(" pair-logn-4638 "), "PAIRLOGN4638");
assert.strictEqual(pairSandbox.GBPairDevice.formatCode("pairlogn4638"), "PAIR-LOGN-4638");
assert.strictEqual(typeof pairSandbox.GBPairDevice.refreshLocale, "function");
const parsedQuery = pairSandbox.GBPairDevice.readQuery();
assert.strictEqual(parsedQuery.code, "PAIRLOGN4638");
assert.strictEqual(parsedQuery.purpose, "free-ai");

// A login QR opens a prefilled confirmation form. Scanning/opening the URL
// must not claim the pairing or set a session until the person submits it.
const loginPairNodes = {};
function loginPairNode(id) {
  return loginPairNodes[id] ||= {
    value: "", hidden: id === "pair-device-panel", attrs: {}, events: {},
    classList: { add() {}, remove() {} },
    addEventListener(name, fn) { this.events[name] = fn; },
    setAttribute(name, value) { this.attrs[name] = value; },
    focus() { this.focused = true; },
  };
}
let claimRequests = 0;
const loginConfirmSandbox = {
  document: { readyState: "complete", getElementById: loginPairNode },
  location: {
    href: "https://login.generalbots.example/login?pair=PAIR-LOGN-4638",
    origin: "https://login.generalbots.example",
  },
  history: { replaceState() {} },
  URL, URLSearchParams, AbortController, setTimeout, clearTimeout,
  fetch: () => {
    claimRequests += 1;
    return Promise.resolve({ ok: false, status: 400,
      text: () => Promise.resolve('{"error":"pairing-invalid-code"}') });
  },
};
loginConfirmSandbox.window = loginConfirmSandbox;
vm.runInNewContext(pairJs, loginConfirmSandbox);
assert.strictEqual(claimRequests, 0, "opening a login QR requires explicit confirmation");
assert.strictEqual(loginPairNode("pair-device-code").value, "PAIR-LOGN-4638");
assert.strictEqual(loginPairNode("pair-device-panel").hidden, false);
loginConfirmSandbox.onPairDeviceSubmit({ preventDefault() {} });
assert.strictEqual(claimRequests, 1, "explicit form submission claims the code");

const settingsSandbox = {
  document: { cookie: "", getElementById: () => null, addEventListener: () => {} },
  location: { href: "https://suite.generalbots.example/suite/settings/index.html", origin: "https://suite.generalbots.example" },
  localStorage: { getItem: () => null, setItem: () => {} },
  fetch: () => Promise.resolve({ ok: true, json: () => Promise.resolve({}) }),
  console,
  setInterval,
  clearInterval,
  Date,
};
settingsSandbox.window = settingsSandbox;
vm.runInNewContext(pairingSettingsJs, settingsSandbox);
assert.strictEqual(typeof settingsSandbox.GBSettingsPairing.start, "function");
assert.ok(settingsSandbox.GBSettingsPairing.expiresText(Date.now() + 600000).length > 0);

console.log("issue 4638 login & Free AI browser pairing: PASS");
