"use strict";

// #3210 (docs half) — offline review queue and reconnect replay.
//
// Loads the shipped modules (48 collab API, 49 review state, 49b offline queue)
// into a vm sandbox with a scripted `fetch`, so the three behaviours the issue
// demands are exercised against the real code:
//   (a) a decision made offline is queued instead of lost,
//   (b) the queue is replayed on reconnect and the server's answer is adopted,
//   (c) a conflicting remote status is reported, not overwritten, and the
//       intent stays queued.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.resolve(__dirname, "..");
var MODULES = [
  "docs/modules/48_collab_sync.js",
  "docs/modules/49_review_state.js",
  "docs/modules/49b_collab_offline.js",
];

var PASS = 0;
var FAIL = 0;
var RESULTS = [];
var tests = [];

function test(name, fn) {
  tests.push({ name: name, fn: fn });
}

function assert(condition, msg) {
  if (!condition) throw new Error(msg || "Assertion failed");
}

function assertEqual(actual, expected, msg) {
  if (actual !== expected) {
    throw new Error((msg || "values differ") + " :: <" + actual + "> != <" + expected + ">");
  }
}

function readFile(relPath) {
  return fs.readFileSync(path.join(SUITE_DIR, relPath), "utf8");
}

function makeResponse(status, body) {
  var text = body == null ? "" : JSON.stringify(body);
  return {
    ok: status >= 200 && status < 300,
    status: status,
    text: function () { return Promise.resolve(text); },
  };
}

// Sandbox with a scripted transport. `route(request)` returns a response
// object, a rejected promise (a transport failure), or nothing for 404.
function fixture(options) {
  var opts = options || {};
  var store = {};
  var statusHost = { textContent: "" };
  var windowListeners = {};
  var requests = [];
  var online = opts.online !== false;
  var route = opts.route || function () { return makeResponse(204, null); };

  var activeArticle = { dataset: { docId: opts.docId || "doc-1" } };
  var windowObject = {
    gbT: function (key, fallback) { return fallback || key; },
    localStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
      },
      setItem: function (key, value) { store[key] = String(value); },
      removeItem: function (key) { delete store[key]; },
    },
    navigator: { onLine: online },
    addEventListener: function (type, fn) {
      (windowListeners[type] || (windowListeners[type] = [])).push(fn);
    },
    removeEventListener: function (type, fn) {
      var list = windowListeners[type] || [];
      var index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    getActiveArticle: function () { return activeArticle; },
  };

  var documentObject = {
    getElementById: function (id) {
      return id === "docs-review-status" ? statusHost : null;
    },
  };

  var sandbox = {
    window: windowObject,
    document: documentObject,
    console: console,
    Date: Date,
    Promise: Promise,
    JSON: JSON,
    navigator: windowObject.navigator,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    fetch: function (url, init) {
      var request = {
        url: String(url),
        method: (init && init.method) || "GET",
        body: init && init.body ? JSON.parse(init.body) : null,
      };
      requests.push(request);
      return Promise.resolve().then(function () { return route(request); });
    },
  };
  windowObject.window = windowObject;
  // The shipped modules call `getActiveArticle` as a global (not off `window`).
  sandbox.getActiveArticle = function () { return activeArticle; };
  sandbox.globalThis = sandbox;

  var context = vm.createContext(sandbox);
  MODULES.forEach(function (relPath) {
    vm.runInContext(readFile(relPath), context, { filename: relPath });
  });

  return {
    window: windowObject,
    sandbox: sandbox,
    store: store,
    statusHost: statusHost,
    requests: requests,
    listeners: windowListeners,
    Collab: windowObject.DocsCollab,
    Review: windowObject.DocsReview,
    Offline: windowObject.DocsOffline,
    setOnline: function (value) { windowObject.navigator.onLine = value; },
  };
}

// Route helper: answers only the replay endpoint with `response`.
function replayRoute(response) {
  return function (request) {
    if (request.url.indexOf("/review/replay") >= 0) return response;
    return makeResponse(404, { error: "not found" });
  };
}

function queueKey(fx, docId) {
  return "docs2425:" + (docId || "doc-1") + ":offline-review";
}

