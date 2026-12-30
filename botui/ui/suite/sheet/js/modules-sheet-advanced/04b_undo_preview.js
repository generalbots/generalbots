"use strict";
/*
 * Sheet preview/recovery bridge for #3607.
 *
 * `04_undo.js` owns the local entry stacks; this module turns the next entry
 * into a read-only plan (target, worksheet, restorable/conflicting cells) and
 * shows the shared review dialog when a peer edit would make a blind undo
 * misleading. Clean steps keep the existing server/offline path untouched.
 *
 * It also labels the toolbar buttons with the action and destination, so
 * keyboard, toolbar and touch all describe the same next step.
 */
(function (window) {
  var api = window.SheetUndo;
  var preview = window.GBUndoPreview;
  if (!api || !preview || typeof api.peekEntry !== "function") return;

  function t(key, fallback, params) {
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      return window.SheetI18n.t(key, fallback, params);
    }
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    return fallback || key;
  }

  function anchors() {
    return window.SheetAnchors || null;
  }

  function describe(key) {
    var registry = anchors();
    if (registry && typeof registry.pointOf === "function") {
      var status = typeof registry.statusOf === "function" ? registry.statusOf(key) : "live";
      var point = registry.pointOf(key);
      if (point) {
        return {
          label: api.colName(point.col) + (point.row + 1),
          destination: t("collab-undo-worksheet", "Worksheet { $index }", {
            index: (Number(point.space) || 0) + 1,
          }),
          status: status,
        };
      }
      return {
        label: t("collab-undo-cell", "that cell"),
        destination: "",
        status: status,
      };
    }
    return { label: String(key), destination: "", status: "live" };
  }

  function changesOf(entry) {
    var changes = [];
    for (var key in entry.new || {}) {
      if (!Object.prototype.hasOwnProperty.call(entry.new, key)) continue;
      var before = entry.old ? entry.old[key] : null;
      var after = entry.new[key];
      var anchor = entry.anchors ? entry.anchors[key] : undefined;
      changes.push({
        key: anchor === undefined ? key : anchor,
        before: before === null || before === undefined ? "" : (before.formula || before.value || ""),
        after: after === null || after === undefined ? "" : (after.formula || after.value || ""),
      });
    }
    return changes;
  }

  function previewFor(direction) {
    var entry = api.peekEntry(direction);
    if (!entry) return preview.emptyPlan(direction);
    var engine = typeof api.engine === "function" ? api.engine() : window.GBUndoEngine;
    var record = {
      author: entry.author,
      label: entry.label,
      timestamp: entry.timestamp,
      changes: changesOf(entry),
    };
    return preview.buildPlan(engine, record, direction, describe, api.me ? api.me() : undefined);
  }

  function decorate() {
    var button = typeof api.buttonFor === "function" ? api.buttonFor : function (direction) {
      return document.getElementById(direction === "redo" ? "sheetRedoBtn" : "sheetUndoBtn") ||
        document.getElementById(direction === "redo" ? "redoBtn" : "undoBtn");
    };
    preview.decorate(button("undo"), previewFor("undo"), "undo");
    preview.decorate(button("redo"), previewFor("redo"), "redo");
  }

  function remoteAvailable() {
    var remote = window.SheetHistoryRemote;
    return !!(remote && typeof remote.available === "function" && remote.available());
  }

  function run(direction, force) {
    var entry = api.peekEntry(direction);
    // #3705 — with a live collaboration socket the server owns the
    // per-author history and its overwrite guard. Previewing the stale local
    // mirror first could pop a review modal and swallow the undo button,
    // Ctrl+Z and SheetUndo.undo() without ever sending the undo frame. Let the
    // server plan the inverse and answer undo_ack / undo_refused; keep the
    // local preview for offline steps only.
    if (!remoteAvailable()) {
      var plan = previewFor(direction);
      if (!force && plan.needsReview) {
        return preview.review(plan, {
          app: "sheet",
          onConfirm: function () { run(direction, true); },
        });
      }
    }
    var result = direction === "redo" ? originalRedo() : originalUndo();
    // A refusal must not consume the user's only copy: the local entry is
    // restored when the underlying step did not move it to the other stack.
    if (result === false && entry && api.peekEntry(direction) !== entry) {
      api.restoreEntry(direction, entry);
      api.updateButtons();
    }
    return result;
  }

  var originalUndo = api.undo;
  var originalRedo = api.redo;
  var originalUpdate = api.updateButtons;

  api.preview = previewFor;
  api.undo = function () { return run("undo", false); };
  api.redo = function () { return run("redo", false); };
  api.updateButtons = function () {
    originalUpdate();
    decorate();
  };

  window.SheetUndoPreview = { preview: previewFor, decorate: decorate };
  setTimeout(decorate, 0);
})(typeof window !== "undefined" ? window : globalThis);
