"use strict";
/* #3295 — conversation list search + paging harness (chat sidebar).

   Runs the two shipping modules (`sidebar-convos.js`, `sidebar-history.js`) in
   a stub DOM and proves, without a browser or a server:

   1. the route contract matches the Rust handler: it accepts only
      `limit`/`bot_name`/`locked`, so `ROUTE.search`/`ROUTE.offset` stay null;
   2. one request per typed query (debounced), with the paged request shape;
   3. page 2 carries the cursor when the route ever declares one, and widens
      `limit` when it does not;
   4. the no-results, error+retry and end-of-list states, written into the
      `#gbConvStatus` live region the module builds beside the list;
   5. the 450-line budget for both modules and the desktop.html cache-bust.

   Run: node botui/ui/suite/tests/webtest-chat-conv-paging.js */

var fs = require("fs");
var path = require("path");
var stub = require("./chat-conv-stub-dom");

var ROOT = path.resolve(__dirname, "../../../..");
var CONVOS = "botui/ui/suite/js/sidebar-convos.js";
var HISTORY = "botui/ui/suite/js/sidebar-history.js";
var SERVER = "botserver/src/main_module/routes/chat_history/sessions.rs";
var DESKTOP = "botui/ui/suite/desktop.html";

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function size(rel) { return read(rel).split(/\r?\n/).length; }

var failures = [];
function expect(ok, message) { if (!ok) failures.push(message); }

function sessions(count, prefix) {
  var out = [], now = Date.now();
  for (var i = 0; i < count; i++) {
    var iso = new Date(now - i * 60000).toISOString();
    out.push({
      session_id: prefix + "-" + i, bot_id: "b-" + i, title: prefix + " conversation " + i,
      created_at: iso, updated_at: iso, locked: false
    });
  }
  return out;
}
function ok(list) {
  return { ok: true, status: 200, json: function () { return Promise.resolve({ sessions: list }); } };
}
function fail(status) {
  return { ok: false, status: status, json: function () { return Promise.resolve({}); } };
}

/* Fresh modules over a fresh DOM. Script order mirrors desktop.html: convos
   loads first, history (shared row builder / list chrome) after it. The search
   input is the chrome `sidebar-history.install()` mounts in the browser; here
   it is mounted directly so the harness needs no HTML parser. */
function boot() {
  var doc = stub.makeDocument();
  var chrome = doc.createElement("div");
  var input = doc.createElement("input");
  input.id = "gbConvSearch";
  var list = doc.createElement("div");
  list.id = "chatConversations";
  var feedback = doc.createElement("div");
  feedback.id = "sidebarFeedbackBox";
  chrome.appendChild(input);
  chrome.appendChild(list);
  chrome.appendChild(feedback);
  doc.body.appendChild(chrome);
  var env = stub.makeEnv(doc);
  env.load(CONVOS);
  env.load(HISTORY);
  return {
    doc: doc, env: env, input: input, list: list, mod: env.sandbox.GBSidebarConvos,
    type: function (value) {
      input.value = value;
      input.dispatchEvent({ type: "input", target: input });
    },
    items: function () { return list.querySelectorAll(".chat-sidebar-conv-item"); },
    headings: function () { return list.querySelectorAll(".gb-conv-group-title"); },
    state: function () {
      var status = doc.getElementById("gbConvStatus");
      return status ? status.getAttribute("data-gb-conv-state") : null;
    }
  };
}