test("(a) a decision taken offline is queued instead of lost", function () {
  var fx = fixture({
    online: false,
    route: function () { return Promise.reject(new TypeError("Failed to fetch")); },
  });
  fx.Review.serverStatus = "draft";
  fx.Review.serverVersion = 3;
  return fx.Review.transitionTo("approved", "looks good to me").then(function (ok) {
    assertEqual(ok, true, "the queued decision is accepted locally");
    var queued = JSON.parse(fx.store[queueKey(fx)] || "[]");
    assertEqual(queued.length, 2, "both steps of the decision are queued");
    assertEqual(queued[0].to, "in_review", "first queued step is submit-for-review");
    assertEqual(queued[1].to, "approved", "second queued step is the approval");
    assertEqual(queued[1].comment, "looks good to me", "the reviewer's note travels with it");
    assertEqual(fx.Review.serverStatus, "draft", "the local status is not faked forward");
    assertEqual(fx.Review.state.signOff, "pending",
      "the optimistic sign-off is reverted while the decision is only queued");
    assertEqual(fx.statusHost.textContent, "Review saved offline — it will sync when the connection returns",
      "the editor says the decision is queued");
  });
});

test("(b) reconnect replays the queue through the merge endpoint", function () {
  var fx = fixture({
    route: replayRoute(makeResponse(200, {
      applied: true,
      code: "applied",
      status: "approved",
      version: 6,
      reviewer: "ana",
      comment: "ship it",
      allowed_next: [],
    })),
  });
  fx.Review.serverStatus = "in_review";
  fx.Review.serverVersion = 5;
  assertEqual(fx.Offline.enqueue("doc-1", "approved", "looks good to me"), true, "intent queued");
  return fx.Offline.replay("doc-1").then(function (result) {
    assertEqual(result.applied, 1, "one decision replayed");
    assertEqual(result.refused, 0, "nothing refused");
    assertEqual(result.remaining, 0, "the queue drained");
    assertEqual(JSON.parse(fx.store[queueKey(fx)] || "[]").length, 0, "localStorage queue is empty");
    assertEqual(fx.Review.serverStatus, "approved", "the server answer is adopted");
    assertEqual(fx.Review.serverVersion, 6, "the server version is adopted");

    var replay = fx.requests.filter(function (request) {
      return request.url.indexOf("/review/replay") >= 0;
    })[0];
    assert(replay, "the replay endpoint was called");
    assertEqual(replay.method, "POST", "replay is a POST");
    assertEqual(replay.url, "/api/docs/doc-1/review/replay", "per-document URL");
    assertEqual(Object.keys(replay.body).sort().join(","), "comment,to",
      "no stale from/base_version is sent: the server rebases");
    assertEqual(replay.body.to, "approved", "the queued target is sent");
    assertEqual(replay.body.comment, "looks good to me", "the note is sent");
  });
});

test("(c) a conflicting remote status is reported, never overwritten", function () {
  var fx = fixture({
    route: replayRoute(makeResponse(200, {
      applied: false,
      code: "illegal_transition",
      status: "signed_off",
      version: 9,
      reviewer: "owner",
      comment: "signed",
      allowed_next: ["in_review"],
    })),
  });
  fx.Review.serverStatus = "approved";
  fx.Review.serverVersion = 7;
  fx.Offline.enqueue("doc-1", "changes_requested", "please fix the table");
  return fx.Offline.replay("doc-1").then(function (result) {
    assertEqual(result.applied, 0, "nothing was applied");
    assertEqual(result.refused, 1, "the conflict is reported");
    assertEqual(result.code, "illegal_transition", "the server's code is surfaced");
    assertEqual(result.remaining, 1, "the intent stays queued for the owner");
    assertEqual(JSON.parse(fx.store[queueKey(fx)])[0].to, "changes_requested", "queue keeps the decision");
    assertEqual(fx.Review.serverStatus, "approved", "the local status is not overwritten");
    assertEqual(fx.Review.serverVersion, 7, "the local version is not overwritten");
    assertEqual(fx.Offline.message(result),
      "Your offline review could not be applied: the document moved to another status",
      "the editor explains the refusal");
  });
});

test("(c2) a refused intent is retried first on the next reconnect", function () {
  var answers = [
    makeResponse(200, { applied: false, code: "illegal_transition", status: "signed_off", version: 9 }),
    makeResponse(200, { applied: true, code: "applied", status: "in_review", version: 10 }),
  ];
  var calls = 0;
  var fx = fixture({
    route: function (request) {
      if (request.url.indexOf("/review/replay") < 0) return makeResponse(404, {});
      var answer = answers[Math.min(calls, answers.length - 1)];
      calls += 1;
      return answer;
    },
  });
  fx.Offline.enqueue("doc-1", "approved", "");
  fx.Offline.enqueue("doc-1", "in_review", "");
  // Only one entry per target status: the second enqueue replaced nothing but
  // appended, so the queue holds both intents in order.
  assertEqual(fx.Offline.count("doc-1"), 2, "two intents queued");
  return fx.Offline.replay("doc-1").then(function (first) {
    assertEqual(first.refused, 1, "first intent refused");
    assertEqual(first.remaining, 2, "nothing dequeued on refusal");
    return fx.Offline.replay("doc-1").then(function (second) {
      assertEqual(second.applied, 2, "the retry applies both queued intents in order");
      assertEqual(second.remaining, 0, "both intents settled");
    });
  });
});

