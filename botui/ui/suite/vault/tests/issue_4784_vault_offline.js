#!/usr/bin/env node
"use strict";

/* #4784 — Vault MVP offline contract tests.
 * Covers audit endpoints, share revoke, step-up classification/retry, native
 * step-up dialog flow, honest error mapping, fixture idempotency path and
 * locale parity. Run: node botui/ui/suite/vault/tests/issue_4784_vault_offline.js */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../../..");
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function exists(rel) { return fs.existsSync(path.join(ROOT, rel)); }

// Backend route and handler contracts.
var routes = read("botserver/src/vault/routes.rs");
for (var route of [
  '"/api/vault/items/:id/events"',
  '"/api/vault/events"',
  '"/api/vault/items/:id/shares"',
  '"/api/vault/items/:id/share/:user_id"',
  '"/api/vault/fixture"'
]) {
  assert.ok(routes.indexOf(route) !== -1, "vault route registered: " + route);
}
assert.ok(routes.indexOf("delete(revoke_share)") !== -1, "share revoke uses DELETE");
var audit = read("botserver/src/vault/handlers_audit.rs");
assert.ok(audit.indexOf("access.can_view") !== -1, "item audit requires visibility");
assert.ok(audit.indexOf("org_wide") !== -1, "org feed reports admin scope");
assert.ok(audit.indexOf("ip") === -1 || audit.indexOf("e.ip") === -1, "audit response omits IP");
var shares = read("botserver/src/vault/handlers_shares.rs");
assert.ok(shares.indexOf("DELETE FROM vault_item_shares") !== -1, "revoke deletes share row");
assert.ok(shares.indexOf('"revoke_share"') !== -1, "revoke writes audit event");
assert.ok(shares.indexOf("user_not_found") !== -1, "share validates active target user");
var stepup = read("botserver/src/vault/stepup.rs");
assert.ok(stepup.indexOf("classify_password_hash") !== -1, "step-up classifies stored hash");
assert.ok(stepup.indexOf("OAUTH_USER_NO_PASSWORD") !== -1, "directory sentinel handled");
var fixture = read("botserver/src/vault/fixture.rs");
assert.ok(fixture.indexOf("ON CONFLICT DO NOTHING") !== -1, "fixture inserts are idempotent");
assert.ok(fixture.indexOf("seed_sample_tenant") !== -1, "fixture exposes sample tenant seed");
assert.ok(fixture.indexOf('"password".to_string()') !== -1, "fixture synthetic secret only in Vault path");
assert.ok(fixture.indexOf("WHERE item_id = $1 AND org_id = $2") !== -1,
  "fixture audit idempotency remains item-scoped");
var startup = read("botserver/src/main_module/init/sample_boot.rs");
var sampleGuard = startup.indexOf('botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA")');
var vaultSeed = startup.indexOf("crate::vault::fixture::seed_sample_tenant");
assert.ok(sampleGuard !== -1 && vaultSeed > sampleGuard,
  "sample startup invokes the Vault fixture inside the sample-data guard");
var book = read("botbook/src/07-user-interface/apps/vault.md");
assert.ok(book.indexOf("sample tenant") !== -1 && book.indexOf("Vault KV") !== -1,
  "Vault BotBook documents the sample data scope");
var importSrc = read("botserver/src/vault/handlers_import.rs");
assert.ok(importSrc.indexOf(".bind::<SqlUuid, _>(id)\n    .bind::<SqlUuid, _>(org)") !== -1,
  "import update binds id and org once each");

// UI source contracts and module load order.
var html = read("botui/ui/suite/vault/vault.html");
["08_dialogs.js", "09_activity_revoke.js", "10_fixture.js"].forEach(function (name) {
  assert.ok(html.indexOf("/suite/vault/modules/" + name) !== -1, "vault.html loads " + name);
});
assert.ok(html.indexOf('id="vault-events-open"') !== -1, "header exposes audit log button");
var render = read("botui/ui/suite/vault/modules/02_render.js");
assert.ok(render.indexOf('data-vault-action="audit"') !== -1, "drawer exposes audit trail action");
assert.ok(render.indexOf('"stepup_password"') !== -1, "rotate form includes step-up password");
assert.ok(render.indexOf('data-vault-shares') !== -1, "share form lists current shares");
assert.ok(render.indexOf("loadError") !== -1, "empty state hides on load errors");
var dialogs = read("botui/ui/suite/vault/modules/08_dialogs.js");
assert.ok(dialogs.indexOf("submitStepUpDialog") !== -1, "step-up dialog submit handled natively");
assert.ok(dialogs.indexOf("Vault.errorMessage(error") !== -1, "dialog errors use honest mapping");
var activity = read("botui/ui/suite/vault/modules/09_activity_revoke.js");
assert.ok(activity.indexOf("confirmRevokeShare") !== -1, "share revoke control exists");
assert.ok(activity.indexOf("loadItemEvents") !== -1 && activity.indexOf("loadEvents") !== -1,
  "audit dialogs call both event endpoints");
