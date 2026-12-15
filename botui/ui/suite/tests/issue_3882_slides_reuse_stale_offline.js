#!/usr/bin/env node
"use strict";

/*
 * #3882 — a Reuse-from-deck load outlived the category that started it. The
 * async reply wrote the shared status (and re-rendered the grid) even after
 * the user switched to Text, so a deck 404 surfaced as "Insert failed" inside
 * a tab that never asked for a deck.
 *
 * The shipped insert modules run in the offline harness; transport is stubbed
 * so a reply can be delivered after the switch. The contract pinned here:
 *   1. Reuse on A, switch to B, deliver A's failure → B is untouched and the
 *      failure waits on A with a retry;
 *   2. a reply for a closed hub is ignored;
 *   3. a delayed success does not repaint B and is shown on A;
 *   4. retry loads again and an empty deck is reported as empty, not
 *      unavailable.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3882_slides_reuse_stale_offline.js
 */

var h = require("./webtest-slides-insert/00_harness");
var asyncTest = h.asyncTest;
var test = h.test;
var assert = h.assert;
var env = h.env;
var hub = env.hub;
var vm = require("vm");

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function deferred() {
  var resolve;
  var reject;
  var promise = new Promise(function (done, fail) {
    resolve = done;
    reject = fail;
  });
  return { promise: promise, resolve: resolve, reject: reject };
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function itemIds(cards) {
  return cards.map(function (card) { return card.dataset.itemId; }).join(",");
}

function deckLoads() {
  return env.fetchCalls.filter(function (call) {
    return call.url.indexOf("/api/slides/load") === 0;
  });
}

function holdDeck() {
  var pending = null;
  env.setFetchHandler(function (url) {
    if (url.indexOf("/api/slides/load") === 0) {
      pending = deferred();
      return pending.promise;
    }
    return Promise.resolve(okResponse());
  });
  return function () { return pending; };
}

test("[#3882] the no-provider fallback interpolates the deck error", function () {
  var context = vm.createContext({ window: {}, console: { log: function () {} } });
  vm.runInContext(h.readSuite("slides/modules/10_insert_catalog.js"), context,
    { filename: "10_insert_catalog.js" });
  var plain = vm.runInContext(
    'siT("slides-insert-reuse-failed", "Deck unavailable: {error}", { error: "HTTP 404" })', context);
  assert(plain === "Deck unavailable: HTTP 404", "fallback leaked a token: " + plain);
  vm.runInContext('window.gbT = function () { return "Deck unavailable: { $error }"; };', context);
  var fluent = vm.runInContext(
    'siT("slides-insert-reuse-failed", "Deck unavailable: {error}", { error: "HTTP 404" })', context);
  assert(fluent === "Deck unavailable: HTTP 404", "Fluent token was not filled: " + fluent);
});

test("[#3882] the reuse module ships after the dialog module", function () {
  var html = h.readSuite("slides/slides.html");
  assert(html.indexOf("11a_insert_reuse.js") > html.indexOf("11_insert_dialog.js"),
    "the reuse module is not loaded after the dialog");
  assert(html.indexOf("11a_insert_reuse.js") < html.indexOf("11b_insert_fields.js"),
    "the reuse module is not loaded before the fields module");
});

asyncTest("[#3882] a delayed Reuse failure stays in the Reuse tab", function () {
  env.reset();
  var pending = holdDeck();
  hub.open();
  hub.setCategory("reuse");
  assert(pending(), "Reuse did not request the deck");
  assert(h.text(hub.status) === "<slides-insert-reuse-loading>",
    "Reuse did not announce the load: " + h.text(hub.status));

  hub.setCategory("text");
  var textCards = itemIds(hub.cards());
  assert(textCards.indexOf("text-body") >= 0, "Text did not render its items");
  assert(h.text(hub.status) === "<slides-insert-status-ready>",
    "Text inherited the Reuse status: " + h.text(hub.status));

  pending().reject(new Error("HTTP 404"));
  return flush().then(function () {
    assert(h.text(hub.status) === "<slides-insert-status-ready>",
      "a late Reuse failure wrote the Text status: " + h.text(hub.status));
    assert(itemIds(hub.cards()) === textCards, "a late Reuse failure re-rendered the Text grid");
    assert(hub.reuseStatus === "error" && hub.reuseError === "HTTP 404",
      "Reuse did not retain its failure: " + hub.reuseStatus + " / " + hub.reuseError);

    hub.setCategory("reuse");
    assert(h.text(hub.status) === "<slides-insert-reuse-failed>",
      "Reuse lost its failure message: " + h.text(hub.status));
    assert(hub.grid.querySelector(".sl-insert-retry") !== null,
      "Reuse failure has no retry");
  }).then(function () { hub.close(); });
});

asyncTest("[#3882] a reply for a closed hub is ignored", function () {
  env.reset();
  var pending = holdDeck();
  hub.open();
  hub.setCategory("reuse");
  hub.close();
  hub.open();
  var recentCards = itemIds(hub.cards());

  pending().reject(new Error("HTTP 404"));
  return flush().then(function () {
    assert(hub.reuseStatus === "idle", "a stale reply changed the new hub: " + hub.reuseStatus);
    assert(hub.reuseError === "", "a stale reply stored an error");
    assert(h.text(hub.status) === "<slides-insert-status-ready>",
      "a stale reply wrote the new status: " + h.text(hub.status));
    assert(itemIds(hub.cards()) === recentCards, "a stale reply re-rendered the new grid");
  }).then(function () { hub.close(); });
});

asyncTest("[#3882] a delayed Reuse success does not repaint another tab", function () {
  env.reset();
  var pending = holdDeck();
  hub.open();
  hub.setCategory("reuse");
  hub.setCategory("media");
  var mediaCards = itemIds(hub.cards());
  assert(mediaCards.indexOf("media-image") >= 0, "Media did not render its items");

  pending().resolve(okResponse({
    slides: [{ elements: [{ element_type: "text", content: { text: "<body>" } }] }],
  }));
  return flush().then(function () {
    assert(h.text(hub.status) === "<slides-insert-status-ready>",
      "a late Reuse success wrote the Media status: " + h.text(hub.status));
    assert(itemIds(hub.cards()) === mediaCards, "a late Reuse success re-rendered Media");
    assert(hub.reuseStatus === "ready" && hub.reuseItems.length === 1,
      "Reuse did not adopt the deck: " + hub.reuseStatus);

    hub.setCategory("reuse");
    assert(itemIds(hub.cards()) === "reuse-0-0",
      "Reuse did not render its items: " + itemIds(hub.cards()));
    assert(h.text(hub.status) === "<slides-insert-status-ready>",
      "Reuse did not resume its ready status: " + h.text(hub.status));
  }).then(function () { hub.close(); });
});

asyncTest("[#3882] Reuse recovery retries and an empty deck is not unavailable", function () {
  env.reset();
  var pending = null;
  env.setFetchHandler(function (url) {
    if (url.indexOf("/api/slides/load") === 0) {
      if (!pending) {
        pending = deferred();
        return pending.promise;
      }
      return Promise.resolve(okResponse({ slides: [] }));
    }
    return Promise.resolve(okResponse());
  });
  hub.open();
  hub.setCategory("reuse");
  pending.reject(new Error("HTTP 503"));
  return flush().then(function () {
    assert(hub.reuseStatus === "error", "the deck failure was not stored: " + hub.reuseStatus);
    assert(h.text(hub.status) === "<slides-insert-reuse-failed>",
      "the failure is not Reuse-specific: " + h.text(hub.status));
    var retry = hub.grid.querySelector(".sl-insert-retry");
    assert(retry, "the deck failure offered no retry");
    h.fire(retry, "click", {});
    return flush();
  }).then(function () {
    assert(deckLoads().length === 2, "retry did not reload the deck: " + deckLoads().length);
    assert(hub.reuseStatus === "empty", "an empty deck is not reported as empty: " + hub.reuseStatus);
    assert(h.text(hub.status) === "<slides-insert-reuse-empty>",
      "the empty status is wrong: " + h.text(hub.status));
    assert(hub.grid.querySelector(".sl-insert-retry") === null,
      "an empty deck offered retry");
  }).then(function () { hub.close(); });
});

h.finish();
