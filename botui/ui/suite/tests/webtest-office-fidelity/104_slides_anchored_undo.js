"use strict";
/*
 * #3210 — the slides undo is per deck and keyed by the element's stable anchor.
 *
 * Every assertion here runs the shipped modules (js/collab-undo.js,
 * js/collab-anchors.js, slides/modules/09_undo_anchors.js,
 * 09b_undo_payload.js and 09_undo.js) in a stubbed window: a canvas that holds
 * the elements of one slide, the two pieces of app state a deck or slide
 * switch changes (__SLIDES_PRESENTATION_ID, #slide-canvas dataset.slideId), and
 * a fetch that records the writes the transport would receive.
 *
 * The failure modes the issue names: an undo from another deck (or another
 * slide) re-applied onto a look-alike element, an element a peer deleted (step
 * silently consumed), and an element a peer re-styled (must keep their value).
 */

var h = require("./00_harness");

var SLIDES_ANCHORS = "botui/ui/suite/slides/modules/09_undo_anchors.js";
var SLIDES_UNDO = "botui/ui/suite/slides/modules/09_undo.js";
var SLIDES_PAYLOAD = "botui/ui/suite/slides/modules/09b_undo_payload.js";
var SLIDES_DELTA = "botui/ui/suite/slides/modules/13_delta.js";
var SLIDES_PLACE = "botui/ui/suite/slides/modules/13_insert_place.js";
var SLIDES_HTML = "botui/ui/suite/slides/slides.html";
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
// loadModules() resolves inside botui/ui/suite.
var MOD = [
  "js/collab-undo.js",
  "js/collab-anchors.js",
  "slides/modules/09_undo_anchors.js",
  "slides/modules/09b_undo_payload.js",
  "slides/modules/09_undo.js",
];

/** A thenable whose callbacks run synchronously, so the harness stays sync. */
function settled(value) {
  var handle = {
    then: function (cb) { if (typeof cb === "function") cb(value); return handle; },
    catch: function () { return handle; },
  };
  return handle;
}

function elementNode(id, style) {
  var node = {
    dataset: { id: id, type: "text" },
    style: {},
    outerHTML: '<div class="sl-element" data-id="' + id + '"></div>',
    offsetWidth: 120,
    offsetHeight: 80,
    textContent: "text",
    querySelector: function () { return null; },
    getAttribute: function () { return null; },
    remove: function () { /* the boot() fetch removes it from the live map */ },
  };
  Object.keys(style || {}).forEach(function (key) { node.style[key] = style[key]; });
  return node;
}

/** Boots the real modules against one slide and a recording transport. */
function boot(deckId, slide, nodes) {
  var state = { deck: deckId };
  var elements = {};
  var writes = [];
  var toasts = [];
  var stored = {};
  var timers = [];
  var canvas = { dataset: { slideId: String(slide || 0) } };

  function node(id, style) {
    var created = elementNode(id, style);
    created.remove = function () { delete elements[id]; };
    return created;
  }
  Object.keys(nodes || {}).forEach(function (id) { elements[id] = node(id, nodes[id]); });

  var sandbox = {
    console: console, Promise: Promise, JSON: JSON, Math: Math, Date: Date,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(stored, key) ? stored[key] : null; },
      setItem: function (key, value) { stored[key] = String(value); },
      removeItem: function (key) { delete stored[key]; },
    },
    CSS: { escape: function (value) { return String(value); } },
    gbLogError: function () {},
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
    GBCollab: { getUser: function () { return { id: "alice" }; } },
    GBToasts: {
      show: function (title, message, kind) { toasts.push({ title: title, message: message, kind: kind }); },
    },
    fetch: function (url, options) {
      var body = {};
      try { body = JSON.parse(options && options.body ? options.body : "{}"); } catch (error) { body = {}; }
      writes.push({ url: url, body: body });
      // A restore/delete really changes the slide the user sees.
      if (String(url).indexOf("/element/add") !== -1 && body.element_id) {
        elements[body.element_id] = node(body.element_id, { fontWeight: (body.style && body.style.font_weight) || "" });
      }
      if (String(url).indexOf("/element/delete") !== -1 && body.element_id) delete elements[body.element_id];
      return settled({ ok: true, status: 200 });
    },
    document: {
      readyState: "complete",
      getElementById: function (id) { return id === "slide-canvas" ? canvas : null; },
      querySelector: function (selector) {
        var match = /\[data-id="([^"]*)"\]/.exec(String(selector || ""));
        return match && elements[match[1]] ? elements[match[1]] : null;
      },
      createElement: function () { return node("tmp", {}); },
      addEventListener: function () {},
      body: { addEventListener: function () {} },
    },
    addEventListener: function () {},
  };
  sandbox.window = sandbox;
  sandbox.getSlidesPresentationId = function () { return state.deck; };
  sandbox.__SLIDES_PRESENTATION_ID = state.deck;
  h.loadModules(MOD, sandbox);

  return {
    box: sandbox,
    state: state,
    elements: elements,
    writes: writes,
    toasts: toasts,
    stored: stored,
    drain: function () { while (timers.length) timers.shift()(); },
    /** What opening another deck (or clicking a thumbnail) does. */
    show: function (deck, index, visible) {
      state.deck = deck;
      sandbox.__SLIDES_PRESENTATION_ID = deck;
      canvas.dataset.slideId = String(typeof index === "number" ? index : 0);
      if (visible) {
        Object.keys(elements).forEach(function (id) { delete elements[id]; });
        Object.keys(visible).forEach(function (id) { elements[id] = node(id, visible[id]); });
      }
    },
  };
}

