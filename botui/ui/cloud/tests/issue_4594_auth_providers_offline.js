#!/usr/bin/env node
"use strict";

/*
 * #4594 — Cloud super-admin Authentication → Identity providers offline contract.
 * Run: node botui/ui/cloud/tests/issue_4594_auth_providers_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const Data = require("../js/cloud-auth-providers-data.js");
const Render = require("../js/cloud-auth-providers-render.js");
const fixture = JSON.parse(read("botserver/crates/botcloud/fixtures/auth_providers_4594.json"));

const html = read("botui/ui/cloud/admin.html");
const css = read("botui/ui/cloud/css/cloud-auth-providers.css");
const controller = read("botui/ui/cloud/js/cloud-auth-providers.js");
const formJs = read("botui/ui/cloud/js/cloud-auth-providers-form.js");
const sidebar = read("botui/ui/cloud/partials/sidebar.html");
const cloudJs = read("botui/ui/cloud/js/cloud.js");
const shellJs = read("botui/ui/cloud/js/cloud-shell.js");
const contextJs = read("botui/ui/cloud/js/cloud-shell-context.js");
const cloudThemeJs = read("botui/ui/cloud/js/cloud-theme.js");
const loginThemeJs = read("botui/ui/login/js/login-theme.js");
const viewRs = read("botserver/crates/botcloud/src/auth_providers/view.rs");
const testsRs = read("botserver/crates/botcloud/src/auth_providers/tests.rs");

// Page shell, navigation and API wiring.
['cloud-shell.js', 'cloud-shell-context.js', 'cloud-shell-nav.js', 'cloud-hx.js', 'i18n-lite.js',
 'gb-shared.js', 'cloud-theme.js', 'cloud-auth-providers-data.js',
 'cloud-auth-providers-render.js', 'cloud-auth-providers-form.js',
 'cloud-auth-providers.js', 'cloud.js'].forEach((name) => {
  assert.ok(html.includes(name), `admin page loads ${name}`);
});
assert.ok(html.includes('/cloud/css/cloud-auth-providers.css'), "page links scoped provider CSS");
assert.ok(html.includes('data-i18n-document-title="cloud-auth-providers-document-title"'), "localized title");
assert.ok(html.includes('id="provider-list"'), "page renders provider list");
assert.ok(html.includes('id="provider-form"'), "page renders provider detail form");
assert.ok(html.includes('id="auth-client-secret"') && html.includes('type="password"'), "secret field is write-only password input");
assert.ok(html.includes('id="auth-test-result"') && html.includes('aria-live="polite"'), "test result is a live status region");
assert.ok(html.includes('id="auth-secret-status"') && html.includes('role="status"'), "secret state is announced");
assert.ok(html.includes('id="auth-detail-status"') && html.includes('data-i18n="cloud-auth-providers-status-not-configured"'), "detail status badge is localized before load");
assert.ok(html.includes('id="auth-detail-status"') && html.includes('aria-live="polite"'), "detail status badge is a live region");
assert.ok(html.includes('data-action="copy"') && html.includes('id="auth-login-url"'), "login/callback URIs have copy controls");
assert.ok(!/<script[^>]+src="https?:/.test(html), "no external scripts");
assert.ok(!/<link[^>]+href="https?:/.test(html), "no external stylesheets");
assert.ok(!/<style[\s>]/i.test(html), "no inline style block");
assert.ok(!/[\u2600-\u27BF\uD83C-\uDBFF]/u.test(html), "no emoji icons");

assert.ok(sidebar.includes('data-cloud-group="admin"'), "sidebar has admin group");
assert.ok(sidebar.includes('id="nav-auth-providers"'), "sidebar has identity-provider link");
assert.ok(sidebar.includes('href="/admin/authentication"'), "sidebar targets Authentication admin route");
assert.ok(/id="nav-group-admin"[^>]*style="display:none"/.test(sidebar), "admin nav group starts hidden");
assert.ok(cloudJs.includes('/admin/auth-providers'), "cloud shell probes the admin API before revealing nav");
assert.ok(cloudJs.includes("getElementById('nav-group-admin')"), "cloud shell reveals the admin group after probe");
assert.ok(contextJs.includes("/^\\/admin(\\/authentication)?(\\/|$)/"), "admin route maps to admin section");
assert.ok(shellJs.includes("admin: { key: 'cloud-section-admin'"), "admin section has a shell label");
assert.ok(html.includes('/admin/authentication') || sidebar.includes('/admin/authentication'), "admin route is addressable");

// Design-system tokens only.
assert.ok(css.includes('var(--id-surface-solid)'), "CSS consumes identity surface");
assert.ok(css.includes('var(--id-accent)') && css.includes('var(--id-focus)'), "CSS consumes accent and focus");
assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(css), "CSS has no hex colour literals");
assert.ok(!/rgba?\(/.test(css), "CSS has no rgb colour literals");
assert.ok(!/https?:\/\//.test(css), "CSS has no external URLs");
assert.ok(!/outline\s*:[^;{}]*var\(--id-focus\)/.test(css), "focus uses box-shadow, not outline");
assert.ok(/@media\s*\(max-width:\s*48rem\)/.test(css), "responsive breakpoint present");
assert.ok(css.includes('prefers-reduced-motion'), "reduced-motion support present");

// Data normalization and API rules.
const providers = Data.normalizeProviders(fixture.list_response);
assert.deepStrictEqual(providers.map((p) => p.provider), ["google", "microsoft"]);
assert.strictEqual(Data.statusFor(providers[0]), "enabled");
assert.strictEqual(Data.statusFor(providers[1]), "needs_attention");
assert.strictEqual(Data.statusFor(Data.defaultRecord("google")), "not_configured");
assert.strictEqual(Data.statusFor({ exists: true, enabled: false, configured: false, usable: false }), "disabled");

const tainted = Data.normalizeProvider({
  provider: "google",
  client_id: "id",
  redirect_uri: "https://login.example.com/cb",
  enabled: true,
  configured: true,
  usable: true,
  version: 1,
  client_secret: "LEAK-ME-NOT",
  secret: "ALSO-SECRET",
  access_token: "TOKEN-LEAK"
}, "google");
assert.ok(!JSON.stringify(tainted).includes("LEAK-ME-NOT"), "unknown secret field is dropped");
assert.ok(!JSON.stringify(tainted).includes("TOKEN-LEAK"), "unknown token field is dropped");
assert.ok(!Object.prototype.hasOwnProperty.call(tainted, "client_secret"), "normalized record has no secret field");

assert.deepStrictEqual(Data.parseDomains(" Example.COM, corp.example; example.com "), ["example.com", "corp.example", "example.com"]);
assert.strictEqual(Data.formatDomains(["example.com", "corp.example"]), "example.com, corp.example");
assert.strictEqual(Data.defaultRedirectUri("google", "http://localhost:4000/"), "http://localhost:4000/api/cloud/auth/oauth/google/callback");
assert.strictEqual(Data.defaultRedirectUri("google", "not-a-url"), "");
assert.strictEqual(Data.absoluteLoginUrl("microsoft", "https://login.example.com/"), "https://login.example.com/api/cloud/auth/oauth/microsoft/start");

const googleBody = Data.buildUpsertBody("google", {
  client_id: " id ",
  microsoft_tenant: "ignored",
  allowed_email_domains: "example.com, corp.example",
  redirect_uri: "https://login.example.com/cb",
  enabled: true,
  expected_version: 3
});
assert.strictEqual(googleBody.microsoft_tenant, null, "Google rejects tenant field");
assert.deepStrictEqual(googleBody.allowed_email_domains, ["example.com", "corp.example"]);
assert.strictEqual(googleBody.expected_version, 3);
assert.strictEqual(googleBody.enabled, true);
const microsoftBody = Data.buildUpsertBody("microsoft", {
  client_id: "ms-id", microsoft_tenant: "", redirect_uri: "https://login.example.com/cb", enabled: false
});
assert.strictEqual(microsoftBody.microsoft_tenant, "common", "Microsoft defaults to common");
assert.ok(!Object.prototype.hasOwnProperty.call(microsoftBody, "expected_version"), "new provider omits expected_version");
const secretBody = Data.buildSecretBody("super-secret", 4);
assert.strictEqual(secretBody.client_secret, "super-secret");
assert.strictEqual(secretBody.expected_version, 4);

assert.strictEqual(Data.errorEntry("stale_version")[0], "cloud-auth-providers-error-stale");
assert.strictEqual(Data.errorEntry("version_required")[0], "cloud-auth-providers-error-stale");
assert.strictEqual(Data.errorEntry("forbidden")[0], "cloud-auth-providers-error-forbidden");
assert.strictEqual(Data.errorEntry("invalid_tenant")[0], "cloud-auth-providers-error-tenant");
assert.strictEqual(Data.errorEntry("unknown"), null);
assert.strictEqual(Data.testStatusEntry("ok", true)[0], "cloud-auth-providers-test-ok");
assert.strictEqual(Data.testStatusEntry("missing_secret", false)[0], "cloud-auth-providers-test-missing-secret");

// Client request contract: auth, CSRF, body, endpoint.
const calls = [];
const originalWindow = global.window;
global.window = {
  GBSecurity: { csrfToken: () => "csrf-token-value" },
  GBShared: { auth: { token: () => "jwt-token-value" } },
  location: { hostname: "localhost", origin: "http://localhost:4000" }
};
const client = Data.createClient((url, init) => {
  calls.push({ url, init });
  return Promise.resolve({
    ok: true,
    status: 200,
    text: () => Promise.resolve(JSON.stringify({ provider: fixture.list_response.providers[0] }))
  });
});
Promise.resolve()
  .then(() => client.request("/google", { method: "PUT", body: googleBody }))
  .then(() => client.request("/google/secret", { method: "POST", body: secretBody }))
  .then(() => client.request("/google/test", { method: "POST" }))
  .then(() => {
    assert.strictEqual(calls.length, 3);
    assert.strictEqual(calls[0].url, "/api/cloud/admin/auth-providers/google");
    assert.strictEqual(calls[0].init.method, "PUT");
    assert.strictEqual(calls[0].init.credentials, "same-origin");
    assert.strictEqual(calls[0].init.headers.Authorization, "Bearer jwt-token-value");
    assert.strictEqual(calls[0].init.headers["X-CSRF-Token"], "csrf-token-value");
    assert.strictEqual(JSON.parse(calls[0].init.body).client_id, "id");
    assert.strictEqual(calls[1].url, "/api/cloud/admin/auth-providers/google/secret");
    assert.strictEqual(JSON.parse(calls[1].init.body).client_secret, "super-secret");
    assert.strictEqual(calls[2].url, "/api/cloud/admin/auth-providers/google/test");
    assert.ok(!("Content-Type" in calls[2].init.headers) || calls[2].init.body === undefined, "GET/POST without body sends no JSON body");
  })
  .then(() => { global.window = originalWindow; return runRenderChecks(); })
  .catch((error) => {
    global.window = originalWindow;
    console.error(error);
    process.exit(1);
  });

function runRenderChecks() {
  const helpers = {
    t: (key, fallback, params) => {
      let text = fallback;
      if (params) Object.keys(params).forEach((name) => { text = String(text).split("{" + name + "}").join(String(params[name])); });
      return text;
    },
    esc: (value) => String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch])),
    statusFor: Data.statusFor,
    loginUrl: (provider) => Data.absoluteLoginUrl(provider.provider, "https://login.example.com"),
    formatDate: (value) => String(value).slice(0, 10),
    selected: "google"
  };
  const rendered = Render.renderList(providers, helpers);
  assert.ok(rendered.includes("Google") && rendered.includes("Microsoft"), "renders both providers");
  assert.ok(rendered.includes("Enabled") && rendered.includes("Needs attention"), "renders provider states");
  assert.ok(rendered.includes("Stored in Vault (version 2)"), "shows secret configured version");
  assert.ok(rendered.includes("Not stored in Vault"), "shows missing secret");
  assert.ok(rendered.includes("https://login.example.com/api/cloud/auth/oauth/google/start"), "shows copyable login URL");
  assert.ok(rendered.includes("https://login.example.com/api/cloud/auth/oauth/google/callback"), "shows copyable callback URL");
  assert.ok(rendered.includes('data-action="copy"'), "card includes copy actions");
  assert.ok(rendered.includes('data-action="edit"'), "card includes edit action");
  assert.ok(!rendered.includes("client_secret"), "card never renders a secret field");

  const hostile = Data.normalizeProvider({
    provider: "microsoft",
    client_id: "<img src=x onerror=alert(1)>",
    redirect_uri: "javascript:alert(1)",
    enabled: true,
    configured: true,
    usable: true,
    version: 1
  }, "microsoft");
  const hostileHtml = Render.renderProviderCard(hostile, helpers);
  assert.ok(!hostileHtml.includes("<img src=x"), "client id is HTML-escaped");
  assert.ok(!hostileHtml.includes('href="javascript:'), "redirect URI is never emitted as a link");
  assert.ok(hostileHtml.includes("&lt;img src=x"), "escaped output present");

  const okResult = Render.renderTestResult("Google", fixture.test_outcomes[0], helpers);
  assert.strictEqual(okResult.ok, true);
  assert.strictEqual(okResult.tone, "ok");
  assert.ok(okResult.text.includes("Google:"));
  const failedResult = Render.renderTestResult("Microsoft", fixture.test_outcomes[1], helpers);
  assert.strictEqual(failedResult.ok, false);
  assert.strictEqual(failedResult.tone, "error");
  assert.ok(failedResult.text.includes("Store a client secret"));

  assert.strictEqual(Render.renderSecretState(providers[0], helpers), "Stored in Vault (version 2)");
  assert.strictEqual(Render.renderSecretState(providers[1], helpers), "Not stored in Vault");
  assert.strictEqual(Render.statusLabel("disabled", helpers), "Disabled");
  assert.strictEqual(Render.statusLabel("not_configured", helpers), "Not configured");
  assert.deepStrictEqual(Render.renderList([], helpers).includes("No identity providers"), true);

  // Controller safety: no secret persistence or logging.
  assert.ok(!controller.includes("localStorage"), "controller never stores provider data in localStorage");
  assert.ok(!formJs.includes("localStorage"), "form helper never stores provider data in localStorage");
  assert.ok(formJs.includes("secret.value = \"\""), "form helper clears the secret input");
  assert.ok(controller.includes("/secret"), "controller rotates secrets via the secret endpoint");
  assert.ok(controller.includes("/test"), "controller calls the test endpoint");
  assert.ok(!/console\.(log|error|warn)\([^)]*secret/i.test(controller), "controller does not log secrets");
  assert.ok(!/innerHTML\s*=\s*[^;]*client_secret/.test(controller), "controller never injects secret fields");
  assert.ok(controller.includes("localeChanged"), "dynamic labels re-render on locale changes");

  // Cloud appearance is shared with Assistant and Login.
  assert.ok(shellJs.includes("api.THEME_KEY = 'gb-theme'"), "Cloud shell stores the shared gb-theme key");
  assert.ok(shellJs.includes("gb-theme-pref"), "Cloud shell syncs the shared theme cookie");
  assert.ok(shellJs.includes("Domain=.generalbots.org"), "theme cookie uses the shared domain");
  assert.ok(shellJs.includes("api.LEGACY_THEME_KEY = 'gb-cloud-theme'"), "legacy cloud theme is still readable");
  assert.ok(shellJs.includes("data-color-scheme"), "theme applied via data-color-scheme");
  assert.ok(cloudThemeJs.includes("GBCloudShell.applyTheme"), "cloud theme control delegates to the sharing shell");
  assert.ok(cloudThemeJs.includes("gb-cloud-theme"), "cloud theme keeps legacy key compatibility");
  assert.ok(loginThemeJs.includes("gb-cloud-theme"), "login theme reads the legacy cloud preference");
  assert.ok(loginThemeJs.includes("gb-theme-pref"), "login theme honors the shared cookie");

  // API response adds copyable endpoints but never secret material.
  assert.ok(viewRs.includes('"login_url": start_url(meta.provider)'), "admin response exposes login_url");
  assert.ok(viewRs.includes('"callback_path": format!('), "admin response exposes callback_path");
  assert.ok(testsRs.includes("login_url") && testsRs.includes("callback_path"), "Rust tests cover endpoint fields");
  assert.ok(!viewRs.includes("client_secret:"), "admin response never carries client_secret");

  // All 10 locale catalogs carry every static and dynamic key.
  const htmlKeys = new Set();
  const attrPattern = /data-i18n(?:-[a-z-]+)?="(cloud-[a-z0-9-]+)"/g;
  let match;
  while ((match = attrPattern.exec(html))) htmlKeys.add(match[1]);
  const jsKeys = new Set();
  [controller, formJs, read("botui/ui/cloud/js/cloud-auth-providers-data.js"),
   read("botui/ui/cloud/js/cloud-auth-providers-render.js")].forEach((source) => {
    const keyPattern = /["'](cloud-auth-providers-[a-z0-9-]+)["']/g;
    let item;
    while ((item = keyPattern.exec(source))) jsKeys.add(item[1]);
  });
  jsKeys.add("cloud-section-admin");
  jsKeys.add("cloud-auth-providers-nav-link");
  assert.ok(htmlKeys.size >= 35, "HTML declares localized keys");
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const allKeys = new Set([...htmlKeys, ...jsKeys]);
  assert.ok(allKeys.size >= 70, "contract covers every provider key");
  locales.forEach((locale) => {
    const catalog = read(`botlib/locales/${locale}/cloud-auth-providers.ftl`);
    const map = {};
    catalog.split(/\r?\n/).forEach((line) => {
      const eq = line.indexOf("=");
      if (eq <= 0 || line.trim().startsWith("#")) return;
      const key = line.slice(0, eq).trim();
      const value = line.slice(eq + 1).trim();
      map[key] = value;
      assert.ok((value.match(/\{/g) || []).length === (value.match(/\}/g) || []).length, `${locale} ${key} has balanced placeholders`);
    });
    allKeys.forEach((key) => {
      assert.ok(typeof map[key] === "string" && map[key].length > 0, `${locale} missing ${key}`);
    });
  });

  // A deferred request must lock editable fields until its response is applied,
  // while restoring fields that were already disabled before the request.
  const fields = [{ disabled: false }, { disabled: true }];
  const attrs = {};
  const fakeForm = {
    querySelectorAll: () => fields,
    setAttribute: (name, value) => { attrs[name] = value; },
    removeAttribute: (name) => { delete attrs[name]; }
  };
  const fakeWindow = { GBAuthProvidersData: { createClient: () => ({}) }, GBAuthProvidersRender: {}, GBAuthProvidersForm: {
    el: (id) => id === "provider-form" ? fakeForm : null,
    clearTestResult: () => {}
  } };
  const controllerForBusy = controller.replace(/\}\)\(\);\s*$/, "window.__setBusy = setBusy;})();");
  vm.runInNewContext(controllerForBusy, {
    window: fakeWindow,
    document: { readyState: "loading", addEventListener: () => {} },
    Array: Array
  });
  let finishPending;
  const pendingSave = new Promise((resolve) => { finishPending = resolve; });
  fakeWindow.__setBusy(true);
  assert.deepStrictEqual(fields.map((field) => field.disabled), [true, true], "editable fields lock while request is pending");
  finishPending();
  return pendingSave.then(() => {
    fakeWindow.__setBusy(false);
    assert.deepStrictEqual(fields.map((field) => field.disabled), [false, true], "field disabled states restore after response");
    assert.ok(!Object.prototype.hasOwnProperty.call(attrs, "aria-busy"), "busy state clears after response");
    console.log("issue 4594 Cloud identity provider admin offline contract: PASS");
  });
}
