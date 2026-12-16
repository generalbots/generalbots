#!/usr/bin/env node
"use strict";

/*
 * #3774 — a delayed view for the first of three decks retargeted the active
 * editor and renamed the deck.
 *
 * Offline regression:
 *   1. A -> B -> C, with C's view and filmstrip released first and B's then A's
 *      released late in reverse order. The late fragments must be cancelled
 *      before the swap; C keeps its title, canvas, rail, rename target and
 *      collaboration binding, with no flash from B or A.
 *   2. A -> B -> A proves generations separate even when the deck ids match.
 *   3. A failed latest load and a closed owning window cannot retarget edits.
 *   4. A metadata-card fallback is a tracked user selection; an arbitrary
 *      untracked fragment is not.
 *   5. htmx 1.9.10 queue:last on a shared source: A -> B -> C with the view and
 *      the filmstrip delayed. Each open must still issue its view request, the
 *      thumbnail queue must not replace it, and only C paints.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3774_slides_open_generation.js
 */

const assert = require("assert");
const fixture = require("./support/slides_open_fixture");

const boot = fixture.boot;
const flush = fixture.flush;
const makeView = fixture.makeView;
const showTitle = fixture.showTitle;
const renameTarget = fixture.renameTarget;
const shownDeck = fixture.shownDeck;
const railDeck = fixture.railDeck;
const thumbCount = fixture.thumbCount;
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

async function reversed_three_deck_delivery_keeps_c() {
  var decks = {
    A: { name: "QA Deck A", slides: 2 },
    B: { name: "QA Deck B", slides: 3 },
    C: { name: "QA Deck C", slides: 4 }
  };
  var app = boot(decks);
  app.sandbox.loadDeckById("A");
  await flush();
  app.sandbox.loadDeckById("B");
  await flush();
  app.sandbox.loadDeckById("C");
  await flush();

  // C is the newest open and lands first.
  check(app.release("presentation-view", "C"), "C's canvas swaps");
  check(app.release("slide-thumbnails", "C"), "C's filmstrip swaps");
  var canvas = app.dom.content.querySelector(".sl-view");
  var baselineCollab = app.collab.length;
  check(showTitle(app) === "QA Deck C", "C's title is bound before the late fragments");
  check(shownDeck(app) === "C", "C is the active canvas");
  check(railDeck(app) === "C" && thumbCount(app) === 4, "C's filmstrip is active");
  check(renameTarget(app).indexOf('"id":"C"') !== -1, "rename targets C");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "C", "saves and collaboration target C");

  // Responses arrive in reverse order: C, B, A. B and A are older opens.
  check(app.release("presentation-view", "B") === false, "B's late view is cancelled");
  check(app.release("slide-thumbnails", "B") === false, "B's late rail is cancelled");
  check(app.release("presentation-view", "A") === false, "A's late view is cancelled");
  check(app.release("slide-thumbnails", "A") === false, "A's late rail is cancelled");

  check(app.dom.content.querySelector(".sl-view") === canvas,
    "a stale response causes no canvas flash");
  check(showTitle(app) === "QA Deck C", "a stale response cannot rename the deck");
  check(shownDeck(app) === "C", "a stale response cannot become the canvas");
  check(railDeck(app) === "C" && thumbCount(app) === 4, "a stale response cannot replace C's rail");
  check(renameTarget(app).indexOf('"id":"C"') !== -1, "the rename target stays on C");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "C", "the collaboration binding stays on C");
  check(app.collab.length === baselineCollab, "a stale response does not rebind collaboration");
  check(app.sandbox.__gbSlidesOpenState.deckId === "C", "the accepted deck is still C");
}