assert.ok(activity.indexOf("data-vault-revoke-share") !== -1, "share list renders revoke buttons");
assert.ok(read("botui/ui/suite/vault/modules/03_events.js").indexOf("Vault.bindActivity") !== -1,
  "activity bindings are attached by the app bind");
assert.ok(read("botui/ui/suite/vault/modules/99_init.js").indexOf("Vault.runFixture") !== -1,
  "fixture path runs on app mount");

// Locale parity: every locale has every English key, no duplicates, non-blank.
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
function parseFtl(rel) {
  var map = Object.create(null);
  var order = [];
  read(rel).split(/\r?\n/).forEach(function (line, index) {
    if (!line || line.charAt(0) === "#") return;
    var match = /^([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
    if (!match) return;
    assert.ok(!map[match[1]], rel + " duplicate key " + match[1] + " at line " + (index + 1));
    assert.ok(String(match[2]).trim().length > 0, rel + " blank value for " + match[1]);
    map[match[1]] = match[2];
    order.push(match[1]);
  });
  return { map: map, order: order };
}
var en = parseFtl("botlib/locales/en/vault.ftl");
for (var locale of locales) {
  var parsed = parseFtl("botlib/locales/" + locale + "/vault.ftl");
  assert.deepStrictEqual(parsed.order.slice().sort(), en.order.slice().sort(),
    "locale key set matches English: " + locale);
}
[
  "vault-audit", "vault-events", "vault-event-title", "vault-shares-title",
  "vault-share-revoke", "vault-stepup-confirm", "vault-error-stepup-failed",
  "vault-error-stepup-unavailable", "vault-error-forbidden", "vault-error-not-found",
  "vault-error-secret-missing", "vault-fixture-seeded"
].forEach(function (key) {
  assert.ok(en.map[key], "English catalog includes " + key);
});

// Load Vault modules into a small VM.
function makeContext(options) {
  options = options || {};
  var listeners = {};
  var document = {
    hidden: false,
    cookie: "csrf_token=csrf-test",
    readyState: "complete",
    querySelector: options.querySelector || function () { return null; },
    querySelectorAll: function () { return []; },
    getElementById: options.getElementById || function () { return null; },
    addEventListener: function (type, handler) {
      listeners[type] = listeners[type] || [];
      listeners[type].push(handler);
    },
    removeEventListener: function () {}
  };
  var window = {
    location: { origin: "https://suite.test", search: options.search || "" },
    __GB_SESSION__: { is_authenticated: true, user_id: "u-1", role: options.role || "admin" },
    addEventListener: function () {},
    removeEventListener: function () {},
    setTimeout: setTimeout,
    clearTimeout: clearTimeout
  };
  var context = vm.createContext({
    window: window,
    document: document,
    console: console,
    URL: URL,
    AbortController: AbortController,
    DOMException: typeof DOMException === "function" ? DOMException : Error,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    Intl: Intl,
    Promise: Promise
  });
  context.globalThis = context;
  return context;
}
function runScript(context, rel) {
  vm.runInContext(read(rel), context, { filename: rel });
}
function loadCore(options) {
  var context = makeContext(options);
  runScript(context, "botui/ui/suite/vault/modules/01_state.js");
  runScript(context, "botui/ui/suite/vault/modules/02_render.js");
  runScript(context, "botui/ui/suite/vault/modules/03_events.js");
  runScript(context, "botui/ui/suite/vault/modules/04_secret_access.js");
  runScript(context, "botui/ui/suite/vault/modules/08_dialogs.js");
  runScript(context, "botui/ui/suite/vault/modules/09_activity_revoke.js");
  runScript(context, "botui/ui/suite/vault/modules/10_fixture.js");
  return context;
}

async function run() {
  // API request prefixes/methods and honest error mapping.
  var context = loadCore();
  var calls = [];
  context.window.fetch = function (url, init) {
    calls.push({ url: String(url), init: init });
    return Promise.resolve({
      ok: true,
      status: 200,
      json: function () { return Promise.resolve({ items: [], events: [], shares: [] }); }
    });
  };
  var V = context.window.Vault;
  await V.stepUp("pw");
  await V.reveal("item-1", "tok-1");
  await V.loadItemEvents("item-1");
  await V.loadEvents();
  await V.loadShares("item-1");
  await V.revokeShare("item-1", "user-2");
  await V.seedFixture();
  assert.strictEqual(calls[0].url, "https://suite.test/api/vault/step-up");
  assert.strictEqual(calls[0].init.method, "POST");
  assert.strictEqual(JSON.parse(calls[0].init.body).password, "pw");
  assert.strictEqual(calls[1].url, "https://suite.test/api/vault/items/item-1/reveal");
  assert.strictEqual(calls[1].init.headers["X-Vault-Step-Up"], "tok-1");
  assert.strictEqual(calls[2].url, "https://suite.test/api/vault/items/item-1/events");
  assert.strictEqual(calls[3].url, "https://suite.test/api/vault/events");
  assert.strictEqual(calls[4].url, "https://suite.test/api/vault/items/item-1/shares");
  assert.strictEqual(calls[5].url, "https://suite.test/api/vault/items/item-1/share/user-2");
  assert.strictEqual(calls[5].init.method, "DELETE");
  assert.strictEqual(calls[6].url, "https://suite.test/api/vault/fixture");
  assert.strictEqual(calls[6].init.method, "POST");
  for (var call of calls) {
    if (["POST", "PUT", "DELETE", "PATCH"].indexOf(call.init.method) !== -1) {
      assert.strictEqual(call.init.headers["X-CSRF-Token"], "csrf-test");
    }
  }
  assert.strictEqual(V.errorMessage({ code: "step_up_failed" }, "x", "fallback"),
    "The password is not correct. Try again.");
  assert.strictEqual(V.errorMessage({ code: "step_up_unavailable" }, "x", "fallback"),
    "Step-up confirmation is unavailable for this account. Use an account with a local password or ask an administrator.");
  assert.strictEqual(V.errorMessage({ code: "forbidden" }, "x", "fallback"),
    "Your role does not allow this action.");
  assert.strictEqual(V.errorMessage({ status: 500, code: "" }, "vault-error-load", "Could not load Vault items."),
    "Could not load Vault items.");

  // Form contracts: rotate inline step-up field, share list container, audit controls.
  assert.ok(V.buildRotateForm({ id: "i", name: "N", credential_version: 1 })
    .indexOf('name="stepup_password"') !== -1);
  assert.ok(V.buildShareForm({ id: "i", name: "N" }).indexOf("data-vault-shares") !== -1);
  assert.ok(V.buildStepUpForm(null).indexOf('name="stepup_password"') !== -1);
  assert.ok(V.buildStepUpForm({ code: "step_up_failed" })
    .indexOf("The password is not correct. Try again.") !== -1);

  // Reveal step-up retry: wrong password re-prompts with an error, then succeeds.
  var flow = makeContext();
  runScript(flow, "botui/ui/suite/vault/modules/01_state.js");
  runScript(flow, "botui/ui/suite/vault/modules/03_events.js");
  runScript(flow, "botui/ui/suite/vault/modules/04_secret_access.js");
  var F = flow.window.Vault;
  F.renderDrawer = F.renderHealth = F.renderList = F.notify = function () {};
  F.focusSelection = function () {};
  F.filterValues = function () { return {}; };
  F.loadHealth = async function () { return {}; };
  F.loadItems = async function () { return { items: [] }; };
  var prompts = [];
  var tries = 0;
  F.promptStepUp = async function (previousError) {
    prompts.push(previousError ? previousError.code : "");
    return "pw-" + prompts.length;
  };
  F.stepUp = async function (password) {
    tries += 1;
    if (tries === 1) {
      var wrong = new Error("HTTP 401");
      wrong.status = 401;
      wrong.code = "step_up_failed";
      throw wrong;
    }
    assert.strictEqual(password, "pw-2");
    return { token: "token-ok", expires_at: new Date(Date.now() + 60000).toISOString() };
  };
  var revealed = null;
  F.reveal = async function (id, token) {
    assert.strictEqual(token, "token-ok");
    return { fields: { username: "sample-user" }, version: 3 };
  };
  F.state.items = [{ id: "item-1", can_reveal: true, secret_present: true, credential_version: 2 }];
  F.state.selectedId = "item-1";
  await F.revealItem(F.state.items[0]);
  assert.deepStrictEqual(prompts, ["", "step_up_failed"]);
  revealed = F.state.revealed;
  assert.ok(revealed && revealed.itemId === "item-1" && revealed.version === 3,
    "reveal succeeds after step-up retry");
  assert.ok(F.state.stepUp && F.state.stepUp.token === "token-ok", "valid grant is cached");

  // A repeated Share refresh must keep the newest response. An older request
  // may finish later on a slow connection and must not resurrect stale access.
  var shareNode = { innerHTML: "" };
  var shareContext = makeContext({
    querySelector: function (selector) {
      return selector === "#vault-dialog-form [data-vault-shares]" ? shareNode : null;
    }
  });
  runScript(shareContext, "botui/ui/suite/vault/modules/01_state.js");
  runScript(shareContext, "botui/ui/suite/vault/modules/09_activity_revoke.js");
  var S = shareContext.window.Vault;
  var shareItem = { id: "share-item" };
  S.dialog = { type: "share", item: shareItem };
  var shareWaiters = [];
  S.loadShares = function () {
    return new Promise(function (resolve) { shareWaiters.push(resolve); });
  };
  var firstShareLoad = S.refreshShares(shareItem);
  var secondShareLoad = S.refreshShares(shareItem);
  shareWaiters[1]({ shares: [{ user_id: "new-user", username: "new-user", role: "viewer" }] });
  await secondShareLoad;
  assert.ok(shareNode.innerHTML.indexOf("new-user") !== -1, "newest share response renders");
  shareWaiters[0]({ shares: [{ user_id: "old-user", username: "old-user", role: "viewer" }] });
  await firstShareLoad;
  assert.ok(shareNode.innerHTML.indexOf("new-user") !== -1 && shareNode.innerHTML.indexOf("old-user") === -1,
    "stale share response cannot overwrite newest listing");

  // Cancelled confirmation sends no reveal request.
  var cancel = makeContext();
  runScript(cancel, "botui/ui/suite/vault/modules/01_state.js");
  runScript(cancel, "botui/ui/suite/vault/modules/03_events.js");
  runScript(cancel, "botui/ui/suite/vault/modules/04_secret_access.js");
  var C = cancel.window.Vault;
  C.renderDrawer = C.renderHealth = C.renderList = C.notify = function () {};
  C.focusSelection = function () {};
  C.filterValues = function () { return {}; };
  C.loadHealth = async function () { return {}; };
  C.loadItems = async function () { return { items: [] }; };
  C.promptStepUp = async function () { throw Object.assign(new Error("cancelled"), { code: "step_up_cancelled" }); };
  var revealCalls = 0;
  C.reveal = async function () { revealCalls += 1; return { fields: {} }; };
  C.state.items = [{ id: "item-1", can_reveal: true, secret_present: true }];
  C.state.selectedId = "item-1";
  await C.revealItem(C.state.items[0]);
  assert.strictEqual(revealCalls, 0, "cancelled step-up never calls reveal");

  // Fixture path honors ?fixture=1 and admin-only seed.
  var fixtureCtx = loadCore({ search: "?fixture=1" });
  var FX = fixtureCtx.window.Vault;
  var seeded = 0;
  FX.notify = function () {};
  FX.refresh = async function () { return true; };
  FX.seedFixture = async function () { seeded += 1; return { items_inserted: 5 }; };
  await FX.runFixture();
  assert.strictEqual(seeded, 1, "admin fixture path calls seed endpoint");
  var nonAdmin = loadCore({ search: "?fixture=1", role: "user" });
  var NX = nonAdmin.window.Vault;
  var denied = [];
  NX.notify = function (message) { denied.push(message); };
  NX.seedFixture = async function () { throw new Error("must not call"); };
  await NX.runFixture();
  assert.ok(denied.length === 1 && denied[0].indexOf("role") !== -1, "non-admin fixture path is denied honestly");
  assert.strictEqual(loadCore({ search: "" }).window.Vault.wantsFixture(), false, "fixture is opt-in");

  // Files stay under the 450-line limit.
  [
    "botserver/src/vault/fixture.rs", "botserver/src/vault/handlers_audit.rs",
    "botserver/src/vault/handlers_shares.rs", "botserver/src/vault/stepup.rs",
    "botserver/src/vault/tests.rs",
    "botui/ui/suite/vault/modules/01_state.js", "botui/ui/suite/vault/modules/02_render.js",
    "botui/ui/suite/vault/modules/03_events.js", "botui/ui/suite/vault/modules/04_secret_access.js",
    "botui/ui/suite/vault/modules/08_dialogs.js", "botui/ui/suite/vault/modules/09_activity_revoke.js",
    "botui/ui/suite/vault/modules/10_fixture.js", "botui/ui/suite/vault/vault.css"
  ].forEach(function (rel) {
    var lines = read(rel).split(/\r?\n/).length;
    assert.ok(lines < 450, rel + " has " + lines + " lines (limit 450)");
  });
  assert.ok(!exists("botserver/src/vault/.secret"), "no stray secret file");

  console.log("issue_4784_vault_offline: PASS");
  process.exit(0);
}

run().catch(function (error) {
  console.error("issue_4784_vault_offline: FAIL", error && error.stack ? error.stack : error);
  process.exit(1);
});
