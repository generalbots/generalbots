"use strict";
/*
 * #3603 — delivered / seen / acted notification regression harness.
 * Run: node botui/ui/suite/tests/3603_notification_states_test.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var NEW_KEYS = [
  "notifications-clear-read",
  "notifications-clear-item",
  "notifications-state-delivered",
  "notifications-state-seen",
  "notifications-state-acted",
  "notifications-mark-unread",
];

test("all ten locale catalogs carry the #3603 notification state keys", function () {
  LOCALES.forEach(function (locale) {
    var text = fs.readFileSync(
      path.resolve(__dirname, "../../../../botlib/locales", locale, "ui-shell.ftl"), "utf8");
    NEW_KEYS.forEach(function (key) {
      assert(new RegExp("^" + key + "\\s*=", "m").test(text), locale + " " + key);
    });
  });
});

function memoryStorage() {
  var data = {};
  return {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
    dump: function () { return data; },
  };
}

function syncHarness(items) {
  var sandbox = makeSandbox(makeDocument());
  var raw = sandbox.raw;
  raw.localStorage = memoryStorage();
  raw.document.hidden = false;
  var calls = [];
  var shown = [];
  var feed = [];
  raw.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({
      ok: true,
      json: function () {
        return Promise.resolve({ unread: items.filter(function (i) { return i.state === "delivered"; }).length, items: items });
      },
    });
  };
  raw.GBToasts = {
    show: function (title, body, kind, options) { shown.push({ title: title, body: body, options: options }); },
    setFeed: function (feedItems, actions, unread) { feed.push({ items: feedItems, actions: actions, unread: unread }); },
    setUnread: function (count) { raw._unread = count; },
    applyServerState: function (ids, state) { raw._applied = { ids: ids, state: state }; },
    removeServerItems: function (ids) { raw._removed = ids; },
    clearReadServerItems: function () { raw._clearedRead = true; },
  };
  load("js/gb-notifications-sync.js", sandbox);
  return { sandbox: sandbox, raw: raw, calls: calls, shown: shown, feed: feed };
}

test("a delivered row is toasted once and never auto-marked read", function () {
  var item = {
    id: "11111111-1111-1111-1111-111111111111", key: "share:docs:42",
    kind: "share", state: "delivered", seen: false, acted: false,
    title: "Shared with you", body: "alice shared a document", deep_app: "docs", deep_params: { id: "42" },
  };
  var harness = syncHarness([item]);
  return harness.raw.GBNotificationsSync.poll().then(function () {
    return harness.raw.GBNotificationsSync.poll();
  }).then(function () {
    assert(harness.shown.length === 1, "toast shown once");
    assert(harness.shown[0].options.ephemeral === true, "server toast is ephemeral");
    assert(harness.shown[0].options.serverId === item.id, "toast carries the row id");
    var posts = harness.calls.filter(function (call) { return call.options.method === "POST"; });
    assert(posts.length === 0, "showing a toast does not POST a read acknowledgement");
    assert(harness.feed.length === 2, "every poll hands the feed to the center");
    assert(harness.raw.localStorage.dump()["gb-notifications-delivered"], "delivery dedupe persisted");
  });
});

test("mark read, unread and acted call the explicit routes", function () {
  var item = {
    id: "22222222-2222-2222-2222-222222222222", key: "share:docs:7",
    kind: "share", state: "delivered", seen: false, acted: false, title: "Shared", body: "x",
  };
  var harness = syncHarness([item]);
  var sync = harness.raw.GBNotificationsSync;
  return sync.poll().then(function () {
    return sync.markRead(item.id);
  }).then(function () {
    var read = harness.calls.filter(function (call) { return /\/api\/notifications\/read$/.test(call.url); });
    assert(read.length === 1, "mark read POSTed once");
    assert(JSON.parse(read[0].options.body).ids[0] === item.id, "read body names the row");
    assert(harness.raw._applied.state === "seen", "row optimistically seen");
    return sync.markUnread(item.id);
  }).then(function () {
    var unread = harness.calls.filter(function (call) { return /\/api\/notifications\/unread$/.test(call.url); });
    assert(unread.length === 1, "mark unread POSTed once");
    assert(harness.raw._applied.state === "delivered", "row optimistically delivered");
    return sync.markActed(item.id);
  }).then(function () {
    var acted = harness.calls.filter(function (call) { return /\/api\/notifications\/acted$/.test(call.url); });
    assert(acted.length === 1, "mark acted POSTed once");
    assert(harness.raw._applied.state === "acted", "row optimistically acted");
  });
});

function toastHarness() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-notification-center.js", sandbox);
  load("js/gb-toasts.js", sandbox);
  return { doc: doc, sandbox: sandbox, toasts: sandbox.raw.GBToasts };
}

function feedItem(id, state, extra) {
  var item = {
    id: id, key: "share:docs:" + id, kind: "share", title: "Shared " + id,
    body: "body " + id, state: state, seen: state !== "delivered", acted: state === "acted",
    deep_app: "docs", deep_params: { id: id }, delivered_at: "2026-12-13T10:00:00Z",
  };
  Object.keys(extra || {}).forEach(function (key) { item[key] = extra[key]; });
  return item;
}

test("the center shows a badge per state and only the allowed action", function () {
  var harness = toastHarness();
  harness.toasts.setFeed([
    feedItem("a", "delivered"),
    feedItem("b", "seen"),
    feedItem("c", "acted"),
  ], {}, 1);
  harness.toasts.toggleCenter();
  var center = harness.doc.getElementById("gb-notification-center");
  assert(center, "center opened");
  assert(/New/.test(center.innerHTML), "delivered badge");
  assert(/Seen/.test(center.innerHTML), "seen badge");
  assert(/Done/.test(center.innerHTML), "acted badge");
  assert(/Mark as read/.test(center.innerHTML), "mark read offered for delivered");
  assert(/Mark as unread/.test(center.innerHTML), "mark unread offered for seen");
  assert((center.innerHTML.match(/Clear read/g) || []).length === 1, "header clears read only");
  assert((center.innerHTML.match(/Mark as read/g) || []).length === 1, "acted rows do not repeat mark read");
});

test("a resolved row never offers its original action again", function () {
  var harness = toastHarness();
  harness.toasts.setFeed([feedItem("c", "acted")], {}, 0);
  harness.toasts.toggleCenter();
  var center = harness.doc.getElementById("gb-notification-center");
  assert(/Done/.test(center.innerHTML), "acted state visible");
  assert(!/Mark as read/.test(center.innerHTML), "no mark-read action on an acted row");
  assert(/Open/.test(center.innerHTML), "the item stays navigable");
  var feed = harness.toasts.serverFeed();
  assert(feed.length === 1 && feed[0].state === "acted", "feed keeps the acted state");
});

test("clearing read keeps unreviewed rows and re-buckets seen rows", function () {
  var harness = toastHarness();
  harness.toasts.setFeed([
    feedItem("a", "delivered"),
    feedItem("b", "seen"),
    feedItem("c", "acted"),
  ], {}, 1);
  harness.toasts.clearReadServerItems();
  var feed = harness.toasts.serverFeed();
  assert(feed.length === 1 && feed[0].id === "a", "only the unreviewed row remains");
});

test("grouping repeated activity renders one row with the latest state", function () {
  var harness = toastHarness();
  var older = feedItem("old", "seen", { key: "share:docs:same", delivered_at: "2026-12-13T09:00:00Z" });
  var newer = feedItem("new", "delivered", { key: "share:docs:same", delivered_at: "2026-12-13T11:00:00Z" });
  harness.toasts.setFeed([older, newer], {}, 1);
  var feed = harness.toasts.serverFeed();
  assert(feed.length === 1, "one row per item");
  assert(feed[0].id === "new", "latest change wins");
  assert(feed[0].state === "delivered", "latest state is shown");
});

h.finish();
