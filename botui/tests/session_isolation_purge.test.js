"use strict";
// #3572 — workspace/identity-scoped purge of botui browser state.
// Run: node botui/tests/session_isolation_purge.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const JS_DIR = path.join(__dirname, "..", "ui", "suite", "js");
const ISOLATION = path.join(JS_DIR, "session-isolation.js");
const DRAFT = path.join(JS_DIR, "offline-draft.js");
const NOTIFICATIONS = path.join(JS_DIR, "gb-notifications-sync.js");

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

function keysOf(storage) {
  return Object.keys(storage.data);
}

function draftKeys(storage) {
  return keysOf(storage).filter((key) => key.indexOf("gb-offline-draft:") === 0);
}

/**
 * One browser tab: local storage is shared by every tab in the profile,
 * session storage is not. Each tab gets its own VM context and modules.
 */
function loadTab(local, session, opts) {
  const o = opts || {};
  const sandbox = {
    console: console,
    localStorage: local,
    sessionStorage: session,
    navigator: { onLine: true },
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    fetch: o.fetch || null,
    document: {
      readyState: "loading",
      hidden: false,
      addEventListener: function () {},
      removeEventListener: function () {},
      createElement: function () {
        return { style: {}, setAttribute: function () {}, appendChild: function () {} };
      },
      body: { appendChild: function () {} },
    },
  };
  if (o.toasts) sandbox.GBToasts = o.toasts;
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(ISOLATION, "utf8"), sandbox, {
    filename: ISOLATION,
  });
  vm.runInContext(fs.readFileSync(DRAFT, "utf8"), sandbox, {
    filename: DRAFT,
  });
  if (o.notifications) {
    vm.runInContext(fs.readFileSync(NOTIFICATIONS, "utf8"), sandbox, {
      filename: NOTIFICATIONS,
    });
  }
  return sandbox;
}

const A = { id: "u1", org_id: "o1" };
const B = { id: "u2", org_id: "o1" };
const A_OTHER_WORKSPACE = { id: "u1", org_id: "o2" };

function seedSessionState(local, session) {
  local.setItem("gb_token", "legacy-local-token");
  local.setItem("gb_access_token", "legacy-local-access");
  local.setItem("token", "legacy-local-bare");
  local.setItem("id_token", "legacy-local-id");
  local.setItem("gb-access-token", "current-local-token");
  local.setItem("gb-notifications-delivered", '{"row-1":1}');
  local.setItem("gb-offline-draft:doc-1", '{"c":"A secret draft","s":"o1|u1"}');
  local.setItem("gb-workspace-tabs", '{"tabs":[]}');
  local.setItem("gb-workspace-layout", "two-columns");
  local.setItem("drive-bucket", "a.gborg");
  local.setItem("drive-scope", "private");
  local.setItem("gb_selected_bot", "bot-a");
  local.setItem("currentOrganizationId", "o1");
  local.setItem("gb_chat_default", "chat for A");
  local.setItem("gb.vibe.closed", "panel");
  local.setItem("slides_insert_recent", "deck-a");
  local.setItem("gb-media-permission-mic", "granted");
  session.setItem("gb_token", "legacy-session-token");
  session.setItem("gb-access-token", "current-session-token");
  session.setItem("gb-notifications-delivered", '{"row-2":1}');
  session.setItem("gb-offline-draft:doc-2", '{"c":"A session draft","s":"o1|u1"}');
  session.setItem("gb-chat_live", "live chat for A");
  session.setItem("gb-workspace-tabs", '{"tabs":[]}');
}

function assertSessionStateGone(local, session, where) {
  [
    "gb_token",
    "gb_access_token",
    "token",
    "id_token",
    "gb-access-token",
    "gb-notifications-delivered",
    "gb-workspace-tabs",
    "gb-workspace-layout",
    "drive-bucket",
    "drive-scope",
    "gb_selected_bot",
    "currentOrganizationId",
    "gb_chat_default",
    "gb.vibe.closed",
    "slides_insert_recent",
    "gb-media-permission-mic",
  ].forEach(function (key) {
    check(local.getItem(key) === null, where + ": local " + key + " removed");
  });
  ["gb_token", "gb-access-token", "gb-notifications-delivered", "gb-chat_live", "gb-workspace-tabs"].forEach(function (key) {
    check(session.getItem(key) === null, where + ": session " + key + " removed");
  });
  check(draftKeys(local).length === 0, where + ": no local draft survives");
  check(draftKeys(session).length === 0, where + ": no session draft survives");
}

