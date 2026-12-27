#!/usr/bin/env node
"use strict";

/*
 * #4593 — Cloud Google/Microsoft OIDC login offline contract.
 * Run: node botui/ui/suite/tests/issue_4593_oidc_login_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const oidc = require(path.join(ROOT, "botui/ui/login/js/login-oidc.js"));

const index = read("botui/ui/login/index.html");
const css = read("botui/ui/login/js/login-oidc.css");
const js = read("botui/ui/login/js/login-oidc.js");
const fixture = JSON.parse(read("botserver/crates/botcloud/fixtures/oidc_login_4593.json"));
const tokens = JSON.parse(read("botserver/crates/botsecurity-auth/src/oidc_login/fixtures/id_tokens_4593.json"));

// Login shell keeps the password form and renders provider buttons into the slot.
assert.ok(index.includes('id="login-provider-slot"'), "login has provider slot");
assert.ok(index.includes('id="login-or-divider"'), "login has provider divider");
assert.ok(index.includes('id="login-form"'), "login keeps password form");
assert.ok(index.includes('id="login-btn"'), "login keeps password submit");
assert.ok(index.includes('action="/login"'), "login keeps password POST target");
assert.ok(index.includes('/js/login-oidc.js'), "login loads OIDC module");
assert.ok(index.includes('/js/login-oidc.css?v=1'), "login loads OIDC styles");
assert.ok(index.indexOf('/js/cloud-auth.js') < index.indexOf('/js/login-oidc.js'), "OIDC init after auth helpers");

// Design-system tokens only, no ad-hoc colors, no CDN/external assets.
assert.ok(css.includes(".auth-provider-btn"), "CSS styles provider buttons");
assert.ok(css.includes("var(--id-surface-solid)"), "CSS uses identity surface token");
assert.ok(css.includes("var(--id-line)"), "CSS uses identity line token");
assert.ok(css.includes("var(--id-focus)"), "CSS uses identity focus token");
assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(css), "CSS has no hex color literals");
assert.ok(!/rgba?\(/.test(css), "CSS has no rgb color literals");
assert.ok(!/https?:\/\//.test(js), "JS has no external URLs");
assert.ok(!/https?:\/\//.test(css), "CSS has no external URLs");

// Discovery sanitization: only enabled known providers with the exact start URL.
const providers = oidc.sanitizeProviders([
  { id: "google", name: "Google", start_url: "/api/cloud/auth/oauth/google/start" },
  { id: "microsoft", name: "Microsoft", start_url: "/api/cloud/auth/oauth/microsoft/start" },
  { id: "google", name: "Duplicate", start_url: "/api/cloud/auth/oauth/google/start" },
  { id: "evil", name: "Evil", start_url: "/api/cloud/auth/oauth/evil/start" },
  { id: "google", name: "Injected", start_url: "https://evil.example/start" },
  { id: "microsoft", name: "Wrong URL", start_url: "/api/cloud/auth/oauth/google/start" },
  null,
  "google"
]);
assert.deepStrictEqual(providers.map((p) => p.id), ["google", "microsoft"]);
assert.strictEqual(providers[0].start_url, "/api/cloud/auth/oauth/google/start");
assert.strictEqual(providers[1].start_url, "/api/cloud/auth/oauth/microsoft/start");
assert.deepStrictEqual(oidc.sanitizeProviders(null), []);
assert.deepStrictEqual(oidc.sanitizeProviders({ providers: [] }), []);
assert.strictEqual(oidc.sanitizeStartUrl("google", "https://evil.example/start"), "");
assert.strictEqual(oidc.sanitizeStartUrl("unknown", "/api/cloud/auth/oauth/unknown/start"), "");

// Every required user-facing state has a localized key and English fallback.
const requiredStates = [
  "access_denied", "provider_denied", "email_unverified", "account_not_linked",
  "account_disabled", "account_conflict", "invalid_state", "provider_unavailable",
  "tenant_not_allowed", "invalid_token", "signin_failed"
];
for (const code of requiredStates) {
  assert.ok(oidc.ERROR_KEYS[code], `missing error state ${code}`);
  const message = oidc.errorMessage(code);
  assert.ok(message && !/^login-/.test(message), `missing fallback copy for ${code}`);
}
assert.strictEqual(oidc.errorMessage("unknown_code"), oidc.errorMessage("signin_failed"));
assert.strictEqual(oidc.errorMessage(""), "");
assert.ok(js.includes('addEventListener("localeChanged"'), "OIDC labels and errors refresh on locale change");
assert.ok(js.includes("refreshProviderLabels") && js.includes("refreshError"), "dynamic OIDC copy has explicit locale refresh");

// Fixture discovery keeps only enabled providers.
const enabledFixture = fixture.providers.filter((p) => p.enabled);
assert.deepStrictEqual(enabledFixture.map((p) => p.id), ["google"]);
assert.strictEqual(fixture.providers.find((p) => p.id === "microsoft").enabled, false);
// Account takeover/email spoofing fixture is explicitly denied.
const unverified = fixture.account_cases.find((c) => c.name === "unverified_spoofed_email_is_denied");
assert.ok(unverified && unverified.expect === "deny:email_unverified");
// Token fixture has the security cases required by the issue.
for (const name of [
  "google_valid", "google_unverified", "google_wrong_nonce", "google_wrong_audience",
  "google_wrong_issuer", "google_expired", "google_bad_signature", "google_alg_none",
  "microsoft_valid", "microsoft_wrong_tenant", "microsoft_unverified"
]) {
  assert.ok(typeof tokens.tokens[name] === "string" && tokens.tokens[name].length > 20, name);
}
assert.ok(tokens.jwks.keys.some((k) => k.kty === "RSA" && k.kid === "fixture-key-1"));

// All ten locale catalogs expose the new keys with non-empty values.
const keys = [
  "login-oauth-google", "login-oauth-microsoft", "login-oauth-loading",
  "login-oauth-cancelled", "login-oauth-denied", "login-oauth-email-unverified",
  "login-oauth-account-not-linked", "login-oauth-account-disabled",
  "login-oauth-account-conflict", "login-oauth-invalid-state",
  "login-oauth-provider-unavailable", "login-oauth-tenant-not-allowed",
  "login-oauth-invalid-token", "login-oauth-error"
];
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/login.ftl`);
  for (const key of keys) {
    const pattern = new RegExp(`^${key} = .+$`, "m");
    assert.ok(pattern.test(catalog), `${locale} missing ${key}`);
  }
}

// Backend contracts: routes are declared public only for GET and secrets never
// enter browser-facing URLs or fixtures.
const cloudApi = read("botserver/crates/botcloud/src/api/mod.rs");
assert.ok(cloudApi.includes('"/api/cloud/auth/oauth/:provider/start"'));
assert.ok(cloudApi.includes('"/api/cloud/auth/oauth/:provider/callback"'));
const publicRoutes = read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
assert.ok(publicRoutes.includes('"/api/cloud/auth/oauth/:provider/start"'));
assert.ok(publicRoutes.includes('"/api/cloud/auth/oauth/:provider/callback"'));
const rbacRoutes = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
assert.ok(rbacRoutes.includes('"/api/cloud/auth/oauth/:provider/start"'));
assert.ok(rbacRoutes.includes('"/api/cloud/auth/oauth/:provider/callback"'));
const startSource = read("botserver/crates/botcloud/src/api/oidc_login/start.rs");
const handlerStart = startSource.indexOf("pub(crate) async fn handle_oidc_start");
assert.ok(handlerStart >= 0, "start handler exists");
assert.ok(
  startSource.indexOf("load_provider_runtime", handlerStart) <
    startSource.indexOf("build_authorization_url", handlerStart),
  "disabled providers are rejected before any redirect"
);
const callbackSource = read("botserver/crates/botcloud/src/api/oidc_login/callback.rs");
for (const marker of ["verify_browser_nonce", "verify_id_token", "resolve_account", "session_redirect_response", "record_oidc_audit"]) {
  assert.ok(callbackSource.includes(marker), `callback missing ${marker}`);
}
const sessionSource = read("botserver/crates/botcloud/src/api/oidc_login/session.rs");
for (const marker of ["session_cookie_header", "resolve_rbac_roles", "persist_session", "generate_jti"]) {
  assert.ok(sessionSource.includes(marker), `session missing ${marker}`);
}
assert.ok(!JSON.stringify(fixture).includes("client_secret"), "fixture has no client secret");
assert.ok(!JSON.stringify(tokens).includes("PRIVATE KEY"), "fixture has no private key");

console.log("issue 4593 OIDC login offline contract: PASS");
