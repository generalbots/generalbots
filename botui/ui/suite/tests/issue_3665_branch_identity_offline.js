"use strict";

/*
 * #3665 — a branch switch must be an identity boundary.
 *
 * session-isolation.js:identityOf() used the workspace/org id before
 * branch_id, so a workspace-only tenant produced the marker `org|user` and a
 * branch change never moved it: the previous branch's drafts, tokens and
 * workspace caches stayed readable to the new branch. The marker now carries
 * the branch as its own segment (`workspace|branch|user`) whenever the user
 * has one, and a change of that segment purges the scoped state. Tenants
 * without a branch keep the exact `workspace|user` marker they had, so their
 * existing marker is not invalidated.
 *
 * Offline only: the shipped module runs in a vm context over in-memory
 * storage, exactly like botui/tests/session_isolation.test.js.
 * Run: node botui/ui/suite/tests/issue_3665_branch_identity_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.join(__dirname, "..", "js", "session-isolation.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed += 1;
  } else {
    failed += 1;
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

/* Keys that belong to an identity scope in both stores. */
const SCOPED_LOCAL = [
  "gb-access-token",
  "gb-offline-draft:doc-1",
  "gb-workspace-tabs",
  "gb_chat_default",
  "gb-notifications-delivered",
];

function seedScoped(local, session) {
  local.setItem("gb-access-token", "branch-one-token");
  local.setItem("gb-offline-draft:doc-1", '{"c":"branch one draft"}');
  local.setItem("gb-workspace-tabs", '{"tabs":["private"]}');
  local.setItem("gb_chat_default", "branch one chat");
  local.setItem("gb-notifications-delivered", '{"row-1":1}');
  session.setItem("gb-access-token", "branch-one-session-token");
  session.setItem("gb_chat_default", "branch one session chat");
}

function assertScopedGone(local, session, where) {
  SCOPED_LOCAL.forEach(function (key) {
    check(local.getItem(key) === null, where + ": local " + key + " removed");
  });
  ["gb-access-token", "gb_chat_default"].forEach(function (key) {
    check(session.getItem(key) === null, where + ": session " + key + " removed");
  });
}

function assertScopedKept(local, session, where) {
  check(local.getItem("gb-access-token") === "branch-one-token",
    where + ": local token kept");
  check(local.getItem("gb-offline-draft:doc-1") === '{"c":"branch one draft"}',
    where + ": local draft kept");
  check(session.getItem("gb-access-token") === "branch-one-session-token",
    where + ": session token kept");
}

/* 1. The marker carries the branch as its own segment. */
{
  const iso = loadIsolation(new MemoryStorage(), new MemoryStorage());
  check(
    iso.identityOf({ id: "u1", org_id: "o1", branch_id: "b1" }) === "o1|b1|u1",
    "org + branch identity is org|branch|user",
  );
  check(
    iso.identityOf({ id: "u1", workspace_id: "w1", branch_id: "b1" }) === "w1|b1|u1",
    "workspace + branch identity is workspace|branch|user",
  );
  check(
    iso.identityOf({ id: "u1", org_id: "o1", branch_id: "b1" }) !==
      iso.identityOf({ id: "u1", org_id: "o1", branch_id: "b2" }),
    "a branch change changes the identity",
  );
  check(iso.userIdOf("o1|b1|u1") === "u1", "user id is the last segment");
}

/* 2. A workspace-only identity (org id in front, branch ignored before #3665)
 *    now detects a branch change and purges every scoped key. */
{
  const local = new MemoryStorage({
    "gb-theme": "dark",
    "gb-locale": "pt-BR",
    "gb_launcher_disabled_apps:o1:u1": '["mail"]',
  });
  const session = new MemoryStorage();
  const iso = loadIsolation(local, session);

  const first = iso.applyIdentity({ id: "u1", org_id: "o1", branch_id: "b1" });
  check(first.changed === false, "first branch identity claims the scope");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|b1|u1",
    "marker records the first branch");

  seedScoped(local, session);
  const switched = iso.applyIdentity({ id: "u1", org_id: "o1", branch_id: "b2" });
  check(switched.changed === true, "branch change is an identity change");
  check(switched.previous === "o1|b1|u1", "previous branch identity is reported");
  check(switched.current === "o1|b2|u1", "new branch identity is reported");
  check(switched.cleared.length >= 6,
    "branch switch reports every scoped key it removed");
  assertScopedGone(local, session, "branch switch");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|b2|u1",
    "marker follows the new branch");
  check(local.getItem("gb-theme") === "dark", "theme survives a branch switch");
  check(local.getItem("gb-locale") === "pt-BR", "locale survives a branch switch");
  check(local.getItem("gb_launcher_disabled_apps:o1:u1") === '["mail"]',
    "user-namespaced setting survives a branch switch");
}

