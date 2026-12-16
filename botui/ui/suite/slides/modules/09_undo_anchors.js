"use strict";
/*
 * Stable element identity for the slides per-author undo (#3210, slides half).
 *
 * The deck's undo stack (`09_undo.js`) is module-level and each style entry
 * recorded only the element id: the inverse was persisted against whatever
 * deck/slide was visible at undo time (`getDeckId()`, `getSlideIndex()`), and a
 * delete entry kept a slide *index* that a later slide insertion shifts. So
 * after opening another deck, or inserting a slide above the edit, the same
 * inverse lands on a look-alike element in the wrong place — and when the
 * element is not on screen at all the step is popped and silently lost.
 *
 * This module is the slides consumer of the shared `AnchorRegistry`
 * (`js/collab-anchors.js`, the JS mirror of
 * `botsheet/src/collaboration/anchors.rs`). The slide model's stable identity
 * for an element is its `element_id` (`data-id`, the key
 * `/api/slides/element/update|delete` uses); the anchor adds the *slide* the
 * element belongs to and keeps it through a slide insertion, so a write can
 * never be retargeted at a different slide or deck.
 *
 * Registry layout: space = slide index, row = -1 (a row no worksheet has, so a
 * slide anchor can never collide with the sheet's cell anchors), col = a
 * deterministic slot derived from the element id. The element id itself travels
 * in the anchor's `ref` field. The registry is shared with the other office apps
 * on the page, so nothing here ever rewrites it: this app's anchors are merged
 * in additively under `gb-undo-anchors:slides:<deck>`, and another app's
 * anchors are left alone.
 */