/** The style edit the toolbar performs: apply locally, then record the pair. */
function styleEdit(run, id, before, after) {
  run.elements[id].style.fontWeight = String(after.font_weight);
  run.box.SlidesUndo.recordStyleChange(id, before, after);
}

var BOLD = { font_weight: "bold" };
var PLAIN = { font_weight: "normal" };
// The DOM carries camelCase inline styles; the API payload stays snake_case.
var DOM_BOLD = { fontWeight: "bold" };
var DOM_PLAIN = { fontWeight: "normal" };

h.test("#3210 a clean slides undo still reverts the recorded style on its own slide", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  h.assertEqual(run.box.SlidesUndo.depth().undo, 1, "the edit became one undo step");

  h.assert(run.box.SlidesUndo.undo() === true, "the author's own edit is undoable");
  h.assertEqual(run.elements.el1.style.fontWeight, "normal", "the element is reverted locally");
  h.assertEqual(run.writes.length, 1, "exactly one inverse write");
  h.assertEqual(run.writes[0].url, "/api/slides/element/update", "written through the element endpoint");
  h.assertEqual(run.writes[0].body.presentation_id, "deck-A", "the deck the edit was made in");
  h.assertEqual(run.writes[0].body.slide_index, 0, "the slide the edit was made on");
  h.assertEqual(run.writes[0].body.element_id, "el1", "the element's stable id");
  h.assertEqual(run.writes[0].body.style.font_weight, "normal", "the inverse style");

  h.assert(run.box.SlidesUndo.redo() === true, "redo re-applies the recorded style");
  h.assertEqual(run.elements.el1.style.fontWeight, "bold", "redo restored the edit");
  h.assertEqual(run.writes[1].body.slide_index, 0, "redo stays on the recorded slide");
});

h.test("#3210 an undo recorded in another deck is dropped, never retargeted", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);

  // Open deck-B, which has its own element with the same id (duplicated or
  // imported decks reuse element ids) and its own style.
  run.show("deck-B", 0, { el1: DOM_PLAIN });

  h.assert(run.box.SlidesUndo.undo() === false, "deck-B has nothing to undo");
  h.assertEqual(run.writes.length, 0, "the inverse is never written into deck-B");
  h.assertEqual(run.elements.el1.style.fontWeight, "normal", "deck-B's element keeps its style");
  h.assertEqual(run.box.SlidesUndo.depth().undo, 0, "deck-A history is not offered on deck-B");
  h.assertEqual(run.box.SlidesAnchors.boundDeck(), "deck-B", "the registry rebound to the open deck");
});

h.test("#3210 an entry for an element a peer deleted is refused as orphaned", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  delete run.elements.el1;                       // a peer deleted it from slide 0

  h.assert(run.box.SlidesUndo.undo() === false, "there is no element left to revert");
  h.assertEqual(run.writes.length, 0, "the inverse is not written for a deleted element");
  h.assertEqual(run.box.SlidesUndo.depth().undo, 1, "the step is kept, not silently consumed");
  h.assert(run.toasts.length > 0, "the refusal is surfaced");
  h.assert(/gone|no longer/i.test(run.toasts[0].message), "the toast explains the element is gone");
});

h.test("#3210 a peer-styled element refuses the undo with zero writes", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  run.elements.el1.style.fontWeight = "italic";  // a peer's newer style

  h.assert(run.box.SlidesUndo.undo() === false, "the peer's value wins");
  h.assertEqual(run.writes.length, 0, "no blind write reached the transport");
  h.assertEqual(run.elements.el1.style.fontWeight, "italic", "the peer's style survives");
  h.assert(/collaborator|changed/i.test(run.toasts[0].message), "the skip names the collaborator");
});

