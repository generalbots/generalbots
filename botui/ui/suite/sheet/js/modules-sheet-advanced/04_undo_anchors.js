"use strict";
/*
 * Stable cell identity for the sheet's per-author undo (#3210).
 *
 * Undo entries used to be keyed by the literal grid position ("row,col"), and
 * every inverse write went to whatever document/worksheet was on screen. After
 * a worksheet switch, a structural edit or opening another workbook, "row,col"
 * names a different cell: the undo then either strands the user's own edit or
 * writes it over somebody else's cell.
 *
 * This module is the sheet's consumer of the shared `AnchorRegistry`
 * (`js/collab-anchors.js`, the JS mirror of
 * `botsheet/src/collaboration/anchors.rs`): every cell the user edits gets an
 * opaque monotonic anchor that keeps its identity while rows/columns and whole
 * worksheets shift, is orphaned when its cell/worksheet is deleted, and is
 * persisted per document so a reload resolves the same ids.
 *
 * The engine's own keys are anchor ids; the adapters handed to
 * `GBUndoEngine.configure` translate an anchor back to the coordinates it has
 * today and refuse to touch a cell that is not on the visible worksheet. A
 * refusal is always a no-op — never a write to a look-alike position.
 */
(function (window) {
  // A value no cell text equals: `matches()` in the engine compares against it.
  var HIDDEN = "\u0000gb-undo-not-visible";
  var bound = null;

  function engine() {
    return window.GBUndoEngine || null;
  }

  function defaults() {
    return window.SheetDefaults || {};
  }

  /** Worksheet index of the grid currently on screen. */
  function space() {
    var index = defaults().WORKSHEET_INDEX;
    return typeof index === "number" ? index : 0;
  }

  function docId() {
    var d = defaults();
    if (typeof d.currentSheetId === "function") {
      var id = d.currentSheetId();
      if (id) return String(id);
    }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return String(window.__LOADED_SHEET.id);
    if (window.__SHEET_INITIAL_ID) return String(window.__SHEET_INITIAL_ID);
    return "current";
  }

  function split(key) {
    var parts = String(key == null ? "" : key).split(",");
    var row = parseInt(parts[0], 10);
    var col = parseInt(parts[1], 10);
    if (isNaN(row) || isNaN(col)) return null;
    return { row: row, col: col };
  }

  function isAnchorKey(key) {
    return /^\d+$/.test(String(key == null ? "" : key));
  }

  /**
   * Binds the anchor registry to the open document. Returns true when the
   * document changed, so the caller drops history that belongs to the previous
   * one (ids restart per document and would otherwise collide).
   */
  function ensure() {
    var doc = docId();
    if (bound === doc) return false;
    bound = doc;
    var shared = engine();
    if (!shared) return true;
    if (typeof shared.restoreAnchors === "function") shared.restoreAnchors({ next: 1, anchors: {} });
    if (typeof shared.loadAnchors === "function") shared.loadAnchors(doc);
    return true;
  }

  function findAnchorId(ws, row, col) {
    var shared = engine();
    if (!shared || !shared.anchors) return null;
    for (var id in shared.anchors) {
      if (!Object.prototype.hasOwnProperty.call(shared.anchors, id)) continue;
      var anchor = shared.anchors[id];
      if (anchor.status === "live" && anchor.space === ws && anchor.row === row && anchor.col === col) {
        return String(anchor.id);
      }
    }
    return null;
  }

  /** Anchor id for a cell the caller is about to edit (created on first edit). */
  function keyFor(key) {
    var point = split(key);
    var shared = engine();
    if (!point || !shared || typeof shared.anchorAt !== "function") return key;
    return String(shared.anchorAt(space(), point.row, point.col));
  }

  /**
   * Anchor id already bound to a cell, or null. Used for a peer op: an edit
   * nobody recorded locally has no history to guard, so it creates no anchor.
   */
  function lookup(key) {
    var point = split(key);
    if (!point) return null;
    return findAnchorId(space(), point.row, point.col);
  }

  /** Where the anchored cell lives today, or null once it is gone. */
  function pointOf(key) {
    if (!isAnchorKey(key)) return null;
    var shared = engine();
    if (!shared || typeof shared.resolveAnchor !== "function") return null;
    var point = shared.resolveAnchor(Number(key));
    if (!point) return null;
    return { space: point.space, row: point.row, col: point.col };
  }

  /** `live` on the visible worksheet, `other`, `orphaned` or `unknown`. */
  function statusOf(key) {
    if (!isAnchorKey(key)) return engine() ? "unknown" : "live";
    var point = pointOf(key);
    if (!point) return "orphaned";
    return point.space === space() ? "live" : "other";
  }

  function onSheet(key) {
    return statusOf(key) === "live";
  }

  /** Persist the registry for the open document (survives a reload). */
  function persist() {
    var shared = engine();
    if (!shared || typeof shared.saveAnchors !== "function") return false;
    return shared.saveAnchors(bound || docId());
  }

  /**
   * A structural edit moved or deleted anchors. `kind` is one of the registry
   * operations (`insertSpace`, `deleteSpace`, `insertRows`, `deleteRows`,
   * `insertColumns`, `deleteColumns`); row/column shifts apply to this
   * worksheet.
   */
  function shift(kind, at, count) {
    var shared = engine();
    if (!shared || typeof shared[kind] !== "function") return false;
    if (kind === "insertSpace" || kind === "deleteSpace") shared[kind](at);
    else shared[kind](space(), at, count);
    persist();
    return true;
  }

  /**
   * Wraps the app adapters so the engine works on anchors while the grid keeps
   * working on coordinates. A cell that is not on the visible worksheet (or no
   * longer exists) is never read as a match and is never written.
   */
  function adapters(read, apply, write) {
    function visible(key) {
      var point = pointOf(key);
      if (!point) return null;
      return point.space === space() ? point : null;
    }
    return {
      read: function (key) {
        var point = visible(key);
        return point ? read(point.row + "," + point.col) : HIDDEN;
      },
      apply: function (key, value) {
        var point = visible(key);
        if (point) apply(point.row + "," + point.col, value);
      },
      persist: function (key, value) {
        var point = visible(key);
        if (!point) return Promise.resolve({ ok: false, skipped: true });
        return write(point.row + "," + point.col, value);
      },
    };
  }

  function activeTarget() {
    var inst = defaults().getActiveSheetInstance ? defaults().getActiveSheetInstance() : null;
    var g = (inst && inst.grid) || window.SheetVirtualGrid || null;
    var id = "";
    if (inst) id = (inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId || "";
    var ws = inst && typeof inst.worksheetIndex === "number"
      ? inst.worksheetIndex
      : (typeof defaults().WORKSHEET_INDEX === "number" ? defaults().WORKSHEET_INDEX : null);
    return { grid: g, sheetId: id ? String(id) : null, worksheetIndex: ws };
  }

  /**
   * #3900 — the workbook/worksheet/cell a call explicitly named. The writer
   * used to lose this context when Undo installed its recorder, so an edit
   * addressed to B/worksheet 4 was applied to the active A/worksheet 1.
   */
  function resolveEditOwner(ctx) {
    if (!ctx || typeof ctx !== "object") return null;
    var inst = defaults().getSheetInstance ? defaults().getSheetInstance(ctx) : null;
    if (!inst && ctx.grid && ctx.grid.cells) inst = ctx;
    var g = null;
    if (ctx.grid && ctx.grid.cells) g = ctx.grid;
    else if (ctx.cells && typeof ctx.cells.get === "function") g = ctx;
    else if (inst && inst.grid) g = inst.grid;
    var id = ctx.sheetId || "";
    if (!id && inst) id = (inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId || "";
    var ws = typeof ctx.worksheetIndex === "number" ? ctx.worksheetIndex : null;
    if (ws == null && inst && typeof inst.worksheetIndex === "number") ws = inst.worksheetIndex;
    if (!g && !id && ws == null) return null;
    var owner = { ctx: ctx, grid: g, sheetId: id ? String(id) : null, worksheetIndex: ws };
    var active = activeTarget();
    owner.foreign = (!!g && !!active.grid && g !== active.grid) ||
      (!!owner.sheetId && !!active.sheetId && owner.sheetId !== active.sheetId) ||
      (owner.worksheetIndex != null && active.worksheetIndex != null &&
        owner.worksheetIndex !== active.worksheetIndex);
    return owner;
  }

  window.SheetUndoOwner = { resolve: resolveEditOwner, active: activeTarget };

  window.SheetAnchors = {
    ensure: ensure,
    space: space,
    docId: docId,
    keyFor: keyFor,
    lookup: lookup,
    pointOf: pointOf,
    statusOf: statusOf,
    onSheet: onSheet,
    persist: persist,
    shift: shift,
    adapters: adapters,
    hidden: HIDDEN,
  };
})(typeof window !== "undefined" ? window : globalThis);