/* ── 1. route contract, proven against the Rust handler ──────────────────── */
function routeContract() {
  var server = read(SERVER);
  var accepted = (server.match(/params\s*\.get\("([^"]+)"\)/g) || [])
    .map(function (call) { return call.slice(call.indexOf('"') + 1, call.lastIndexOf('"')); })
    .sort();
  expect(accepted.join(",") === "bot_name,limit,locked",
    "server handler accepts [" + accepted.join(",") + "], expected bot_name,limit,locked");
  expect(!/\boffset\b/.test(server), "handler source mentions offset — re-verify ROUTE.offset");
  expect(!/\bsearch\b/.test(server), "handler source mentions search — re-verify ROUTE.search");

  var ROUTE = boot().mod.ROUTE;
  expect(ROUTE.limit === "limit", "ROUTE.limit must be the handler's `limit`");
  expect(ROUTE.bot === "bot_name", "ROUTE.bot must be the handler's `bot_name`");
  expect(ROUTE.search === null, "ROUTE.search must stay null: the handler has no text filter");
  expect(ROUTE.offset === null, "ROUTE.offset must stay null: the handler has no cursor");
}

/* ── 2. one request per query, paged request shape, status region ────────── */
async function pagingAndSearch() {
  var app = boot();
  app.env.reply(function () { return ok(sessions(30, "s")); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();
  expect(app.env.requests.length === 1, "first load must be one request, got " + app.env.requests.length);
  expect(app.env.requests[0] === "/api/chat/history/sessions?limit=30&bot_name=default",
    "first request shape changed: " + app.env.requests[0]);
  expect(app.items().length === 30, "page 1 must render 30 rows, got " + app.items().length);
  expect(!!app.doc.getElementById("gbConvMore"), "page 1 of a longer list needs a show-more row");

  var status = app.doc.getElementById("gbConvStatus");
  expect(!!status, "#gbConvStatus must be built by the module");
  if (status) {
    expect(status.getAttribute("role") === "status", "#gbConvStatus must be role=status");
    expect(status.getAttribute("aria-live") === "polite", "#gbConvStatus must be aria-live=polite");
    expect(!app.list.contains(status), "#gbConvStatus must survive paint(): keep it outside the list");
    expect(app.list.nextSibling === status, "#gbConvStatus must sit right after the list");
    expect(status.hidden === true, "an empty status line must stay hidden, not leave a padded box");
  }
  expect(read(DESKTOP).indexOf('id="gbConvStatus"') === -1,
    "desktop.html must not hardcode #gbConvStatus — the module builds it");

  app.env.reply(function () { return ok(sessions(200, "s")); });
  app.type("c");
  app.type("co");
  app.type("con");
  await stub.settle();
  expect(app.env.requests.length === 1, "typing without a pause must not request, got " + app.env.requests.length);
  app.env.flush();
  await stub.settle();
  expect(app.env.requests.length === 2, "one debounced query must be one request, got " + app.env.requests.length);
  expect(app.env.requests[1].indexOf("limit=200") !== -1,
    "the widest read must ask for the documented limit maximum: " + app.env.requests[1]);
  expect(app.env.requests[1].indexOf("search=") === -1 && app.env.requests[1].indexOf("q=") === -1,
    "no filter parameter may be invented: " + app.env.requests[1]);
  expect((status && status.textContent || "").indexOf("200") !== -1,
    "status must report the match count, got: " + (status && status.textContent));
}

/* ── 3. page 2: widen when there is no cursor, carry it when there is ────── */
async function pageTwo() {
  var app = boot();
  app.env.reply(function () { return ok(sessions(30, "p")); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();

  app.env.reply(function () { return ok(sessions(30, "q")); });
  app.mod.loadMore();
  await stub.settle();
  expect(app.env.requests.length === 2, "loadMore past the held window must request once");
  expect(app.env.requests[1].indexOf("limit=60") !== -1,
    "without a cursor page 2 widens limit: " + app.env.requests[1]);
  expect(app.env.requests[1].indexOf("offset=") === -1,
    "an offset parameter the server never reads must not be sent: " + app.env.requests[1]);
  expect(app.items().length === 60, "page 2 must append the second window, got " + app.items().length);
  var last = app.items()[59];
  ["open", "lock", "rename", "delete"].forEach(function (action) {
    expect(!!last.querySelector(".chat-sidebar-conv-" + action),
      "an appended row must keep its " + action + " affordance");
  });
  app.mod.highlightActive(last.getAttribute("data-session-id"));
  expect(last.classList.contains("active"), "an appended row must be highlightable");
  expect(last.querySelector(".chat-sidebar-conv-open").getAttribute("aria-current") === "true",
    "the appended active row must expose aria-current");

  var cursor = boot();
  cursor.env.reply(function () { return ok(sessions(30, "c")); });
  cursor.mod.loadHistory();
  cursor.env.flush();
  await stub.settle();
  cursor.mod.ROUTE.offset = "offset";
  cursor.env.reply(function () { return ok(sessions(30, "d")); });
  cursor.mod.loadMore();
  await stub.settle();
  expect((cursor.env.requests[1] || "").indexOf("offset=30") !== -1,
    "page 2 must carry the server cursor when the route declares one: " + cursor.env.requests[1]);

  cursor.mod.ROUTE.search = "q";
  cursor.env.reply(function () { return ok(sessions(4, "e")); });
  cursor.type("term");
  cursor.env.flush();
  await stub.settle();
  var last = cursor.env.requests[cursor.env.requests.length - 1] || "";
  expect(last.indexOf("q=term") !== -1, "a declared filter parameter must reach the request: " + last);
}

/* ── 4. no results for the typed query ──────────────────────────────────── */
async function noResults() {
  var app = boot();
  app.env.reply(function () { return ok(sessions(5, "alpha")); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();

  app.env.reply(function () { return ok(sessions(5, "alpha")); });
  app.type("zzz-nothing");
  app.env.flush();
  await stub.settle();
  expect(app.state() === "sidebar-conv-no-matches",
    "a query with no match must render sidebar-conv-no-matches, got " + app.state());
  var status = app.doc.getElementById("gbConvStatus");
  expect((status && status.textContent || "").indexOf("zzz-nothing") !== -1,
    "the no-match status must name the query, got: " + (status && status.textContent));
}

/* ── 5. error + retry: the retry repeats the failed request ─────────────── */
async function errorRetry() {
  var app = boot();
  app.env.reply(function () { return fail(500); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();
  expect(app.state() === "sidebar-history-unavailable",
    "a failed first page must render sidebar-history-unavailable, got " + app.state());
  var row = app.doc.getElementById("gbConvState");
  var button = row && row.children[0];
  expect(!!button, "the error row must offer a retry button");

  app.env.reply(function () { return ok(sessions(3, "r")); });
  if (button) button.click();
  await stub.settle();
  expect(app.env.requests.length === 2, "retry must send exactly one request");
  expect(app.env.requests[1] === app.env.requests[0],
    "retry must repeat the failed request, got " + app.env.requests[1] + " vs " + app.env.requests[0]);
  expect(app.items().length === 3, "the retried page must render, got " + app.items().length);
}

/* ── 6. search: one message, one owner of the query ─────────────────────── */
async function searchState() {
  var app = boot();
  app.env.reply(function () { return ok(sessions(6, "alpha")); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();
  app.env.flush();            // the repaint asks for a regrouping on the next turn
  await stub.settle();
  expect(app.headings().length === 1,
    "a same-day page must sit under one heading, got " + app.headings().length);

  app.type("alpha conversation 1");
  app.env.flush();
  await stub.settle();
  expect(app.headings().length === 1,
    "a repaint must not drop the date headings, got " + app.headings().length);
  var status = app.doc.getElementById("gbConvStatus");
  expect(app.state() === "sidebar-conv-status-match",
    "one hit must report the singular match line, got " + app.state());
  expect((status.textContent || "").indexOf("1 ") !== -1,
    "the count must name the matches, got: " + status.textContent);
  expect(!app.list.contains(app.doc.getElementById("gbConvState")),
    "the match count must not be repeated inside the list");

  // The row's time label ("now") is not a title: it must not match.
  app.type("now");
  app.env.flush();
  await stub.settle();
  expect(app.state() === "sidebar-conv-no-matches",
    "a time label must not make a conversation match, got " + app.state());
}

/* ── 7. end of list ─────────────────────────────────────────────────────── */
async function endOfList() {
  var app = boot();
  app.env.reply(function () { return ok(sessions(5, "end")); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();
  expect(app.state() === "sidebar-conv-end",
    "a short window is the end of the list, got " + app.state());
  expect(!app.doc.getElementById("gbConvMore"), "no show-more row after the end of the list");
  expect(!app.doc.getElementById("gbConvState"),
    "the end state belongs in the status line, not in a second row inside the list");
  var status = app.doc.getElementById("gbConvStatus");
  expect((status && status.textContent || "").length > 0, "the end state must reach the status region");
  expect(status && status.hidden === false, "a populated status line must be visible");
}

/* ── 8. 401: one sign-in row, no stale loading line ─────────────────────── */
async function signedOut() {
  var app = boot();
  app.env.reply(function () { return fail(401); });
  app.mod.loadHistory();
  app.env.flush();
  await stub.settle();
  var hint = app.list.querySelector(".chat-sidebar-signin-hint");
  expect(!!hint, "a 401 must render the sign-in row");
  expect(hint && hint.textContent.indexOf("Sign in") !== -1,
    "the sign-in row must say what to do, got: " + (hint && hint.textContent));
  var status = app.doc.getElementById("gbConvStatus");
  expect((status.textContent || "").indexOf("Sign in") !== -1,
    "a 401 must replace the loading line, got: " + status.textContent);
  expect(app.state() === "sidebar-sign-in-conversations",
    "the 401 state key must reach the status region, got " + app.state());
  expect(app.list.getAttribute("aria-busy") === "false", "a 401 must clear aria-busy");

  app.env.reply(function () { return ok(sessions(2, "back")); });
  app.mod.loadMore();
  await stub.settle();
  expect(app.env.requests.length === 1, "a signed-out list must not try to page");
}

/* ── 9. budgets ─────────────────────────────────────────────────────────── */
function budgets() {
  [CONVOS, HISTORY, "botui/ui/suite/tests/chat-conv-stub-dom.js"].forEach(function (rel) {
    var n = size(rel);
    expect(n <= 450, rel + " is " + n + " lines, over the 450-line budget");
  });
  expect(/sidebar-convos\.js\?v=(\d+)/.test(read(DESKTOP)),
    "desktop.html must cache-bust sidebar-convos.js");
}

(async function main() {
  routeContract();
  await pagingAndSearch();
  await pageTwo();
  await noResults();
  await errorRetry();
  await searchState();
  await endOfList();
  await signedOut();
  budgets();

  if (failures.length) {
    failures.forEach(function (message) { console.error("FAIL " + message); });
    console.error("FAIL: " + failures.length + " conversation paging assertion(s)");
    process.exitCode = 1;
    return;
  }
  console.log("PASS: conversation search + paging (route contract, debounce, page 2, states, headings, 401, budget)");
})();