h.test("#3210 an entry whose element is on another slide is refused, not lost", function () {
  var run = boot("deck-A", 0, { el1: DOM_BOLD });
  styleEdit(run, "el1", PLAIN, BOLD);

  // The user clicks slide 2, which happens to hold an element with the same id
  // and the same style: the inverse must not be re-applied to it.
  run.show("deck-A", 1, { el1: DOM_BOLD });

  h.assert(run.box.SlidesUndo.undo() === false, "undo refuses across slides");
  h.assertEqual(run.writes.length, 0, "nothing is written for the visible slide");
  h.assertEqual(run.elements.el1.style.fontWeight, "bold", "the look-alike keeps its style");
  h.assertEqual(run.box.SlidesUndo.depth().undo, 1, "the step stays for its own slide");
  h.assert(/another slide/i.test(run.toasts[0].message), "the toast names the other slide");
});

h.test("#3210 a slide inserted above the edit moves the undo with the element", function () {
  var run = boot("deck-A", 0, { el1: DOM_BOLD });
  styleEdit(run, "el1", PLAIN, BOLD);

  run.box.SlidesAnchors.shift("insertSpace", 0); // "Add slide" before the first one
  run.show("deck-A", 1, null);                   // the edit now lives on index 1

  h.assert(run.box.SlidesUndo.undo() === true, "the step is still undoable on its new index");
  h.assertEqual(run.writes.length, 1, "exactly one inverse write");
  h.assertEqual(run.writes[0].body.slide_index, 1, "the write follows the element, not the old index");
  h.assertEqual(run.writes[0].body.element_id, "el1", "same element id");
});

h.test("#3210 a deleted slide orphans its entries instead of reviving them", function () {
  var run = boot("deck-A", 2, { el1: DOM_BOLD });
  styleEdit(run, "el1", PLAIN, BOLD);

  run.box.SlidesAnchors.shift("deleteSpace", 2);  // the sidebar deleted that slide
  run.show("deck-A", 1, null);

  h.assert(run.box.SlidesUndo.undo() === false, "there is nothing left to revert");
  h.assertEqual(run.writes.length, 0, "the deleted slide is not recreated elsewhere");
  h.assert(/gone|no longer/i.test(run.toasts[0].message), "the refusal names the missing element");
});

h.test("#3210 undoing a delete restores on the anchor's slide, not the stale index", function () {
  var run = boot("deck-A", 3, { el1: DOM_PLAIN });
  run.box.SlidesUndo.recordDelete("el1", run.elements.el1, 3);
  delete run.elements.el1;

  run.box.SlidesAnchors.shift("insertSpace", 0);  // slide 3 became slide 4
  run.show("deck-A", 4, null);

  h.assert(run.box.SlidesUndo.undo() === true, "the delete is undoable");
  var add = run.writes.filter(function (w) { return w.url.indexOf("/element/add") !== -1; })[0];
  h.assert(!!add, "the element is restored through the add endpoint");
  h.assertEqual(add.body.presentation_id, "deck-A", "restored into its own deck");
  h.assertEqual(add.body.slide_index, 4, "restored onto the slide the anchor resolves to");
  h.assertEqual(add.body.element_id, "el1", "under its stable element id");

  h.assert(run.box.SlidesUndo.redo() === true, "redo deletes it again");
  var del = run.writes.filter(function (w) { return w.url.indexOf("/element/delete") !== -1; })[0];
  h.assertEqual(del.body.slide_index, 4, "the redo targets the same slide");
});

h.test("#3210 an entry whose anchor was rebound away still rewrites the visible element", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  // Another office app on the same page rebound the shared registry: the
  // anchor record is gone, but the element is still right there on screen.
  run.box.GBUndoEngine.restoreAnchors({ next: 1, anchors: {} });

  h.assert(run.box.SlidesUndo.undo() === true, "the entry is still usable");
  h.assertEqual(run.writes.length, 1, "one inverse write");
  h.assertEqual(run.writes[0].body.presentation_id, "deck-A", "into its own deck");
  h.assertEqual(run.writes[0].body.slide_index, 0, "onto the slide the element is on");
  h.assertEqual(run.elements.el1.style.fontWeight, "normal", "the element is reverted");
});