test("(d) only a transport/5xx failure is queued — a 4xx stays a refusal", function () {
  var server = fixture({
    route: function () { return makeResponse(500, { error: "gateway" }); },
  });
  server.Review.serverStatus = "draft";
  server.Review.serverVersion = 2;
  return server.Review.transitionTo("in_review", "").then(function (ok) {
    assertEqual(ok, true, "a 5xx is treated as retryable");
    assertEqual(server.Offline.count("doc-1"), 1, "the decision is queued");

    var client = fixture({
      route: function () { return makeResponse(400, { error: "invalid transition", code: "invalid_transition" }); },
    });
    client.Review.serverStatus = "draft";
    client.Review.serverVersion = 2;
    return client.Review.transitionTo("in_review", "").then(function (refused) {
      assertEqual(refused, false, "a 400 is the server's verdict");
      assertEqual(client.Offline.count("doc-1"), 0, "nothing is queued for a refusal");
      assertEqual(client.statusHost.textContent,
        "That review change is not allowed from the current status",
        "the editor shows the refusal");
    });
  });
});

test("(e) the queue survives a document switch and is keyed per document", function () {
  var fx = fixture({ online: false, route: function () { return Promise.reject(new TypeError("offline")); } });
  fx.Offline.enqueue("doc-1", "approved", "one");
  fx.Offline.enqueue("doc-2", "approved", "two");
  assertEqual(fx.Offline.count("doc-1"), 1, "doc-1 has its own queue");
  assertEqual(fx.Offline.count("doc-2"), 1, "doc-2 has its own queue");
  assertEqual(fx.Offline.pending("doc-1")[0].comment, "one", "notes stay with their document");
  fx.Offline.clear("doc-1");
  assertEqual(fx.Offline.count("doc-1"), 0, "clearing one document leaves the other alone");
  assertEqual(fx.Offline.count("doc-2"), 1, "doc-2 queue untouched");
});

test("STATIC: the shipped page loads the offline module and the review module uses it", function () {
  var page = readFile("docs/docs.html");
  var reviewAt = page.indexOf("/suite/docs/modules/49_review_state.js");
  var offlineAt = page.indexOf("/suite/docs/modules/49b_collab_offline.js");
  assert(reviewAt > 0, "49_review_state.js is loaded by docs.html");
  assert(offlineAt > reviewAt, "49b loads after the review state it reports into");

  var review = readFile("docs/modules/49_review_state.js");
  assert(review.indexOf("DocsOffline.enqueue") >= 0, "an offline failure enqueues the decision");
  assert(review.indexOf("replayOffline") >= 0, "the review panel can replay its queue");
  assert(review.indexOf("fetch(") < 0, "49 still never calls fetch directly");

  var api = readFile("docs/modules/48_collab_sync.js");
  assert(api.indexOf("review/replay") >= 0, "the collab API exposes the merge endpoint");

  var offline = readFile("docs/modules/49b_collab_offline.js");
  assert(offline.indexOf("fetch(") < 0, "the queue module goes through the collab API");
  assert(offline.indexOf("base_version:") < 0, "replay never sends a stale base_version");
});

function report() {
  console.log("\n" + "=".repeat(64));
  console.log("DOCS OFFLINE REVIEW QUEUE (#3210)");
  console.log("=".repeat(64));
  RESULTS.forEach(function (result) {
    console.log("[" + result.status + "] " + result.name + (result.error ? " -- " + result.error : ""));
  });
  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL > 0 ? 1 : 0;
}

(function run() {
  var chain = Promise.resolve();
  tests.forEach(function (entry) {
    chain = chain.then(function () {
      return Promise.resolve()
        .then(entry.fn)
        .then(function () {
          PASS += 1;
          RESULTS.push({ name: entry.name, status: "PASS" });
        }, function (error) {
          FAIL += 1;
          RESULTS.push({ name: entry.name, status: "FAIL", error: error && error.message });
        });
    });
  });
  return chain.then(report);
})();