// 1. User switch: every leftover token, draft, notification and workspace
// cache is gone; device preferences and user-id-scoped settings remain.
{
  const local = new MemoryStorage({
    "gb-theme": "dark",
    "gb-locale": "pt-BR",
    "gb-accent": "#123456",
    "gb_launcher_disabled_apps:o1:u1": '["mail"]',
    "gb_launcher_disabled_apps": '["docs"]',
  });
  const session = new MemoryStorage();
  const tab = loadTab(local, session);
  const iso = tab.GBSessionIsolation;

  check(iso.applyIdentity(A).changed === false, "first identity claims the scope");
  seedSessionState(local, session);
  local.setItem("gb-user-settings:o1:u1:sidebar", "expanded");

  const result = iso.applyIdentity(B);
  check(result.changed === true, "user switch is detected");
  check(result.previous === "o1|u1", "previous identity is reported");
  check(result.current === "o1|u2", "new identity is recorded");
  check(result.cleared.length >= 20, "switch reports every scoped key it removed");
  assertSessionStateGone(local, session, "user switch");

  check(local.getItem("gb-theme") === "dark", "theme preference survives a switch");
  check(local.getItem("gb-locale") === "pt-BR", "locale preference survives a switch");
  check(local.getItem("gb-accent") === "#123456", "accent preference survives a switch");
  check(local.getItem("gb_launcher_disabled_apps:o1:u1") === '["mail"]',
    "user setting namespaced by user id is preserved");
  check(local.getItem("gb-user-settings:o1:u1:sidebar") === "expanded",
    "user settings namespace is preserved");
  check(local.getItem("gb_launcher_disabled_apps") === null,
    "legacy user setting without a user id is removed");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|u2", "marker follows the new identity");
}

// 2. A workspace change for the same user is also an isolation boundary.
{
  const local = new MemoryStorage({
    "gb_launcher_disabled_apps:o1:u1": '["mail"]',
  });
  const session = new MemoryStorage();
  const iso = loadTab(local, session).GBSessionIsolation;
  iso.applyIdentity(A);
  local.setItem("gb-offline-draft:doc-1", '{"c":"org one draft","s":"o1|u1"}');
  local.setItem("gb_token", "workspace-one-token");
  local.setItem("gb-workspace-tabs", "workspace one tabs");

  const result = iso.applyIdentity(A_OTHER_WORKSPACE);
  check(result.changed === true, "workspace switch is detected");
  check(local.getItem("gb-offline-draft:doc-1") === null,
    "workspace switch removes the old draft");
  check(local.getItem("gb_token") === null, "workspace switch removes the old token");
  check(local.getItem("gb-workspace-tabs") === null,
    "workspace switch removes per-workspace caches");
  check(local.getItem("gb_launcher_disabled_apps:o1:u1") === '["mail"]',
    "user-level setting survives a workspace switch");
  check(local.getItem(iso.IDENTITY_KEY) === "o2|u1", "marker includes the workspace");
}

// 3. Logout (clearAll) removes both stores and the marker.
{
  const local = new MemoryStorage({
    "gb-theme": "dark",
    "gb_launcher_disabled_apps:o1:u1": '["mail"]',
  });
  const session = new MemoryStorage();
  const iso = loadTab(local, session).GBSessionIsolation;
  iso.applyIdentity(A);
  seedSessionState(local, session);

  const cleared = iso.clearAll();
  check(cleared.length >= 20, "clearAll reports every scoped key it removed");
  assertSessionStateGone(local, session, "logout");
  check(local.getItem(iso.IDENTITY_KEY) === null, "identity marker removed on logout");
  check(local.getItem("gb-theme") === "dark", "theme preference survives logout");
  check(local.getItem("gb_launcher_disabled_apps:o1:u1") === '["mail"]',
    "namespaced user setting survives logout");
}