(function (window) {
  var SLOTS = 4096;
  var SLIDE_ROW = -1;   // no worksheet has this row, so anchors never collide
  var bound = null;
  var cached = {};

  function engine() {
    return window.GBUndoEngine || null;
  }

  /** The open presentation id, without minting one as a side effect. */
  function openDeck() {
    var id = window.__SLIDES_PRESENTATION_ID;
    if (id && id !== "current" && id !== "new") return String(id);
    return "";
  }

  function deckId() {
    var id = openDeck();
    if (id) return id;
    if (typeof window.getSlidesPresentationId === "function") {
      var minted = window.getSlidesPresentationId();
      if (minted) return String(minted);
    }
    return "current";
  }

  /** Index of the slide currently on the canvas. */
  function slideIndex() {
    var active = window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function"
      ? window.SlideCanvas.activeCanvas()
      : null;
    var canvas = active || (document.getElementById ? document.getElementById("slide-canvas") : null);
    if (!canvas || !canvas.dataset) return 0;
    var index = parseInt(canvas.dataset.slideId, 10);
    return isNaN(index) ? 0 : index;
  }

  /** Deterministic slot for an element id (FNV-1a), so it needs no counter. */
  function slotOf(elementId) {
    var text = String(elementId === null || elementId === undefined ? "" : elementId);
    var hash = 2166136261;
    for (var i = 0; i < text.length; i++) {
      hash ^= text.charCodeAt(i);
      hash = (hash * 16777619) >>> 0;
    }
    return hash % SLOTS;
  }

  function anchorById(anchorId) {
    var shared = engine();
    if (!shared || !shared.anchors) return null;
    return shared.anchors[Number(anchorId)] || null;
  }

  function findAnchor(elementId) {
    var shared = engine();
    if (!shared || !shared.anchors) return null;
    for (var id in shared.anchors) {
      if (!Object.prototype.hasOwnProperty.call(shared.anchors, id)) continue;
      var anchor = shared.anchors[id];
      if (anchor && String(anchor.ref) === String(elementId)) return anchor;
    }
    return null;
  }

  /** Anchor id for an element the caller is about to change (created once). */
  function keyFor(elementId, slide) {
    if (!elementId) return null;
    var shared = engine();
    if (!shared || typeof shared.createAnchor !== "function") return null;
    ensureDeckLive();
    var known = findAnchor(elementId);
    if (known) return String(known.id);
    // The slide registry lives in the same map as the sheet's cell anchors, so
    // it picks a row no worksheet has: the sheet's anchorAt()/row shifts can
    // never match or move a slide anchor, whatever its column slot is.
    var id = shared.createAnchor(typeof slide === "number" ? slide : slideIndex(), SLIDE_ROW, slotOf(elementId));
    var record = shared.anchors[id];
    if (record) record.ref = String(elementId);
    return String(id);
  }

  /** Where the anchored element lives today, or null once it is gone. */
  function pointOf(anchorId) {
    if (anchorId === null || anchorId === undefined) return null;
    ensureLive(anchorId);
    var shared = engine();
    if (!shared || typeof shared.resolveAnchor !== "function") return null;
    return shared.resolveAnchor(Number(anchorId));
  }

  function spaceOf(anchorId) {
    var point = pointOf(anchorId);
    return point ? point.space : null;
  }

  /** `live` on the visible slide, `other`, `orphaned` or `unknown`. */
  function statusOf(anchorId) {
    if (anchorId === null || anchorId === undefined) return "unknown";
    if (!engine()) return "live";
    // The shared registry can be rebound by another office app on the same
    // page: recover our own record first, and a truly missing one means
    // "we cannot tell", not "deleted".
    ensureLive(anchorId);
    if (!anchorById(anchorId)) return "unknown";
    if (!pointOf(anchorId)) return "orphaned";
    return spaceOf(anchorId) === slideIndex() ? "live" : "other";
  }

  /**
   * The slide an entry belongs to *today* — a slide inserted above the element
   * moved its anchor, so the index recorded with the entry is already stale.
   * When the shared registry no longer holds the anchor (another app on the
   * page rebound it), the element is provably on the slide the user sees, so
   * that is the only honest target.
   */
  function targetSlide(action) {
    if (!action) return slideIndex();
    var space = anchorById(action.anchor) ? spaceOf(action.anchor) : null;
    if (typeof space === "number") return space;
    return slideIndex();
  }

  /**
   * Why an entry cannot be reverted here and now: `null` when it can, `other`
   * when its element lives on another slide, `orphaned` when the element (or
   * its slide) is gone. `exists` is the app's DOM lookup, so a style entry
   * whose element a peer deleted is orphaned even while its slide is open; a
   * delete entry is not, since its element is *supposed* to be absent.
   */
  function blockedReason(action, exists) {
    if (!action) return null;
    var state = statusOf(action.anchor);
    if (state === "other" || state === "orphaned") return state;
    if (action.type === "style" && typeof exists === "function" && !exists(action.elementId)) return "orphaned";
    return null;
  }

  /**
   * Binds the registry to the open deck. Returns true when the deck changed, so
   * the caller drops history that belongs to the deck no longer open (anchor
   * ids and element ids are only meaningful inside their own presentation).
   *
   * The registry is shared with the other office apps on the page, so binding
   * never rewrites it: the deck's own anchors are merged in, and a foreign
   * anchor that somebody else added is left alone.
   */
  function ensure() {
    var deck = deckId();
    if (bound === deck) return false;
    if (bound) remember(bound);
    bound = deck;
    merge(cached[deck] || storedSnapshot(deck));
    return true;
  }

  /** This app's anchors only (element `ref` stamped), for the open deck. */
  function ownSnapshot() {
    var shared = engine();
    var out = { next: shared && shared.nextAnchor ? shared.nextAnchor : 1, anchors: {} };
    if (!shared || !shared.anchors) return out;
    for (var id in shared.anchors) {
      if (!Object.prototype.hasOwnProperty.call(shared.anchors, id)) continue;
      var anchor = shared.anchors[id];
      if (anchor && anchor.ref !== undefined) out.anchors[id] = anchor;
    }
    return out;
  }

  function remember(deck) {
    if (!deck) return;
    cached[deck] = ownSnapshot();
  }

  /** Additive merge: never renumbers and never drops another app's anchors. */
  function merge(snapshot) {
    var shared = engine();
    if (!shared || !snapshot || !snapshot.anchors) return false;
    if (!shared.anchors) shared.anchors = {};
    for (var id in snapshot.anchors) {
      if (!Object.prototype.hasOwnProperty.call(snapshot.anchors, id)) continue;
      if (!Object.prototype.hasOwnProperty.call(shared.anchors, id)) {
        shared.anchors[id] = Object.assign({}, snapshot.anchors[id]);
      }
    }
    if (Number(snapshot.next) > (Number(shared.nextAnchor) || 1)) shared.nextAnchor = Number(snapshot.next);
    return true;
  }

  function storageKey(deck) {
    return "gb-undo-anchors:slides:" + deck;
  }

  function storedSnapshot(deck) {
    if (!deck) return null;
    try {
      var raw = window.localStorage.getItem(storageKey(deck));
      return raw ? JSON.parse(raw) : null;
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slides-anchors:load");
      return null;
    }
  }

  /**
   * The registry lost an anchor we still know: another office app on the page
   * rebound it. Merge ours back so the entry can still resolve its element.
   */
  function ensureLive(anchorId) {
    if (!bound || anchorById(anchorId)) return;
    merge(cached[bound] || storedSnapshot(bound));
  }

  /**
   * The registry holds none of this app's anchors any more (the sheet rebound
   * it). Merge the deck's own anchors back before creating new ones, so an
   * element keeps the anchor id it was recorded with.
   */
  function ensureDeckLive() {
    if (!bound) return;
    var shared = engine();
    if (!shared || !shared.anchors) return;
    for (var id in shared.anchors) {
      if (!Object.prototype.hasOwnProperty.call(shared.anchors, id)) continue;
      if (shared.anchors[id] && shared.anchors[id].ref !== undefined) return;
    }
    merge(cached[bound] || storedSnapshot(bound));
  }

  /** Persist this app's anchors for the open deck (survives a reload). */
  function persist() {
    var deck = bound || deckId();
    remember(deck);
    try {
      window.localStorage.setItem(storageKey(deck), JSON.stringify(cached[deck]));
      return true;
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slides-anchors:save");
      return false;
    }
  }

  /**
   * A slide was inserted (`insertSpace`) or deleted (`deleteSpace`) at `at`:
   * every anchor on it or after it moves, and a removed slide orphans its own.
   */
  function shift(kind, at) {
    var shared = engine();
    if (!shared || typeof shared[kind] !== "function") return false;
    shared[kind](at);
    persist();
    return true;
  }

  window.SlidesAnchors = {
    ensure: ensure,
    deckId: deckId,
    slideIndex: slideIndex,
    keyFor: keyFor,
    pointOf: pointOf,
    spaceOf: spaceOf,
    statusOf: statusOf,
    targetSlide: targetSlide,
    blockedReason: blockedReason,
    anchorById: anchorById,
    persist: persist,
    shift: shift,
    boundDeck: function () { return bound; },
  };
})(typeof window !== "undefined" ? window : globalThis);