/* 3. Same branch, same user, same workspace: stable, nothing is purged. */
{
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const iso = loadIsolation(local, session);

  iso.applyIdentity({ id: "u1", org_id: "o1", branch_id: "b1" });
  seedScoped(local, session);

  const same = iso.applyIdentity({
    user_id: "u1",
    organization_id: "o1",
    branch_id: "b1",
  });
  check(same.changed === false, "same branch is stable across field aliases");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|b1|u1",
    "marker is unchanged for the same branch");
  assertScopedKept(local, session, "same branch");
}

/* 4. A workspace id (not only an org id) is also branch-scoped. */
{
  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const iso = loadIsolation(local, session);

  iso.applyIdentity({ id: "u1", workspace_id: "w1", branch_id: "b1" });
  seedScoped(local, session);

  const switched = iso.applyIdentity({ id: "u1", workspace_id: "w1", branch_id: "b2" });
  check(switched.changed === true, "workspace + branch change is detected");
  check(switched.previous === "w1|b1|u1" &&
    switched.current === "w1|b2|u1", "workspace branch marker moved");
  assertScopedGone(local, session, "workspace branch switch");
}

/* 5. Tenants without a branch keep the exact legacy marker and stay stable. */
{
  const iso = loadIsolation(new MemoryStorage(), new MemoryStorage());
  check(iso.identityOf({ id: "u1", org_id: "o1" }) === "o1|u1",
    "no-branch org identity keeps workspace|user");
  check(iso.identityOf({ id: "u1", workspace_id: "w1" }) === "w1|u1",
    "no-branch workspace identity keeps workspace|user");
  check(iso.identityOf({ id: "u1" }) === "|u1",
    "no workspace and no branch keeps the empty scope segment");
}

{
  const local = new MemoryStorage({ "gb-theme": "dark" });
  const session = new MemoryStorage();
  const iso = loadIsolation(local, session);

  // A marker written by the previous release must still match.
  local.setItem(iso.IDENTITY_KEY, "o1|u1");
  seedScoped(local, session);

  const stable = iso.applyIdentity({ id: "u1", org_id: "o1" });
  check(stable.changed === false, "legacy no-branch marker is not invalidated");
  check(local.getItem(iso.IDENTITY_KEY) === "o1|u1",
    "no-branch marker is written back unchanged");
  assertScopedKept(local, session, "no-branch tenant");
  check(local.getItem("gb-theme") === "dark", "no-branch preference survives");
}

/* 6. A branch-only tenant (branch used as the scope) still works and a branch
 *    change moves the identity. */
{
  const iso = loadIsolation(new MemoryStorage(), new MemoryStorage());
  check(iso.identityOf({ id: "u1", branch_id: "b1" }) === "b1|u1",
    "branch-only identity is branch|user");
  check(iso.identityOf({ id: "u1", branch_id: "b1" }) !==
    iso.identityOf({ id: "u1", branch_id: "b2" }),
    "branch-only tenant detects a branch change");

  const local = new MemoryStorage();
  const session = new MemoryStorage();
  const tenant = loadIsolation(local, session);
  tenant.applyIdentity({ id: "u1", branch_id: "b1" });
  seedScoped(local, session);
  const switched = tenant.applyIdentity({ id: "u1", branch_id: "b2" });
  check(switched.changed === true, "branch-only branch switch is detected");
  assertScopedGone(local, session, "branch-only switch");
}

/* 7. A map that carries both an equal branch and workspace is not duplicated. */
{
  const iso = loadIsolation(new MemoryStorage(), new MemoryStorage());
  check(
    iso.identityOf({ id: "u1", org_id: "o1", branch_id: "o1" }) === "o1|u1",
    "branch equal to the workspace is not repeated",
  );
}

console.log(
  "issue_3665_branch_identity: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