// 4. Two tabs: tab A's queued write lands after tab B switches identity. It
// must be rejected instead of recreating A's draft for B to inherit.
{
  const local = new MemoryStorage();
  const tabA = loadTab(local, new MemoryStorage());
  tabA.GBSessionIsolation.applyIdentity(A);
  check(tabA.GBOfflineDraft.save("doc-1", "A secret draft") === true,
    "tab A saves a draft under identity A");
  check(draftKeys(local).length === 1, "the draft is queued in storage");
  const pendingWrite = function () {
    return tabA.GBOfflineDraft.save("doc-1", "A late queued write");
  };

  const tabB = loadTab(local, new MemoryStorage());
  const switched = tabB.GBSessionIsolation.applyIdentity(B);
  check(switched.changed === true, "tab B switches to identity B");
  check(draftKeys(local).length === 0, "switching purges identity A's draft");

  check(pendingWrite() === false, "tab A refuses its stale queued write");
  check(draftKeys(local).length === 0, "the queued write cannot resurrect A's draft");
  check(tabA.GBOfflineDraft.load("doc-1") === null, "tab A can no longer read the draft");

  const tabBReloaded = loadTab(local, new MemoryStorage());
  check(tabBReloaded.GBOfflineDraft.save("doc-2", "B draft") === true,
    "identity B writes its own draft after reload");
  check(draftKeys(local).join(",") === "gb-offline-draft:doc-2",
    "only identity B's draft is stored");
  check(JSON.parse(local.getItem("gb-offline-draft:doc-2")).s === "o1|u2",
    "draft records the identity that wrote it");
}

// 5. A draft left with another identity's marker is never returned.
{
  const local = new MemoryStorage();
  const iso = loadTab(local, new MemoryStorage()).GBSessionIsolation;
  iso.applyIdentity(B);
  local.setItem("gb-offline-draft:legacy", JSON.stringify({ c: "A draft", s: "o1|u1" }));
  const sandbox = loadTab(local, new MemoryStorage());
  check(sandbox.GBOfflineDraft.load("legacy") === null,
    "a draft scoped to another identity is not loaded");
}

// 6. Two tabs: a notification poll queued under identity A cannot rewrite the
// delivery dedupe after tab B switches.
{
  const local = new MemoryStorage();
  const feed = {
    items: [{ id: "row-9", state: "delivered", title: "A notification" }],
    unread: 1,
  };
  const fetchStub = function () {
    return Promise.resolve({
      ok: true,
      status: 200,
      json: function () { return Promise.resolve(feed); },
    });
  };
  const toasts = {
    show: function () {},
    setFeed: function () {},
    setUnread: function () {},
  };
  const tabA = loadTab(local, new MemoryStorage());
  tabA.GBSessionIsolation.applyIdentity(A);
  const pageA = loadTab(local, new MemoryStorage(), {
    notifications: true,
    fetch: fetchStub,
    toasts: toasts,
  });

  const tabB = loadTab(local, new MemoryStorage());
  tabB.GBSessionIsolation.applyIdentity(B);
  check(local.getItem("gb-notifications-delivered") === null,
    "notification dedupe is purged on the switch");

  pageA.GBNotificationsSync.poll().then(function () {
    check(local.getItem("gb-notifications-delivered") === null,
      "the stale poll cannot recreate notification dedupe");
    finish();
  }).catch(function (error) {
    check(false, "notification poll failed: " + error.message);
    finish();
  });
}

function finish() {
  // Static wiring checks: the writers consult the isolation scope.
  const draft = fs.readFileSync(DRAFT, "utf8");
  const notifications = fs.readFileSync(NOTIFICATIONS, "utf8");
  const isolation = fs.readFileSync(ISOLATION, "utf8");
  check(isolation.indexOf('"gb-offline-draft:"') !== -1, "isolation lists the draft prefix");
  check(isolation.indexOf('"gb-notifications-"') !== -1, "isolation lists the notification prefix");
  check(isolation.indexOf('"gb_token"') !== -1, "isolation lists the legacy gb_token key");
  check(isolation.indexOf('"gb_access_token"') !== -1, "isolation lists the legacy gb_access_token key");
  check(isolation.indexOf('"token"') !== -1, "isolation lists the legacy token key");
  check(isolation.indexOf('"id_token"') !== -1, "isolation lists the legacy id_token key");
  check(draft.indexOf("scopeIsCurrent") !== -1, "offline drafts reject stale writers");
  check(notifications.indexOf("scopeIsCurrent") !== -1,
    "notification dedupe rejects stale writers");

  console.log(
    "session_isolation_purge: " + passed + " passed, " + failed + " failed",
  );
  process.exit(failed === 0 ? 0 : 1);
}
