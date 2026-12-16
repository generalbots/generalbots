"use strict";
// #3572 follow-up — a chat session id and its cached history belong to the
// account that wrote them. Switching identities must not request the old id.
// Run: node botui/tests/chat_session_isolation.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const UI = path.join(__dirname, "..", "ui", "suite");
const ISOLATION = path.join(UI, "js", "session-isolation.js");
const CHAT_INIT = path.join(UI, "chat", "chat-init_a.js");
const CHAT_SESSION = path.join(UI, "chat", "chat-session.js");
const SIDEBAR = path.join(UI, "js", "sidebar_a_core.js");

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
  vm.runInNewContext(fs.readFileSync(ISOLATION, "utf8"), sandbox, {
    filename: ISOLATION,
  });
  return sandbox.GBSessionIsolation;
}

const A = { id: "u1", org_id: "o1" };
const B = { id: "u2", org_id: "o1" };
const OLD_SESSION = "11111111-1111-4111-8111-111111111111";
const NEW_SESSION = "22222222-2222-4222-8222-222222222222";
const OLD_HISTORY = "gb_chat_history_" + OLD_SESSION;

function seedAccountA(local, iso) {
  iso.applyIdentity(A);
  iso.writeChatSession("default", OLD_SESSION, "u1");
  local.setItem(OLD_HISTORY, JSON.stringify([{ sender: "user", content: "A secret" }]));
  local.setItem("gb.tabs.v1", JSON.stringify({
    tabs: [{ id: "tab-1", sessionId: OLD_SESSION }],
    scope: "o1|u1",
  }));
  local.setItem("gb.multichat.v1", JSON.stringify({
    tabs: { "tab-1": { sessionId: OLD_SESSION, scrollback: [{ content: "A secret" }] } },
    scope: "o1|u1",
  }));
}

// 1. Identity A owns the persisted session and its local history.
{
  const local = new MemoryStorage();
  const iso = loadIsolation(local, new MemoryStorage());
  seedAccountA(local, iso);
  check(iso.readChatSession("default") === OLD_SESSION,
    "identity A reads its own session id");
  check(local.getItem(OLD_HISTORY) !== null,
    "identity A keeps its cached history");
}

// 2. Switching to identity B clears the session id, cached history and the
// chat tab/multichat caches that also carry the old session id.
{
  const local = new MemoryStorage();
  const iso = loadIsolation(local, new MemoryStorage());
  seedAccountA(local, iso);
  const result = iso.applyIdentity(B);
  check(result.changed === true, "account switch is detected");
  check(local.getItem("gb.chat.session.default") === null,
    "old chat session id is removed");
  check(local.getItem(OLD_HISTORY) === null,
    "old cached history is removed");
  check(local.getItem("gb.tabs.v1") === null,
    "old tab state is removed");
  check(local.getItem("gb.multichat.v1") === null,
    "old multichat state is removed");
  check(iso.readChatSession("default") === "",
    "identity B has no persisted session id");
}

// 3. Re-scope check: even when the purge did not run, a record written under
// A's marker is refused for B and deleted with its cached history.
{
  const local = new MemoryStorage();
  const iso = loadIsolation(local, new MemoryStorage());
  iso.applyIdentity(B);
  local.setItem("gb.chat.session.default",
    JSON.stringify({ scope: "o1|u1", session_id: OLD_SESSION }));
  local.setItem(OLD_HISTORY, JSON.stringify([{ content: "A secret" }]));
  check(iso.readChatSession("default") === "",
    "another identity's session record is not returned");
  check(local.getItem("gb.chat.session.default") === null,
    "the stale record is removed");
  check(local.getItem(OLD_HISTORY) === null,
    "the stale record's history is removed");
}

// 4. Boot simulation: identity B never sends identity A's session id, not to
// /api/auth and not to the history endpoint. Only the server-chosen id is used.
{
  const local = new MemoryStorage();
  const iso = loadIsolation(local, new MemoryStorage());
  seedAccountA(local, iso);
  const requests = [];

  function boot(user) {
    iso.applyIdentity(user);
    const stored = iso.readChatSession("default");
    // Production no longer forwards a stored id to /api/auth.
    requests.push("/api/auth?bot_name=default");
    if (stored) {
      requests.push("/api/chat/history/sessions/" + stored + "/messages");
    }
    // Production always loads the session id /api/auth returned.
    requests.push("/api/chat/history/sessions/" + NEW_SESSION + "/messages");
    iso.writeChatSession("default", NEW_SESSION, user.id);
  }

  boot(B);
  check(requests.indexOf("/api/chat/history/sessions/" + OLD_SESSION + "/messages") === -1,
    "no history request uses the old session id");
  check(!requests.some(function (url) { return url.indexOf(OLD_SESSION) !== -1; }),
    "no request at all carries the old session id");
  check(requests.indexOf("/api/chat/history/sessions/" + NEW_SESSION + "/messages") !== -1,
    "the new account loads its own session");
  check(iso.readChatSession("default") === NEW_SESSION,
    "the new session id is stored for identity B");
}

// 5. Wiring: chat boot and bot switch use the scoped helpers.
{
  const init = fs.readFileSync(CHAT_INIT, "utf8");
  const switchBot = fs.readFileSync(CHAT_SESSION, "utf8");
  const iso = loadIsolation(new MemoryStorage(), new MemoryStorage());

  check(iso.isSensitive("gb.tabs.v1", []), "tab state is identity-scoped");
  check(iso.isSensitive("gb.multichat.v1", []), "multichat state is identity-scoped");
  check(iso.isSensitive("gb.chat.session.default", []),
    "chat session key is identity-scoped");
  check(init.indexOf("readChatSession") !== -1,
    "chat boot verifies the scoped session id");
  check(init.indexOf("writeChatSession") !== -1,
    "chat boot stores the server session id scoped");
  check(init.indexOf("loadSessionHistory(auth.session_id") !== -1,
    "chat boot loads only the server-chosen session");
  check(init.indexOf('"&session_id=" + encodeURIComponent(requestedSession)') === -1,
    "chat boot does not forward a persisted session id");
  check(switchBot.indexOf("writeChatSession") !== -1,
    "switching bots stores the session id scoped");

  const sidebar = fs.readFileSync(SIDEBAR, "utf8");
  check(sidebar.indexOf("GBSessionIsolation.applyIdentity(user)") !== -1,
    "desktop boot applies the server identity to the isolation scope");
  check(sidebar.indexOf("/api/auth/me") !== -1,
    "the identity applied is the authenticated /api/auth/me response");
}

console.log(
  "chat_session_isolation: " + passed + " passed, " + failed + " failed",
);
process.exit(failed === 0 ? 0 : 1);