async function rapid_three_deck_dispatch_keeps_the_view_and_filmstrip_queues_apart() {
  var decks = {
    A: { name: "QA Deck A", slides: 2 },
    B: { name: "QA Deck B", slides: 3 },
    C: { name: "QA Deck C", slides: 4 }
  };
  var app = boot(decks, { queueDispatch: true });
  app.sandbox.loadDeckById("A");
  await flush();
  app.sandbox.loadDeckById("B");
  await flush();
  app.sandbox.loadDeckById("C");
  await flush();

  function requestsFor(list, kind, id) {
    return list.filter(function (request) {
      return request.url.indexOf("fragments/" + kind) !== -1 &&
        request.url.indexOf("id=" + encodeURIComponent(id)) !== -1;
    });
  }
  var queued = Array.from(app.queued.values());
  check(requestsFor(app.calls, "presentation-view", "A").length === 1,
    "A's view reaches htmx first");
  check(requestsFor(app.calls, "presentation-view", "C").length === 0,
    "C's view waits while A's view is still in flight");
  check(requestsFor(queued, "presentation-view", "C").length === 1,
    "C's view request is queued for the canvas, not replaced by its thumbnail");
  check(requestsFor(queued, "slide-thumbnails", "C").length === 1,
    "C's filmstrip is queued on the sidebar source");
  check(requestsFor(app.calls, "slide-thumbnails", "A").length === 1,
    "A's filmstrip has its own source and is not queued behind the view");
  check(requestsFor(queued, "presentation-view", "B").length === 0 &&
    requestsFor(queued, "slide-thumbnails", "B").length === 0,
    "B is superseded by the newest open in both queues");

  check(app.release("presentation-view", "A") === false,
    "A's late view is dropped before the swap");
  check(requestsFor(app.calls, "presentation-view", "C").length === 1,
    "C's view is finally issued after A's view settles");
  var cView = requestsFor(app.calls, "presentation-view", "C")[0];
  check(cView.source.id === "slides-content", "the view request is queued on the canvas");
  check(app.release("presentation-view", "C"), "C's view swaps");
  check(shownDeck(app) === "C", "the canvas paints C");
  check(showTitle(app) === "QA Deck C", "C's title is bound");

  check(app.release("slide-thumbnails", "A") === false,
    "A's late filmstrip is dropped");
  var cThumb = requestsFor(app.calls, "slide-thumbnails", "C")[0];
  check(cThumb.source.id === "sidebar-thumbs", "the filmstrip request is queued on the rail");
  check(app.release("slide-thumbnails", "C"), "C's filmstrip swaps");
  check(railDeck(app) === "C" && thumbCount(app) === 4, "the filmstrip shows C");
  check(requestsFor(app.calls, "presentation-view", "B").length === 0 &&
    requestsFor(app.calls, "slide-thumbnails", "B").length === 0,
    "B never reaches the server");
  check(app.sandbox.__gbSlidesOpenState.deckId === "C", "only C is accepted");
}

async function same_deck_id_second_open_still_guards_generations() {
  var decks = {
    A: { name: "QA Deck A stale", slides: 2 },
    B: { name: "QA Deck B", slides: 3 }
  };
  var app = boot(decks);
  app.sandbox.loadDeckById("A");
  await flush();
  var firstA = app.sandbox.__gbSlidesOpenState.generation;
  app.sandbox.loadDeckById("B");
  await flush();
  var firstB = app.sandbox.__gbSlidesOpenState.generation;

  decks.A = { name: "QA Deck A latest", slides: 2 };
  app.sandbox.loadDeckById("A");
  await flush();
  var secondA = app.sandbox.__gbSlidesOpenState.generation;
  check(secondA > firstA && secondA > firstB, "the reopened A owns a newer generation");
  check(app.release("presentation-view", "A", secondA), "the current A view lands");
  check(app.release("slide-thumbnails", "A", secondA), "the current A rail lands");
  var canvas = app.dom.content.querySelector(".sl-view");
  check(showTitle(app) === "QA Deck A latest", "the latest A title is bound");

  // B's response and the first A response are older generations but the same
  // deck ids exist in the accepted state. Neither may swap or retarget.
  check(app.release("presentation-view", "B", firstB) === false, "the old B view is cancelled");
  check(app.release("slide-thumbnails", "B", firstB) === false, "the old B rail is cancelled");
  check(app.release("presentation-view", "A", firstA) === false,
    "the old A view is cancelled although its deck id matches");
  check(app.release("slide-thumbnails", "A", firstA) === false,
    "the old A rail is cancelled although its deck id matches");

  check(app.dom.content.querySelector(".sl-view") === canvas,
    "the same-id stale response causes no flash");
  check(showTitle(app) === "QA Deck A latest", "the same-id stale response cannot rename the deck");
  check(renameTarget(app).indexOf('"id":"A"') !== -1, "rename still targets the reopened A");
  check(shownDeck(app) === "A" && railDeck(app) === "A",
    "canvas and rail remain on the reopened A");
}

async function failed_latest_load_keeps_the_edited_deck() {
  var decks = {
    A: { name: "QA Deck A", slides: 2 },
    B: { name: "QA Deck B", slides: 3 }
  };
  var app = boot(decks);
  app.sandbox.loadDeckById("A");
  await flush();
  app.release("presentation-view", "A");
  app.release("slide-thumbnails", "A");
  var canvas = app.dom.content.querySelector(".sl-view");

  var originalFetch = app.sandbox.fetch;
  app.sandbox.fetch = function (url) {
    if (String(url).indexOf("/api/slides/B") !== -1) {
      return Promise.resolve({
        ok: false,
        status: 500,
        json: function () {
          return Promise.resolve({ error: "temporary", retryable: true });
        }
      });
    }
    return originalFetch(url);
  };
  app.sandbox.loadDeckById("B");
  await flush();
  await flush();

  check(app.sandbox.__gbSlidesOpenState.deckId === "A",
    "a failed latest load leaves A accepted");
  check(showTitle(app) === "QA Deck A", "a failed latest load keeps A's title");
  check(app.dom.content.querySelector(".sl-view") === canvas,
    "a failed latest load keeps A's canvas");
  check(renameTarget(app).indexOf('"id":"A"') !== -1, "a failed latest load keeps A's rename target");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "A",
    "a failed latest load keeps saves and collaboration on A");
  check(String(app.dom.status.textContent).indexOf("Could not read") !== -1,
    "the failed latest load reports a retryable status");
}

