"use strict";
// #3572 — local-state isolation when identity or workspace changes.
// Run: node botui/tests/session_isolation.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.join(
  __dirname,
  "..",
  "ui",
  "suite",
  "js",
  "session-isolation.js",
);

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label);
  }
}

class MemoryStorage {
  constructor(initial) {
    this.data = Object.assign({}, initial || {});
  }
  get length() {
    return Object.keys(this.data).length;
  }
  key(index) {
    return Object.keys(this.data)[index] || null;
  }
  getItem(key) {
    return Object.prototype.hasOwnProperty.call(this.data, key)
      ? this.data[key]
      : null;
  }
  setItem(key, value) {
    this.data[key] = String(value);
  }
  removeItem(key) {
    delete this.data[key];
  }
}

function loadIsolation(local, session) {
  const sandbox = {
    console: console,
    localStorage: local,
    sessionStorage: session,
  };
  sandbox.window = sandbox;
  vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), sandbox, {
    filename: MODULE,
  });
  check(!!sandbox.GBSessionIsolation, "module exports GBSessionIsolation");
  return sandbox.GBSessionIsolation;
}

function seeded() {
  return new MemoryStorage({
    "gb-theme": "dark",
    "gb-locale": "pt-BR",
    "gb-chat_old": "secret chat",
    "gb-docs-draft": "private draft",
    "gb-access-token": "stale-token",
    "gb-user-data": '{"id":"old"}',
  });
}

// First identity: no previous scope, so nothing is cleared.
{
  const local = seeded();
  const session = new MemoryStorage({ "gb-chat_live": "live chat" });
  const iso = loadIsolation(local, session);
  const result = iso.applyIdentity({ id: "u1", org_id: "o1" });
  check(result.changed === false, "first identity does not clear state");
  check(local.getItem("gb-chat_old") === "secret chat", "first identity keeps caches");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|u1", "identity marker stored");
}

// A different user clears identity-scoped state but keeps device preferences.
{
  const local = seeded();
  local.setItem("gb-chat_old", "secret chat");
  const session = new MemoryStorage({ "gb-chat_live": "live chat" });
  const iso = loadIsolation(local, session);
  iso.applyIdentity({ id: "u1", org_id: "o1" });
  local.setItem("gb-chat_old", "secret chat");
  local.setItem("gb-docs-draft", "private draft");
  local.setItem("gb-access-token", "stale-token");
  session.setItem("gb-chat_live", "live chat");

  const result = iso.applyIdentity({ id: "u2", org_id: "o1" });
  check(result.changed === true, "user change is detected");
  check(result.previous === "o1|u1", "previous identity is reported");
  check(local.getItem("gb-chat_old") === null, "chat cache cleared on user change");
  check(local.getItem("gb-docs-draft") === null, "draft cleared on user change");
  check(local.getItem("gb-access-token") === null, "token cleared on user change");
  check(session.getItem("gb-chat_live") === null, "session cache cleared on user change");
  check(local.getItem("gb-theme") === "dark", "theme preference survives");
  check(local.getItem("gb-locale") === "pt-BR", "locale preference survives");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|u2", "marker follows the new identity");
}

// A workspace switch for the same user is also an isolation boundary.
{
  const local = seeded();
  const session = new MemoryStorage({});
  const iso = loadIsolation(local, session);
  iso.applyIdentity({ id: "u1", org_id: "o1" });
  local.setItem("gb_chat_old", "secret chat");
  const result = iso.applyIdentity({ user_id: "u1", organization_id: "o2" });
  check(result.changed === true, "workspace change is detected");
  check(local.getItem("gb_chat_old") === null, "workspace change clears caches");
  check(local.getItem(iso.IDENTITY_KEY) === "o2|u1", "marker includes the workspace");
}

// Re-applying the same identity is a no-op for caches.
{
  const local = seeded();
  const session = new MemoryStorage({});
  const iso = loadIsolation(local, session);
  iso.applyIdentity({ id: "u1", org_id: "o1" });
  local.setItem("gb-chat_old", "still valid");
  const result = iso.applyIdentity({ id: "u1", org_id: "o1" });
  check(result.changed === false, "same identity is stable");
  check(local.getItem("gb-chat_old") === "still valid", "same identity keeps caches");
}

// Logout/clearAll removes auth and identity-scoped state from both stores.
{
  const local = seeded();
  const session = new MemoryStorage({
    "gb-access-token": "session-token",
    "gb-chat_live": "live chat",
    "gb-theme": "light",
  });
  const iso = loadIsolation(local, session);
  iso.applyIdentity({ id: "u1", org_id: "o1" });
  const cleared = iso.clearAll();
  check(cleared.length >= 3, "clearAll reports what it removed");
  check(local.getItem("gb-access-token") === null, "local auth token removed");
  check(session.getItem("gb-access-token") === null, "session auth token removed");
  check(local.getItem("gb-chat_old") === null, "local cache removed");
  check(session.getItem("gb-chat_live") === null, "session cache removed");
  check(local.getItem(iso.IDENTITY_KEY) === null, "identity marker removed");
  check(local.getItem("gb-theme") === "dark", "theme preference survives logout");
}

// An empty identity never claims a scope.
{
  const local = new MemoryStorage({});
  const iso = loadIsolation(local, new MemoryStorage({}));
  check(iso.identityOf(null) === "", "null user has no identity");
  check(iso.identityOf({}) === "", "identity requires an id");
  check(iso.identityOf({ id: "u1", org_id: "o1" }) === "o1|u1", "identity includes scope");
}

// The auth service honors the persistence choice and clears both stores.
{
  const auth = fs.readFileSync(
    path.join(__dirname, "..", "ui", "suite", "js", "auth-service", "02_users.js"),
    "utf8",
  );
  check(
    auth.indexOf("const storage = remember ? localStorage : sessionStorage;") !== -1,
    "storeTokens keeps the persistence choice",
  );
  check(
    /storage\.setItem\(\s*AUTH_STORAGE_KEYS\.ACCESS_TOKEN/.test(auth),
    "access token goes to the chosen store",
  );
  check(
    /localStorage\.setItem\(\s*AUTH_STORAGE_KEYS\.ACCESS_TOKEN/.test(auth) === false,
    "access token is never forced into localStorage",
  );
  check(
    auth.indexOf("GBSessionIsolation.clearAll") !== -1,
    "logout clears identity-scoped local state",
  );
  check(
    auth.indexOf("GBSessionIsolation.applyIdentity") !== -1,
    "identity refresh applies isolation",
  );
}

console.log(
  "session_isolation: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
