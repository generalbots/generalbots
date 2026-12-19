"use strict";

/*
 * #4216 — saved pivot list, Edit/Refresh/Rename/Delete/Undo and explicit
 * destination/overwrite handling for the pivot dialog.
 */
(function () {
  var F = window.SheetPivotFields;
  var M = window.SheetPivotModel;
  var D = window.SheetPivotDialog;
  var S = window.SheetPivotSaved;

  var label = D.label, esc = D.escapeHtml;

  function currentSheet(modal) {
    var state = modal.__pivotState;
    var loaded = window.__LOADED_SHEET;
    if (loaded && (!state.source.sheetId || loaded.id === state.source.sheetId)) {
      state.source.sheet = loaded;
      return loaded;
    }
    return state.source.sheet;
  }

  function findEntry(modal, id) {
    var state = modal.__pivotState;
    var entries = S.listEntries(currentSheet(modal), state.source.sheetId);
    for (var i = 0; i < entries.length; i += 1) if (entries[i].id === id) return entries[i];
    return null;
  }

  function targetRect(result, state) {
    var rows = result && result.entries ? result.entries.length : 1;
    var cols = result && result.colKeys ? result.colKeys.length : 1;
    var measures = result && result.measures ? Math.max(1, result.measures.length) : 1;
    var height = rows + 2;
    if (state.definition.showColTotals || state.definition.showGrandTotal) height += 1;
    var width = 1 + cols * measures;
    if (state.definition.showRowTotals) width += measures;
    return { height: Math.max(1, height), width: Math.max(1, width) };
  }

  function rangeHasData(ws, startCell, height, width) {
    if (!ws || !ws.data) return false;
    var start = F.parseRef(startCell || "A1") || { row: 0, col: 0 };
    var rEnd = start.row + Math.max(1, height), cEnd = start.col + Math.max(1, width);
    var keys = Object.keys(ws.data);
    for (var i = 0; i < keys.length; i += 1) {
      var pair = keys[i].split(",");
      if (pair.length !== 2) continue;
      var r = parseInt(pair[0], 10), c = parseInt(pair[1], 10);
      if (isNaN(r) || isNaN(c) || r < start.row || r >= rEnd || c < start.col || c >= cEnd) continue;
      if (F.populated(ws.data[keys[i]])) return true;
    }
    return false;
  }

  function renderDestination(modal) {
    var state = modal.__pivotState;
    if (!state) return;
    var dest = state.destination;
    var summary = modal.querySelector("[data-pivot-destination-summary]");
    var insert = modal.querySelector("[data-pivot-insert]");
    var sheet = currentSheet(modal);
    var sheets = sheet && Array.isArray(sheet.worksheets) ? sheet.worksheets : [];
    if (dest.type === "existing") {
      if (!sheets[dest.worksheetIndex] && sheets.length) {
        dest.worksheetIndex = 0;
        dest.worksheetName = sheets[0].name;
      } else if (sheets[dest.worksheetIndex]) {
        dest.worksheetName = sheets[dest.worksheetIndex].name;
      }
    }
    var target = dest.type === "existing" ? sheets[dest.worksheetIndex] : null;
    var startValid = !!F.parseRef(dest.startCell || "A1");
    var overlap = false;
    if (dest.type === "existing" && target && startValid) {
      var rect = targetRect(state.result, state);
      overlap = rangeHasData(target, dest.startCell, rect.height, rect.width);
    }
    var blocked = dest.type === "existing" && (!target || !startValid || (overlap && !dest.overwrite));
    if (summary) {
      if (dest.type === "new") {
        summary.textContent = label("pivot-dest-summary-new", "Destination: new worksheet") +
          (state.name ? " \u2014 " + state.name : "");
      } else {
        summary.textContent = label("pivot-dest-summary-existing", "Destination: existing worksheet") + " " +
          (target ? target.name : dest.worksheetName || ("#" + (dest.worksheetIndex + 1))) +
          " @ " + (dest.startCell || "A1") +
          (overlap ? (dest.overwrite ? " \u2014 " + label("pivot-overwrite-on", "existing cells will be replaced") :
            " \u2014 " + label("pivot-overwrite-required", "cells contain data; enable overwrite or choose another cell")) : "");
      }
      summary.setAttribute("data-state", blocked ? "error" : "ok");
    }
    if (insert) {
      insert.disabled = !!state.busy || blocked;
      insert.textContent = state.editingEntry ? label("pivot-update", "Update pivot") :
        (dest.type === "existing" ? label("pivot-insert-existing", "Insert into existing sheet") :
          label("pivot-insert-new", "Insert into new sheet"));
      insert.setAttribute("aria-busy", state.busy ? "true" : "false");
    }
  }

  function savedBadges(entry) {
    var out = [];
    if (entry.static) out.push('<span class="ss-pivot-badge ss-pivot-badge-static" title="' +
      esc(label("pivot-static-help", "Native Excel pivot persistence is unavailable; this is a static snapshot.")) + '">' +
      esc(label("pivot-static-copy", "Static copy")) + "</span>");
    if (entry.stale) out.push('<span class="ss-pivot-badge ss-pivot-badge-stale">' +
      esc(label("pivot-stale", "Source data changed")) + "</span>");
    if (entry.sourceMissing) out.push('<span class="ss-pivot-badge ss-pivot-badge-error">' +
      esc(label("pivot-source-missing-badge", "Source missing")) + "</span>");
    if (entry.degraded) out.push('<span class="ss-pivot-badge ss-pivot-badge-error">' +
      esc(label("pivot-degraded", "Degraded definition")) + "</span>");
    return out.join(" ");
  }

  function savedDefSummary(entry) {
    var def = entry.definition || {};
    var rows = (def.rows || []).map(function (r) { return r.field || r.name || r; }).join(", ");
    var cols = (def.cols || []).map(function (r) { return r.field || r.name || r; }).join(", ");
    var vals = (def.values || []).map(function (v) {
      return (v.agg || "SUM") + "(" + (v.field || v.name || v) + ")";
    }).join(", ");
    var filters = (def.filters || []).map(function (f) {
      return (f.field || f.name) + " " + (f.operator || "include") +
        ((f.values || []).length ? " " + f.values.join(",") : "");
    }).join("; ");
    return [rows && label("pivot-rows", "Rows") + ": " + rows,
      cols && label("pivot-cols", "Columns") + ": " + cols,
      vals && label("pivot-values", "Values") + ": " + vals,
      filters && label("pivot-filters", "Filters") + ": " + filters].filter(Boolean).join(" \u00b7 ");
  }

  function renderUndo(modal) {
    var state = modal.__pivotState;
    var box = modal.querySelector("#pivot-undo");
    if (!box) return;
    if (!state.lastDeleted) { box.innerHTML = ""; return; }
    box.innerHTML = '<div class="ss-pivot-undo" role="status">' +
      '<span>' + esc(label("pivot-deleted", "Deleted") + " " + state.lastDeleted.name) + "</span>" +
      '<button type="button" class="ss-pivot-link" data-pivot-undo="1">' +
      esc(label("action-undo", "Undo")) + "</button></div>";
  }

  function renderSaved(modal) {
    var state = modal.__pivotState;
    var box = modal.querySelector("#pivot-saved");
    if (!box) return;
    var sheet = currentSheet(modal);
    var entries = S.listEntries(sheet, state.source.sheetId);
    if (!entries.length) {
      box.innerHTML = '<div class="ss-pivot-empty">' +
        esc(label("pivot-no-saved", "No saved pivots in this workbook yet.")) + "</div>";
      renderUndo(modal);
      return;
    }
    box.innerHTML = entries.map(function (entry) {
      var src = (entry.source.worksheetName || ("#" + (entry.source.worksheetIndex + 1))) +
        "!" + (entry.source.range || "");
      var dest = entry.destination.worksheetName || ("#" + ((entry.destination.worksheetIndex || 0) + 1));
      var destIndex = typeof entry.destination.worksheetIndex === "number" ? entry.destination.worksheetIndex : "";
      return '<div class="ss-pivot-saved-item" role="listitem" data-pivot-saved-id="' + esc(entry.id) + '" ' +
        'data-pivot-saved-sheet="' + esc(destIndex) + '">' +
        '<div class="ss-pivot-saved-head"><button type="button" class="ss-pivot-saved-name" data-pivot-edit="' +
        esc(entry.id) + '">' + esc(entry.name || label("pivot-title", "Pivot Table")) + "</button>" +
        savedBadges(entry) + "</div>" +
        '<div class="ss-pivot-saved-meta">' + esc(src + " \u2192 " + dest +
          (entry.destination.startCell ? " @" + entry.destination.startCell : "")) + "</div>" +
        (savedDefSummary(entry) ? '<div class="ss-pivot-saved-def">' + esc(savedDefSummary(entry)) + "</div>" : "") +
        '<div class="ss-pivot-saved-actions">' +
        '<button type="button" data-pivot-edit="' + esc(entry.id) + '">' + esc(label("action-edit", "Edit")) + "</button>" +
        '<button type="button" data-pivot-refresh="' + esc(entry.id) + '">' + esc(label("action-refresh", "Refresh")) + "</button>" +
        '<button type="button" data-pivot-rename="' + esc(entry.id) + '">' + esc(label("action-rename", "Rename")) + "</button>" +
        '<button type="button" data-pivot-delete="' + esc(entry.id) + '">' + esc(label("action-delete", "Delete")) + "</button>" +
        "</div></div>";
    }).join("");
    renderUndo(modal);
  }

  function announceSheet(modal, outcome) {
    var state = modal.__pivotState;
    var sheet = outcome.sheet || currentSheet(modal);
    var count = sheet && sheet.worksheets ? sheet.worksheets.length : 0;
    var name = outcome.destinationName || (outcome.entry && outcome.entry.destination.worksheetName) ||
      label("pivot-title", "Pivot Table");
    var message = label("pivot-saved-ok", "Pivot saved in") + " \u2014 " + name +
      (count ? " (" + count + " " + label("pivot-sheets", "sheets") + ")" : "");
    if (outcome.staticCopy) message += " \u00b7 " + label("pivot-static-copy", "Static copy");
    if (state.definition) state.definition.id = outcome.entry ? outcome.entry.id : state.definition.id;
    D.setStatus(modal, message, false);
    S.notify(message, false);
  }

  function commitFromDialog(modal) {
    var state = modal.__pivotState;
    if (!state || state.busy) return Promise.resolve(null);
    if (D.isStale(modal)) {
      D.setStatus(modal, D.staleMessage(), true);
      return Promise.resolve(null);
    }
    var sheet = currentSheet(modal);
    var liveSource = S.sourceWorksheetFor(sheet, state.source);
    if (liveSource) {
      state.source.sheet = sheet;
      state.source.worksheet = liveSource;
      state.source.worksheetIndex = S.worksheetIndexByName(sheet, liveSource.name);
      state.source.worksheetName = liveSource.name;
      state.source.version = sheet.version || state.source.version;
    }
    var rangeInput = modal.querySelector('[name="source_range"]');
    var rangeText = rangeInput ? rangeInput.value.trim() : state.rangeText;
    var bounds = F.parseRange(rangeText);
    if (!bounds) {
      D.setStatus(modal, label("pivot-invalid-range", "Enter a valid range such as A1:D4."), true);
      return Promise.resolve(null);
    }
    state.rangeText = rangeText;
    state.bounds = bounds;
    state.fields = F.extractFields(state.source.worksheet, bounds);
    var rec = F.reconcile(state.definition, state.fields);
    state.definition = rec.definition;
    state.invalidated = rec.invalidated;
    if (window.SheetPivotDialogUI) {
      window.SheetPivotDialogUI.renderFieldList(modal);
      window.SheetPivotDialogUI.renderZones(modal);
      window.SheetPivotDialogUI.renderInvalidated(modal);
    }
    var estimate = F.estimate(state.source.worksheet, bounds, state.definition, state.fields);
    state.lastEstimate = estimate;
    if (!estimate.ok) {
      D.setStatus(modal, estimate.message, true);
      if (window.SheetPivotDialogUI) window.SheetPivotDialogUI.renderEstimate(modal, { estimate: estimate });
      return Promise.resolve(null);
    }
    if (!state.definition.values.length) {
      D.setStatus(modal, label("pivot-need-value", "Choose at least one value field."), true);
      return Promise.resolve(null);
    }
    var nameInput = modal.querySelector("[data-pivot-name]");
    if (nameInput) state.name = nameInput.value.trim();
    state.definition.name = state.name;
    var dest = state.destination;
    if (dest.type === "existing") {
      if (!F.parseRef(dest.startCell || "A1")) {
        D.setStatus(modal, label("pivot-bad-location", "Enter a valid start cell such as A1."), true);
        return Promise.resolve(null);
      }
      var sheets = sheet && Array.isArray(sheet.worksheets) ? sheet.worksheets : [];
      var target = sheets[dest.worksheetIndex];
      if (!target) {
        D.setStatus(modal, label("pivot-dest-missing", "Choose an existing worksheet."), true);
        return Promise.resolve(null);
      }
      dest.worksheetName = target.name;
      var rect = targetRect(state.result, state);
      if (rangeHasData(target, dest.startCell, rect.height, rect.width) && !dest.overwrite) {
        D.setStatus(modal, label("pivot-overwrite-required",
          "The destination contains data. Enable overwrite or choose another location."), true);
        renderDestination(modal);
        return Promise.resolve(null);
      }
    }
    var source = Object.assign({}, state.source, {
      sheet: state.source.sheet, worksheet: state.source.worksheet,
      worksheetIndex: state.source.worksheetIndex, worksheetName: state.source.worksheetName,
      sheetId: state.source.sheetId, range: rangeText, version: state.source.version,
    });
    state.busy = true;
    renderDestination(modal);
    D.setStatus(modal, label("pivot-saving", "Saving pivot\u2026"), false);
    var editing = state.editingEntry;
    var action = Promise.resolve().then(function () {
      return editing
        ? S.updateEntry(editing, source, state.definition, dest, { name: state.name, preserveFormatting: true })
        : S.sendCommit("insert", source, state.definition, dest, { name: state.name, preserveFormatting: true });
    });
    return action.then(function (outcome) {
      state.busy = false;
      state.editingEntry = outcome.entry || editing;
      state.definition = outcome.entry && outcome.entry.definition ? outcome.entry.definition : state.definition;
      state.name = outcome.entry && outcome.entry.name ? outcome.entry.name : state.name;
      state.destination = outcome.entry && outcome.entry.destination ?
        Object.assign({}, state.destination, outcome.entry.destination, { type: "existing", overwrite: true }) :
        state.destination;
      var latest = currentSheet(modal);
      var rebound = S.sourceWorksheetFor(latest, state.source);
      if (rebound) {
        state.source.sheet = latest; state.source.worksheet = rebound;
        state.source.worksheetIndex = S.worksheetIndexByName(latest, rebound.name);
        state.source.worksheetName = rebound.name;
        state.source.version = latest.version || state.source.version;
        state.source.sheetId = latest.id || state.source.sheetId;
        modal.__pivotSource.sheet = latest; modal.__pivotSource.worksheet = rebound;
        modal.__pivotSource.worksheetIndex = state.source.worksheetIndex;
        modal.__pivotSource.worksheetName = rebound.name;
        modal.__pivotSource.version = state.source.version;
        modal.__pivotSource.sheetId = state.source.sheetId;
      }
      announceSheet(modal, outcome);
      renderDestination(modal);
      renderSaved(modal);
      D.renderAll(modal);
      return outcome;
    }, function (error) {
      state.busy = false;
      var msg = label("pivot-save-failed", "Could not save the pivot: ") +
        (error && error.message ? error.message : error);
      if (error && error.code === "pivot_source_changed") msg = D.staleMessage();
      D.setStatus(modal, msg, true);
      S.notify(msg, true);
      renderDestination(modal);
      renderSaved(modal);
      return { ok: false, error: error, message: msg };
    });
  }

  function runSavedAction(modal, action, doneText, errorPrefix) {
    var state = modal.__pivotState;
    if (!state || state.busy) return Promise.resolve(null);
    state.busy = true;
    renderDestination(modal);
    D.setStatus(modal, label("pivot-working", "Working\u2026"), false);
    var promise = Promise.resolve().then(function () {
      return typeof action === "function" ? action() : action;
    });
    return promise.then(function (result) {
      state.busy = false;
      renderDestination(modal);
      if (doneText) D.setStatus(modal, doneText(result), false);
      renderSaved(modal);
      return result;
    }, function (error) {
      state.busy = false;
      renderDestination(modal);
      var msg = errorPrefix + (error && error.message ? error.message : error);
      D.setStatus(modal, msg, true);
      S.notify(msg, true);
      renderSaved(modal);
      return { ok: false, error: error, message: msg };
    });
  }

  function handleSavedClick(modal, target) {
    var state = modal.__pivotState;
    if (!state || state.busy) return;
    var edit = target.closest("[data-pivot-edit]");
    if (edit) {
      var entry = findEntry(modal, edit.getAttribute("data-pivot-edit"));
      if (entry) D.open({ edit: entry });
      return;
    }
    var rename = target.closest("[data-pivot-rename]");
    if (rename) {
      var rentry = findEntry(modal, rename.getAttribute("data-pivot-rename"));
      if (!rentry) return;
      var opened = D.open({ edit: rentry });
      var input = opened && opened.querySelector("[data-pivot-name]");
      if (input && input.focus) { input.focus(); if (input.select) input.select(); }
      return;
    }
    var refresh = target.closest("[data-pivot-refresh]");
    if (refresh) {
      var fentry = findEntry(modal, refresh.getAttribute("data-pivot-refresh"));
      if (!fentry) return;
      if (fentry.sourceMissing) {
        D.setStatus(modal, label("pivot-source-missing", "The pivot source worksheet is no longer available."), true);
        return;
      }
      runSavedAction(modal, function () { return S.refreshEntry(fentry, currentSheet(modal)); },
        function () { return label("pivot-refreshed", "Pivot refreshed in place:") + " " + fentry.name; },
        label("pivot-refresh-failed", "Could not refresh the pivot: "));
      return;
    }
    var del = target.closest("[data-pivot-delete]");
    if (del) {
      var dentry = findEntry(modal, del.getAttribute("data-pivot-delete"));
      if (!dentry) return;
      runSavedAction(modal, function () { return S.deleteEntry(dentry, currentSheet(modal)); },
        function (outcome) { state.lastDeleted = dentry; renderUndo(modal); return label("pivot-deleted", "Deleted") + " " + dentry.name; },
        label("pivot-delete-failed", "Could not delete the pivot: "));
      return;
    }
    var undo = target.closest("[data-pivot-undo]");
    if (undo && state.lastDeleted) {
      var restore = state.lastDeleted;
      runSavedAction(modal, function () { return S.restoreEntry(restore, currentSheet(modal)); },
        function () { state.lastDeleted = null; renderUndo(modal); return label("pivot-restored", "Restored") + " " + restore.name; },
        label("pivot-restore-failed", "Could not restore the pivot: "));
    }
  }

  window.SheetPivotSavedUI = {
    renderSaved: renderSaved,
    renderDestination: renderDestination,
    commitFromDialog: commitFromDialog,
    handleClick: function (modal, target) {
      if (target && target.closest && target.closest("[data-pivot-saved] , [data-pivot-undo]")) {
        handleSavedClick(modal, target);
      } else if (target && target.closest && target.closest("[data-pivot-edit],[data-pivot-refresh],[data-pivot-delete],[data-pivot-rename],[data-pivot-undo]")) {
        handleSavedClick(modal, target);
      }
    },
    targetRect: targetRect,
    rangeHasData: rangeHasData,
  };

  window.GBSheetPivotOpen = function (opts) {
    return D.open(opts || {});
  };
})();
