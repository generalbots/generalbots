"use strict";
/*
 * #3663 — suite RBAC registry/policy regression.
 *
 * Proves that every static registry id and every capability command has one
 * versioned, reasoned entry in the shared policy, that two synthetic users get
 * different grants, that a catalog rule overrides the local fallback, and that
 * a role change drops only stale windows/pins and announces once.
 *
 * Offline only: shipped modules run in the shared tiny DOM. No server, browser,
 * network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3663_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var SUITE = path.resolve(__dirname, "..");
var REGISTRY_SRC = fs.readFileSync(path.join(SUITE, "js/window-manager/01_registry.js"), "utf8");

function registryIds() {
  var ids = [];
  var re = /\{ id: "([a-z0-9-]+)"/g;
  var match;
  while ((match = re.exec(REGISTRY_SRC)) !== null) ids.push(match[1]);
  return ids;
}

function userSession(role) {
  return { is_authenticated: true, role: role || "user", user_id: "synthetic-user" };
}

function signedOut() {
  return { is_authenticated: false, role: "" };
}

function bootPolicy() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var context = sandbox.context;
  context.fetch = function () {
    var never = { then: function () { return never; }, catch: function () { return never; } };
    return never;
  };
  context.sessionStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
  context.location = { search: "", href: "", pathname: "/" };
  context.URLSearchParams = URLSearchParams;
  context.gbStoreGet = function () { return []; };
  context.productConfig = {};
  context.GBSession = {
    isAuthenticated: function () {
      return !!(context.__GB_SESSION__ && context.__GB_SESSION__.is_authenticated === true);
    },
  };
  context.GBToasts = {
    messages: [],
    show: function (title, message, kind) { this.messages.push({ title: title, message: message, kind: kind }); },
  };
  load("js/app-permissions.js", sandbox);
  load("js/app-permissions-session.js", sandbox);
  load("js/app-capabilities.js", sandbox);
  return { sandbox: sandbox, context: context, policy: context.GBAppPermissions };
}

function bootRegistry(session, pins) {
  var env = bootPolicy();
  var context = env.context;
  context.__GB_SESSION__ = session || null;
  var store = {};
  if (pins) store["gb-pinned-launcher"] = JSON.stringify(pins);
  context.localStorage = {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem: function (key, value) { store[key] = String(value); },
  };
  load("js/window-manager/01_registry.js", env.sandbox);
  var Manager = {
    activeWindowId: null,
    openWindows: [],
    closed: [],
    _closeNow: function (id) {
      this.closed.push(id);
      this.openWindows = this.openWindows.filter(function (record) { return record.id !== id; });
    },
  };
  context.WindowManager = Manager;
  env.manager = Manager;
  env.store = store;
  env.wm = context.__GBWindowManager;
  env.toasts = context.GBToasts.messages;
  return env;
}

test("policy version and registry coverage are explicit", function () {
  var env = bootPolicy();
  var mapping = env.policy.mapping();
  var ids = registryIds();
  assert(ids.length === 71, "static registry has 71 ids, got " + ids.length);
  assert(env.policy.VERSION === 1, "policy mapping is versioned");
  assert(mapping.version === 1, "mapping carries its version");
  assert(Object.keys(mapping.apps).length === ids.length, "one app entry per registry id");
  ids.forEach(function (id) {
    assert(mapping.apps[id], "registry id is mapped: " + id);
  });
  var declared = env.policy.REGISTRY_IDS.slice().sort();
  assert(JSON.stringify(declared) === JSON.stringify(ids.slice().sort()),
    "policy registry list equals the shipped registry");
});

test("every capability verb and api command is mapped with a reason", function () {
  var env = bootPolicy();
  var mapping = env.policy.mapping();
  var capabilities = env.context.APP_CAPABILITIES;
  var known = ["public", "authenticated", "role", "inherited", "inapplicable"];
  assert(mapping.unknown.length === 0, "no unmapped operations: " + mapping.unknown.join(", "));
  Object.keys(capabilities).forEach(function (rawApp) {
    var app = env.policy.ALIASES[rawApp] || rawApp;
    (capabilities[rawApp].ops || []).forEach(function (verb) {
      var entry = mapping.commands[app + "." + verb];
      assert(entry, "capability command is mapped: " + app + "." + verb);
      assert(known.indexOf(entry.disposition) !== -1, "known disposition: " + app + "." + verb);
      assert(entry.reason, "reason present: " + app + "." + verb);
    });
    (capabilities[rawApp].api || []).forEach(function (name) {
      assert(mapping.commands[name], "api command is mapped: " + name);
      assert(mapping.commands[name].reason, "reason present: " + name);
    });
  });
});

test("each app exposes the eight grant operations with a reasoned verdict", function () {
  var env = bootPolicy();
  var mapping = env.policy.mapping();
  Object.keys(mapping.apps).forEach(function (id) {
    var app = mapping.apps[id];
    assert(env.policy.DISPOSITIONS[app.disposition], "known app disposition: " + id);
    assert(app.reason, "app reason present: " + id);
    assert(Object.keys(app.operations).length === 8, "eight operations: " + id);
    env.policy.OPERATIONS.forEach(function (operation) {
      var rule = app.operations[operation];
      assert(rule && rule.reason, "operation reason: " + id + "." + operation);
      assert(env.policy.DISPOSITIONS[rule.disposition], "known operation disposition: " + id + "." + operation);
    });
  });
});

test("admin-only apps and signed-out gate differentiate the two synthetic users", function () {
  var env = bootPolicy();
  var policy = env.policy;
  assert(policy.reason("events", { session: userSession("admin") }) === "", "admin launches the console");
  assert(policy.reason("events", { session: userSession("user") }) === "admin", "member is role-gated");
  assert(policy.reason("plugins", { session: userSession("user") }) === "admin", "plugins are admin-only");
  assert(policy.reason("monitoring", { session: userSession("user") }) === "admin", "monitoring is admin-only");
  assert(policy.reason("about", { session: signedOut() }) === "", "about needs no identity");
  assert(policy.reason("drive", { session: signedOut() }) === "login", "drive needs a sign-in");
  assert(policy.reason("drive", { session: userSession("user") }) === "", "member reaches drive");
  assert(policy.reason("store", { session: userSession("user") }) === "", "store surface stays authenticated");
  assert(policy.reason("clock-widget", { session: userSession("user") }) === "", "alias resolves");
  assert(policy.reason("admin", { session: userSession("user") }) === "", "admin alias resolves to settings");
});

test("host-only surfaces inherit their parent instead of owning a grant", function () {
  var env = bootPolicy();
  var policy = env.policy;
  var mapping = policy.mapping();
  assert(mapping.apps.minutes.parent === "meet", "minutes belongs to Meet");
  assert(mapping.apps.minutes.disposition === "inherited", "minutes is inherited");
  assert(policy.reason("minutes", { session: userSession("user") }) ===
    policy.reason("meet", { session: userSession("user") }), "minutes follows Meet");
  assert(mapping.apps.preview.parent === "caller", "preview follows the caller window");
  assert(policy.reason("preview", { session: signedOut(), callerId: "terminal" }) === "login",
    "preview inherits a denied caller");
  assert(policy.reason("preview", { session: userSession("user"), callerId: "terminal" }) === "",
    "preview inherits an allowed caller");
  var inherited = policy.commandGrant("minutes.read", { session: userSession("user") });
  assert(inherited.inheritedFrom === "meet" && inherited.allowed,
    "Minutes opens through Meet, not its own route");
});

test("server catalog rules win over the local fallback", function () {
  var env = bootPolicy();
  var policy = env.policy;
  function catalogWith(rule, extra) {
    var command = Object.assign({
      name: "docs.export",
      access_policy: { binding: "rest", default_route_rule: rule },
    }, extra || {});
    return [{ id: "docs", commands: [command] }];
  }
  var roleRule = { pattern: "/api/docs/export/**", permission: "", roles: ["Admin"], public: false };
  var denied = policy.commandGrant("docs.export", {
    session: userSession("user"), catalog: catalogWith(roleRule),
  });
  assert(!denied.allowed && denied.disposition === "role", "server role rule denies a member");
  assert(denied.source === "server_catalog", "decision cites the server catalog");
  var allowed = policy.commandGrant("docs.export", {
    session: userSession("admin"), catalog: catalogWith(roleRule),
  });
  assert(allowed.allowed, "server role rule allows an admin");
  var publicRule = { pattern: "/api/docs/export/**", permission: "", roles: [], public: true };
  assert(policy.commandGrant("docs.export", { session: signedOut(), catalog: catalogWith(publicRule) }).allowed,
    "server public rule needs no session");
  var contextRule = policy.commandGrant("docs.export", {
    session: userSession("user"), catalog: catalogWith(null, {
      access_policy: { binding: "no_static_rest_binding" },
    }),
  });
  assert(contextRule.disposition === "context_required" && !contextRule.applicable && !contextRule.allowed,
    "no static binding is context-required, never a grant");
  var adminOnly = policy.commandGrant("docs.export", {
    session: userSession("user"), catalog: catalogWith(roleRule, { admin_only: true }),
  });
  assert(!adminOnly.allowed && adminOnly.reason === "catalog-admin-only-command", "admin_only denies a member");
  var superRule = { pattern: "/api/docs/export/**", permission: "", roles: ["SuperAdmin"], public: false };
  assert(policy.commandGrant("docs.export", { session: userSession("user"), catalog: catalogWith(superRule) }).disposition === "role",
    "super-admin route is still role-gated for a member");
});

test("read and write grants follow the server route roles", function () {
  var env = bootPolicy();
  var policy = env.policy;
  var member = { session: userSession("user") };
  var admin = { session: userSession("admin") };
  assert(policy.operationGrant("billing", "read", member).allowed, "member reads billing");
  var edit = policy.operationGrant("billing", "edit", member);
  assert(!edit.allowed && edit.disposition === "role", "member cannot edit billing");
  assert(policy.operationGrant("billing", "edit", admin).allowed, "admin edits billing");
  assert(policy.operationGrant("products", "delete", member).disposition === "role", "delete is admin");
  assert(policy.operationGrant("people", "add", member).disposition === "role", "add is admin");
  assert(policy.operationGrant("kyc", "edit", member).disposition === "role", "kyc edit is admin");
  assert(policy.operationGrant("analytics", "read", member).disposition === "role", "analytics read is role-gated");
  assert(policy.operationGrant("analytics", "read", admin).allowed, "admin reads analytics");
  assert(policy.operationGrant("monitoring", "read", member).disposition === "role", "monitoring read is admin");
  assert(policy.operationGrant("docs", "read", member).allowed, "docs read is authenticated");
});

test("share, bulk, export and ai are supported or explicitly inapplicable", function () {
  var env = bootPolicy();
  var policy = env.policy;
  var member = { session: userSession("user") };
  assert(policy.operationGrant("docs", "share", member).allowed, "docs share is available");
  assert(policy.operationGrant("xrm", "bulk", member).allowed, "xrm has bulk selection");
  var bulk = policy.operationGrant("billing", "bulk", member);
  assert(!bulk.applicable && bulk.reason === "app-declares-no-bulk-action", "billing declares no bulk");
  assert(policy.operationGrant("docs", "export", member).allowed, "docs export is available");
  assert(policy.operationGrant("video", "ai", member).allowed, "video ai is available");
  assert(policy.operationGrant("docs", "ai", member).allowed, "docs ai drafting is available");
  var noAi = policy.operationGrant("billing", "ai", member);
  assert(!noAi.applicable && noAi.reason === "app-declares-no-ai-action", "billing declares no ai");
});

test("unknown commands fail closed and are reported, never granted", function () {
  var env = bootPolicy();
  var grant = env.policy.commandGrant("mystery.newop", { session: userSession("admin") });
  assert(!grant.allowed && !grant.applicable, "unknown is never a grant");
  assert(grant.reason === "unmapped-command" && grant.source === "unmapped", "unknown is reported");
  var mapping = env.policy.mapping();
  Object.keys(mapping.commands).forEach(function (name) {
    assert(mapping.commands[name].reason, "mapped command has a reason: " + name);
  });
});

test("a demotion closes only stale windows, prunes their pins, announces once", function () {
  var pins = [{ kind: "app", appId: "events" }, { kind: "app", appId: "docs" }];
  var env = bootRegistry(userSession("admin"), pins);
  env.manager.openWindows = [{ id: "events", appId: "events" }, { id: "docs", appId: "docs" }];
  env.wm.revalidateAppAccess();
  assert(env.manager.closed.length === 0, "admin keeps both windows");

  env.context.__GB_SESSION__ = userSession("user");
  env.wm.revalidateAppAccess();
  assert(JSON.stringify(env.manager.closed) === JSON.stringify(["events"]),
    "only the revoked console closes: " + JSON.stringify(env.manager.closed));
  assert(env.manager.openWindows.length === 1 && env.manager.openWindows[0].id === "docs",
    "the permitted window is retained");
  var kept = JSON.parse(env.store["gb-pinned-launcher"]).map(function (item) { return item.appId; });
  assert(JSON.stringify(kept) === JSON.stringify(["docs"]), "revoked pin is dropped: " + kept);
  assert(env.toasts.length === 1, "one explanation is shown");
  assert(/Administrator only/.test(env.toasts[0].title), "localized admin title is used");
  assert(/administrator accounts only/.test(env.toasts[0].message), "localized admin body is used");
  assert(env.toasts[0].kind === "info", "role change announces politely");

  env.wm.revalidateAppAccess();
  assert(env.toasts.length === 1, "the same demotion does not announce twice");
});

test("fresh sign-in releases the signed-out gate without closing live windows", function () {
  var env = bootRegistry(null, []);
  env.manager.openWindows = [{ id: "drive", appId: "drive" }, { id: "docs", appId: "docs" }];
  env.wm.revalidateAppAccess();
  assert(JSON.stringify(env.manager.closed) === JSON.stringify(["drive"]),
    "signed out closes drive only: " + JSON.stringify(env.manager.closed));
  assert(env.toasts.length === 1 && env.toasts[0].kind === "error", "auth loss explains itself");
  assert(env.wm.appAccessReason("drive") === "login", "drive still requires sign-in");

  env.context.__GB_SESSION__ = userSession("user");
  env.wm.revalidateAppAccess();
  assert(env.wm.appAccessReason("drive") === "", "fresh sign-in releases drive");
  env.manager.openWindows.push({ id: "drive", appId: "drive" });
  env.wm.revalidateAppAccess();
  assert(env.manager.closed.length === 1, "a restored drive window is not re-closed");
});

h.finish();
