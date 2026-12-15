"use strict";

/*
 * Sticky Notes placement (#4135).
 * A note created from the toolbar used to land in the normal grid flow while
 * the saved cards were absolutely positioned, so it rendered underneath the
 * stack. Every board note now gets an absolute slot: saved notes keep their
 * coordinates and notes without coordinates take the first free cell, inside
 * the board bounds and clear of the cards already there.
 */
(function () {
  if (!window.GBNotes) return;

  var CARD_W = 220;
  var CARD_H = 140;
  var PAD = 16;
  var GAP = 12;
  var MAX_ROWS = 60;

  function hasCoords(note) {
    return !!note && typeof note.x === "number" && typeof note.y === "number" &&
      isFinite(note.x) && isFinite(note.y);
  }

  function round(value) {
    return Math.max(0, Math.round(value));
  }

  function boardBounds(board) {
    var origin = board.getBoundingClientRect ? board.getBoundingClientRect() : null;
    return {
      width: board.clientWidth || (origin && origin.width) || 0,
      height: board.clientHeight || (origin && origin.height) || 600,
    };
  }

  function cardRects(board) {
    var origin = board.getBoundingClientRect ? board.getBoundingClientRect() : null;
    var rects = [];
    if (!origin) return rects;
    Array.from(board.querySelectorAll(".note-card")).forEach(function (card) {
      var box = card.getBoundingClientRect ? card.getBoundingClientRect() : null;
      if (!box || !box.width || !box.height) return;
      rects.push({
        key: card.getAttribute("data-key"),
        x: box.left - origin.left + (board.scrollLeft || 0),
        y: box.top - origin.top + (board.scrollTop || 0),
        w: box.width,
        h: box.height,
      });
    });
    return rects;
  }

  function overlaps(a, b) {
    return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  }

  function columns(width) {
    if (!width) return 1;
    return Math.max(1, Math.floor((width - PAD * 2 + GAP) / (CARD_W + GAP)));
  }

  // First free grid cell that stays inside the board's width.
  function findSlot(bounds, occupied, size) {
    var cols = columns(bounds.width);
    for (var row = 0; row < MAX_ROWS; row += 1) {
      for (var col = 0; col < cols; col += 1) {
        var x = PAD + col * (size.w + GAP);
        var y = PAD + row * (size.h + GAP);
        if (bounds.width && x + size.w > bounds.width) {
          x = Math.max(PAD, bounds.width - PAD - size.w);
        }
        var candidate = { x: x, y: y, w: size.w, h: size.h };
        var blocked = occupied.some(function (box) { return overlaps(candidate, box); });
        if (!blocked) return { x: x, y: y };
      }
    }
    var bottom = occupied.reduce(function (max, box) { return Math.max(max, box.y + box.h); }, 0);
    return { x: PAD, y: round(bottom + GAP) };
  }

  // A slot for one note about to be created; measured from the cards on screen.
  // skipKey ignores the note's own provisional card (a pending local note) so
  // its real slot is searched against every seeded card, placed or not.
  function freeSlot(board, skipKey) {
    if (window.GBNotesView && window.GBNotesView.isList()) return null;
    if (!board) return { x: PAD, y: PAD };
    var bounds = boardBounds(board);
    var size = { w: CARD_W, h: CARD_H };
    var rects = cardRects(board);
    // A group filter hides cards without moving them, so the saved coordinates
    // of the hidden notes still reserve their cells (#4030).
    var onScreen = {};
    rects.forEach(function (rect) { onScreen[rect.key] = true; });
    (window.GBNotes && typeof window.GBNotes.list === "function" ? window.GBNotes.list() : [])
      .forEach(function (note) {
        if (!hasCoords(note)) return;
        var key = String(window.GBNotes.keyOf(note));
        if (onScreen[key]) return;
        rects.push({ key: key, x: round(note.x), y: round(note.y), w: size.w, h: size.h });
      });
    var occupied = rects.filter(function (rect) {
      return skipKey === undefined || skipKey === null || rect.key !== String(skipKey);
    });
    return findSlot(bounds, occupied, size);
  }

  /*
   * Positions for every note on a board-view render. Saved coordinates win;
   * notes without coordinates take a free slot after the saved cards are
   * reserved. Returns the board height needed to contain the lowest card.
   */
  function layout(board, items) {
    var bounds = boardBounds(board);
    var size = { w: CARD_W, h: CARD_H };
    var measured = {};
    cardRects(board).forEach(function (rect) {
      if (rect.key) measured[rect.key] = rect;
    });

    var positions = {};
    var occupied = [];
    var bottom = 0;

    (items || []).forEach(function (note) {
      if (!hasCoords(note)) return;
      var key = String(window.GBNotes.keyOf(note));
      var x = round(note.x);
      var y = round(note.y);
      var height = measured[key] && measured[key].h >= CARD_H / 2 ? measured[key].h : size.h;
      positions[key] = { x: x, y: y };
      occupied.push({ x: x, y: y, w: size.w, h: height });
      bottom = Math.max(bottom, y + height);
    });

    (items || []).forEach(function (note) {
      if (hasCoords(note)) return;
      var key = String(window.GBNotes.keyOf(note));
      var slot = findSlot(bounds, occupied, size);
      var height = measured[key] && measured[key].h >= CARD_H / 2 ? measured[key].h : size.h;
      positions[key] = slot;
      occupied.push({ x: slot.x, y: slot.y, w: size.w, h: height });
      bottom = Math.max(bottom, slot.y + height);
    });

    return { positions: positions, height: Math.max(600, bottom + PAD) };
  }

  function assign(board, items) {
    try {
      return layout(board, items);
    } catch (err) {
      window.gbLogError ? gbLogError(err, "notes-placement") : console.error("notes-placement", err);
      return null;
    }
  }

  window.GBNotesPlacement = {
    assign: assign,
    freeSlot: freeSlot,
    hasCoords: hasCoords,
    overlaps: overlaps,
    card: { w: CARD_W, h: CARD_H, pad: PAD, gap: GAP },
  };

  // Notes loaded before this module (HTMX injects with document already
  // complete) still need the board view placed.
  if (window.GBNotes.list && window.GBNotes.list().length) window.GBNotes.render();
})();