h.test("#3210 anchors are stored per deck and restored without touching other apps", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  // Another app on the page already holds an anchor of its own.
  var foreign = run.box.GBUndoEngine.createAnchor(7, 4, 4);
  h.assert(run.box.SlidesAnchors.persist(), "the slides registry is persisted");
  var key = "gb-undo-anchors:slides:deck-A";
  h.assert(Object.prototype.hasOwnProperty.call(run.stored, key), "stored under the deck's own key");
  var saved = JSON.parse(run.stored[key]);
  var refs = Object.keys(saved.anchors).map(function (id) { return saved.anchors[id].ref; });
  h.assertEqual(refs.length, 1, "only this app's anchored elements are stored");
  h.assertEqual(refs[0], "el1", "the element id travels with the anchor");
  h.assert(run.box.GBUndoEngine.resolveAnchor(foreign) !== null, "a foreign anchor is left alone");
});

h.test("#3210 a slide anchor never occupies a worksheet cell the sheet could claim", function () {
  var run = boot("deck-A", 0, { el1: DOM_PLAIN });
  styleEdit(run, "el1", PLAIN, BOLD);
  var anchors = run.box.GBUndoEngine.anchors;
  var mine = Object.keys(anchors);
  h.assertEqual(mine.length, 1, "one anchor was created for the edited element");
  h.assertEqual(anchors[mine[0]].row, -1, "it sits on a row no worksheet has");

  // The sheet's own lookup for cell A1 must not resolve to the slide anchor.
  var sheetAnchor = run.box.GBUndoEngine.anchorAt(0, 0, 0);
  h.assert(String(sheetAnchor) !== mine[0], "the sheet gets an anchor of its own");
  h.assertEqual(run.box.GBUndoEngine.resolveAnchor(sheetAnchor).row, 0, "the sheet's anchor keeps its cell");
});

h.staticTest("#3210 the slides client loads the anchor and payload modules before the history", function () {
  var html = h.readRepo(SLIDES_HTML);
  var anchorsAt = html.indexOf("/suite/slides/modules/09_undo_anchors.js");
  var payloadAt = html.indexOf("/suite/slides/modules/09b_undo_payload.js");
  var undoAt = html.indexOf("/suite/slides/modules/09_undo.js");
  h.assert(anchorsAt !== -1, "the anchor module is loaded");
  h.assert(payloadAt !== -1, "the payload module is loaded");
  h.assert(anchorsAt < undoAt && payloadAt < undoAt, "both load before the history module");
});

h.staticTest("#3210 the history module keys entries by deck, slide anchor and element id", function () {
  var source = h.readRepo(SLIDES_UNDO);
  h.assert(source.indexOf("function bindDeck()") !== -1, "history is scoped to the open deck");
  h.assert(source.indexOf("deck: getDeckId()") !== -1, "every entry records its deck");
  h.assert(source.indexOf("anchor: anchor,") !== -1, "every entry records the element anchor");
  h.assert(source.indexOf("function targetSlide(action)") !== -1, "writes resolve the anchor's slide");
  h.assert(source.indexOf("function blockedReason(action)") !== -1, "foreign entries are detected");
  h.assert(source.indexOf("function refuse(action, stack, reason)") !== -1, "a refusal keeps the step");
  h.assert(source.indexOf("slide_index: getSlideIndex()") === -1,
    "no undo write resolves the visible slide at undo time");
  h.assert(h.readRepo(SLIDES_ANCHORS).indexOf("function blockedReason(action, exists)") !== -1,
    "other/orphaned is decided by the anchor module");
});

h.staticTest("#3210 adding a slide shifts the anchor registry from the real UI paths", function () {
  h.assert(h.readRepo(SLIDES_DELTA).indexOf('shift("insertSpace", position)') !== -1,
    "the delta-driven addSlide shifts the registry");
  h.assert(h.readRepo(SLIDES_PLACE).indexOf('shift("insertSpace", at)') !== -1,
    "inserting a layout shifts the registry");
  h.assert(h.readRepo(SLIDES_PAYLOAD).indexOf("function build(el, slideIndex, deckId)") !== -1,
    "the delete payload records the deck it was deleted from");
});

h.staticTest("#3210 every locale explains a cross-slide, deleted-element or foreign-deck refusal", function () {
  LOCALES.forEach(function (loc) {
    var catalog = h.readRepo("botlib/locales/" + loc + "/ui-apps-runtime.ftl");
    ["collab-undo-other-slide", "collab-undo-element-gone", "collab-undo-other-deck"]
      .forEach(function (key) {
        h.assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
          loc + " must define " + key);
      });
  });
});

h.note("FOLLOW-UP #3210 (slides): the undo stack is still one per browser tab, so " +
  "two open slide windows drop each other's history (bindDeck follows the active " +
  "canvas). Slide reorder (05_sorter.js) has no registry move op, so a reordered " +
  "slide keeps its old anchor space until the deck is reopened. The offline queue " +
  "now carries the deck/slide per entry, but the server's offline_replay frame " +
  "still has no client.");

module.exports = {};
