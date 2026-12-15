#!/usr/bin/env node
"use strict";

/*
 * #3719 — minimize live presence, cursor, activity and comment metadata by
 * document classification.
 *
 * This is a deterministic offline test. It loads the shipped
 * `js/collab-audience.js`, `js/collab-socket.js` and `js/collab.js` in a Node
 * vm and drives the real `_dispatch`/`send*` paths.
 *
 * The default document is *unclassified*: it must keep the historical
 * collaboration behaviour (names, avatars, cursor, selection, typing,
 * mentions, activity and comment metadata). A classified document narrows the
 * audience:
 *   confidential — coarse presence, no cursor/selection/follow, masked activity
 *   restricted   — count-only presence, no cursor/selection/typing/follow,
 *                  no activity rows, minimal comment metadata
 * A read-only/guest role narrows the same way even on an internal document.
 *
 * The server half (initial state, broadcast and REST history) is described as
 * a remaining gap in the report; this file proves the client policy and the
 * send/receive guards applied by the shipped modules.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3719_collab_audience_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + name);
  } catch (error) {
    failed += 1;
    console.error("FAIL " + name + " — " + (error && error.message ? error.message : error));
  }
}

function check(condition, label) {
  if (!condition) throw new Error(label);
}

function equal(actual, expected, label) {
  if (actual !== expected) {
    throw new Error(label + " (actual=" + JSON.stringify(actual) + ", expected=" + JSON.stringify(expected) + ")");
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function boot() {
  const sent = [];
  const document = {
    readyState: "complete",
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener() {},
    createElement(tag) {
      return {
        tagName: String(tag).toUpperCase(),
        style: {},
        dataset: {},
        children: [],
        className: "",
        innerHTML: "",
        textContent: "",
        appendChild(child) { this.children.push(child); return child; },
        addEventListener() {},
        setAttribute() {},
        removeChild() {},
        querySelector() { return null; }
      };
    },
    body: { appendChild() {} },
    head: { appendChild() {} }
  };
  const storage = {
    getItem() { return null; },
    setItem() {},
    removeItem() {}
  };
  const window = {
    document,
    location: { protocol: "http:", host: "localhost" },
    localStorage: storage,
    sessionStorage: storage,
    console,
    setTimeout,
    clearTimeout,
    setInterval() { return 0; },
    clearInterval() {},
    requestAnimationFrame() { return 0; },
    WebSocket: function WebSocket() {},
    gbLogError() {},
    gbT(key, fallback) { return fallback; }
  };
  window.window = window;
  window.globalThis = window;
  vm.createContext(window);
  ["js/collab-socket.js", "js/collab-audience.js", "js/collab.js"].forEach(function (rel) {
    vm.runInContext(readSuite(rel), window, { filename: rel });
  });
  return { window, document, sent, collab: window.GBCollab, audience: window.GBCollabAudience };
}

function makeCollab(options) {
  const env = boot();
  const calls = { presence: [], cursor: 0, selection: 0, typing: 0, edit: 0, message: 0 };
  env.collab._init(Object.assign({
    app: "docs",
    docId: "doc-3719",
    collaboratorsEl: null,
    typingEl: null,
    onPresence(users) { calls.presence.push(users); },
    onMessage(msg) { calls.message += 1; if (msg.msg_type === "cursor") calls.cursor += 1; },
    onSelection() { calls.selection += 1; },
    onTyping() { calls.typing += 1; },
    onEdit() { calls.edit += 1; },
    onConnect() {},
    onDisconnect() {}
  }, options || {}));
  env.collab.ws = {
    readyState: 1,
    send(text) { env.sent.push(JSON.parse(text)); }
  };
  return Object.assign(env, { calls });
}

function sentTypes(env) {
  return env.sent.map(function (msg) { return msg.msg_type; });
}

const peer = {
  msg_type: "join",
  user_id: "peer-1",
  user_name: "Peer One",
  user_color: "#ff0000",
  current_cell: "B2",
  position: 42
};

test("unclassified documents keep the historical full audience", function () {
  const env = makeCollab();
  const pol = env.collab.getAudience();
  equal(pol.level, "unclassified", "default level");
  equal(pol.presence, "full", "default presence");
  equal(pol.cursor, true, "default cursor");
  equal(pol.selection, true, "default selection");
  equal(pol.activity, "full", "default activity");
  equal(pol.comments, "full", "default comment metadata");
  equal(pol.normal, true, "unclassified is normal");
});

test("unclassified inbound presence, cursor, selection and typing are unchanged", function () {
  const env = makeCollab();
  env.collab._dispatch(peer);
  const users = env.collab.getKnownUsers();
  equal(users.length, 1, "peer visible");
  equal(users[0].user_name, "Peer One", "peer name visible");
  equal(users[0].current_cell, "B2", "cursor cell survives");
  env.collab._dispatch({ msg_type: "cursor", user_id: "peer-1", row: 1, col: 2 });
  env.collab._dispatch({ msg_type: "selection", user_id: "peer-1", content: "{\"start\":1,\"end\":2}" });
  env.collab._dispatch({ msg_type: "typing_start", user_id: "peer-1", row: 1, col: 2 });
  equal(env.calls.cursor, 1, "cursor callback fires");
  equal(env.calls.selection, 1, "selection callback fires");
  equal(env.calls.typing, 1, "typing callback fires");
});

test("unclassified outgoing cursor, selection, typing and mention still send raw payloads", function () {
  const env = makeCollab();
  equal(env.collab.sendCursor(3, 4), true, "cursor sent");
  equal(env.collab.sendSelection(5, 9), true, "selection sent");
  equal(env.collab.sendTypingStart(3, 4), true, "typing sent");
  equal(env.collab.sendMention("peer-1", "hi", 3), true, "mention sent");
  const types = sentTypes(env);
  check(types.indexOf("cursor") !== -1, "cursor frame present");
  check(types.indexOf("selection") !== -1, "selection frame present");
  check(types.indexOf("typing_start") !== -1, "typing frame present");
  check(types.indexOf("mention") !== -1, "mention frame present");
  const cursor = env.sent.find(function (msg) { return msg.msg_type === "cursor"; });
  equal(cursor.row, 3, "raw row kept");
  equal(cursor.col, 4, "raw column kept");
});

test("restricted documents expose only a participant count", function () {
  const env = makeCollab({ classification: "restricted" });
  const pol = env.collab.getAudience();
  equal(pol.presence, "count", "count-only presence");
  equal(pol.cursor, false, "cursor denied");
  equal(pol.selection, false, "selection denied");
  equal(pol.typing, "none", "typing denied");
  equal(pol.follow, false, "follow denied");
  equal(pol.activity, "none", "activity denied");
  env.collab._dispatch(peer);
  equal(env.collab.getKnownUsers().length, 0, "no peer identity");
  equal(env.collab.getAudienceCount(), 1, "participant counted");
  equal(env.calls.presence[env.calls.presence.length - 1].length, 0, "presence callback carries no identity");
});

test("restricted documents drop raw cursor and selection in both directions", function () {
  const env = makeCollab({ classification: "restricted" });
  env.collab._dispatch({ msg_type: "cursor", user_id: "peer-1", row: 1, col: 2 });
  env.collab._dispatch({ msg_type: "selection", user_id: "peer-1", content: "{\"start\":1,\"end\":2}" });
  env.collab._dispatch({ msg_type: "typing_start", user_id: "peer-1", row: 1, col: 2 });
  equal(env.calls.cursor, 0, "inbound cursor dropped");
  equal(env.calls.selection, 0, "inbound selection dropped");
  equal(env.calls.typing, 0, "inbound typing dropped");
  equal(env.collab.sendCursor(1, 2), false, "outgoing cursor refused");
  equal(env.collab.sendSelection(1, 2), false, "outgoing selection refused");
  equal(env.collab.sendTypingStart(1, 2), false, "outgoing typing refused");
  equal(env.collab.send("cursor", { row: 1, col: 2 }), false, "generic cursor frame refused");
  equal(env.collab.sendMention("peer-1", "hi", 1), false, "mention refused");
  equal(env.sent.length, 0, "no cursor/selection bytes left the client");
});

test("confidential documents coarsen presence and mask activity/comment metadata", function () {
  const env = makeCollab({ classification: "confidential" });
  const pol = env.collab.getAudience();
  equal(pol.presence, "coarse", "coarse presence");
  equal(pol.cursor, false, "cursor denied");
  equal(pol.activity, "aggregate", "activity aggregated");
  env.collab._dispatch(peer);
  const users = env.collab.getKnownUsers();
  equal(users.length, 1, "participant count kept");
  equal(users[0].user_name, "Participant", "identity masked");
  equal(Object.prototype.hasOwnProperty.call(users[0], "current_cell"), false, "cursor cell removed");
  const activity = env.audience.activityView(pol, {
    id: "a1", actor_id: "peer-1", actor_name: "Peer One", action: "edit",
    payload: { cell: "B2", value: "secret" }, ip: "10.0.0.1", created_at: "2026-12-15T10:11:12Z"
  });
  equal(activity.actor_name, "someone", "activity actor masked");
  equal(activity.payload, null, "activity payload dropped");
  equal(activity.ip, null, "activity ip dropped");
  equal(activity.created_at, "2026-12-15", "activity timestamp coarsened");
});

test("restricted comments keep the body but minimize author, mentions and anchor metadata", function () {
  const env = makeCollab({ classification: "restricted" });
  const pol = env.collab.getAudience();
  const view = env.audience.commentView(pol, {
    id: "c1", author_id: "peer-1", author_name: "Peer One", body: "Please review",
    mentions: ["@peer-1"], resolved_by: "peer-2", resource_id: "doc-1:cell:B2",
    reactions: [{ emoji: "👍", user_id: "peer-2" }],
    created_at: "2026-12-15T10:11:12Z", updated_at: "2026-12-15T11:12:13Z",
    replies: [{ id: "c2", author_id: "peer-2", author_name: "Peer Two", body: "ok", mentions: [], reactions: [] }]
  });
  equal(view.body, "Please review", "comment body preserved");
  equal(view.author_id, "", "author id removed");
  equal(view.author_name, "someone", "author name masked");
  equal(view.mentions.length, 0, "mentions removed");
  equal(view.resolved_by, null, "resolver removed");
  equal(view.resource_id, "", "anchor removed");
  equal(view.reactions.length, 0, "reaction identities removed");
  equal(view.metadataHidden, true, "renderer knows to hide metadata");
  equal(view.created_at, "2026-12-15", "comment timestamp coarsened");
  equal(view.replies[0].author_name, "someone", "reply author masked");
});

test("restricted activity and presence views expose neither rows nor peer identities", function () {
  const env = makeCollab({ classification: "restricted" });
  const pol = env.collab.getAudience();
  const users = [
    { user_id: "peer-1", user_name: "Peer One", current_cell: "B2" },
    { user_id: "peer-2", user_name: "Peer Two", current_cell: "C3" }
  ];
  equal(env.audience.visibleUsers(pol, users).length, 0, "no peer identity in presence view");
  equal(env.audience.count(pol, users), 2, "participant count remains available");
  equal(env.audience.activityView(pol, { id: "a1", action: "edit" }), null, "activity rows hidden");
});

test("viewer and guest roles narrow an otherwise internal document", function () {
  const env = boot();
  const viewer = env.audience.policy({ classification: "internal", role: "viewer" });
  equal(viewer.presence, "coarse", "viewer presence coarse");
  equal(viewer.cursor, false, "viewer cursor denied");
  equal(viewer.follow, false, "viewer follow denied");
  equal(viewer.activity, "aggregate", "viewer activity aggregated");
  const guest = env.audience.policy({ classification: "internal", role: "guest" });
  equal(guest.presence, "count", "guest count-only");
  equal(guest.activity, "none", "guest activity denied");
  equal(guest.comments, "minimal", "guest comment metadata minimized");
});

test("changing classification takes effect without a reconnect and restores full mode", function () {
  const env = makeCollab({ classification: "restricted" });
  env.collab._dispatch(peer);
  equal(env.collab.getKnownUsers().length, 0, "restricted hides peer before change");
  env.collab.setAudience({ classification: "internal" });
  env.collab._dispatch(peer);
  equal(env.collab.getKnownUsers().length, 1, "internal restores peer identity");
  equal(env.collab.getKnownUsers()[0].user_name, "Peer One", "name restored");
  env.collab.setAudience({ classification: "restricted" });
  equal(env.collab.getKnownUsers().length, 0, "restricted clears stale peer identity");
});

test("every shipped comments consumer loads the shared audience policy first", function () {
  const files = [
    "docs/docs.html", "sheet/sheet.html", "slides/slides.html",
    "project/project.html", "tasks/tasks.html"
  ];
  files.forEach(function (rel) {
    const html = readSuite(rel);
    const policy = html.indexOf("/suite/js/collab-audience.js");
    const comments = html.indexOf("/suite/js/collab-comments/01_helpers.js");
    check(policy !== -1, rel + " loads collab-audience.js");
    check(comments === -1 || policy < comments, rel + " loads the policy before the comment panel");
  });
});

console.log("====================================================================");
console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
console.log("MODE: Node vm; shipped collab-audience/collab-socket/collab modules; no browser or server");
console.log("====================================================================");
if (failed) process.exitCode = 1;