async function closed_owner_window_ignores_the_read() {
  var decks = { A: { name: "QA Deck A", slides: 2 } };
  var app = boot(decks);
  app.dom.content.appendChild(makeView("blank-deck", "Untitled Presentation", 1));
  app.sandbox.loadDeckById("A");
  app.dom.host.isConnected = false;
  await flush();
  await flush();

  check(app.pending.length === 0, "a closed owner window requests no canvas or rail");
  check(app.sandbox.__SLIDES_PRESENTATION_ID === "blank-deck",
    "a closed owner window does not retarget saves");
  check(showTitle(app) === "Untitled Presentation",
    "a closed owner window does not rename the deck");
  check(app.sandbox.__gbSlidesOpenState.deckId === "", "no deck is accepted after the window closes");
}

async function fallback_is_tagged_but_arbitrary_fragments_are_not() {
  var decks = {
    A: { name: "QA Deck A", slides: 2 },
    C: { name: "QA Deck C", slides: 4 }
  };
  var app = boot(decks);
  app.sandbox.loadDeckById("C");
  await flush();
  app.release("presentation-view", "C");
  app.release("slide-thumbnails", "C");

  // An untracked fragment cannot become a new selection.
  var generation = app.sandbox.__gbSlidesOpenState.generation;
  app.dom.content.clear();
  app.dom.content.appendChild(makeView("A", "QA Deck A", 2));
  app.dom.document.dispatch("htmx:afterSwap", {
    detail: { target: app.dom.content },
    target: app.dom.content
  });
  check(app.sandbox.__gbSlidesOpenState.generation === generation,
    "an untracked fragment does not create a generation");
  check(app.sandbox.__gbSlidesOpenState.deckId === "C",
    "an untracked fragment cannot become the accepted deck");
  check(showTitle(app) === "QA Deck C", "an untracked fragment cannot rename the deck");
  check(renameTarget(app).indexOf('"id":"C"') !== -1,
    "an untracked fragment cannot retarget the rename");
  app.release("presentation-view", "C", generation);
  app.release("slide-thumbnails", "C", generation);

  // The metadata-card fallback is an explicit user selection: its request is
  // tagged with a fresh generation and adopts the deck it rendered.
  var requestConfig = {
    path: "/suite/slides/fragments/view",
    headers: {},
    parameters: { id: "A", action: "load" }
  };
  app.dom.document.dispatch("htmx:configRequest", { detail: requestConfig });
  check(requestConfig.gbSlidesOpenGeneration > generation,
    "the fallback card starts a new open generation");
  var detail = { target: app.dom.content, requestConfig: requestConfig, shouldSwap: true };
  app.dom.document.dispatch("htmx:beforeSwap", { detail: detail, target: app.dom.content });
  check(detail.shouldSwap === true, "the fallback card swap is current");
  app.dom.content.clear();
  app.dom.content.appendChild(makeView("A", "QA Deck A", 2));
  app.dom.document.dispatch("htmx:afterSwap", {
    detail: { target: app.dom.content },
    target: app.dom.content
  });
  check(app.sandbox.__gbSlidesOpenState.deckId === "A",
    "the tagged fallback becomes a user selection");
  check(showTitle(app) === "QA Deck A", "the tagged fallback binds the rendered title");
  check(renameTarget(app).indexOf('"id":"A"') !== -1,
    "the tagged fallback retargets the rename");
}

(async function run() {
  await reversed_three_deck_delivery_keeps_c();
  await rapid_three_deck_dispatch_keeps_the_view_and_filmstrip_queues_apart();
  await same_deck_id_second_open_still_guards_generations();
  await failed_latest_load_keeps_the_edited_deck();
  await closed_owner_window_ignores_the_read();
  await fallback_is_tagged_but_arbitrary_fragments_are_not();
  console.log("PASS issue_3774_slides_open_generation (" + passed + " checks)");
})().catch(function (error) {
  console.error("FAIL issue_3774_slides_open_generation");
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});