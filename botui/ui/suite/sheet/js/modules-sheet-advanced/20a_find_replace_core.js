"use strict";

/*
 * #3798 — read-only matching for Sheet Find. Nothing here writes until a
 * caller explicitly asks for replace() or replaceAll(); typing, Enter, arrows
 * and Esc only change the selected match. 20c_find_replace_panel.js binds them.
 */
(function () {
  var options = { matchCase: false };
  var state = {
    matches: [], index: -1, currentMatch: null,
    form: null,
    query: null,
    replacement: null,
    statusText: "",
    onStatus: null,
  };

  function t(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback == null ? key : fallback;
    var value = window.gbT(key, fallback, params || {});
    return value == null ? (fallback == null ? key : fallback) : String(value);
  }

  function activeInstance() {
    var D = window.SheetDefaults;
    return D && typeof D.getActiveSheetInstance === "function" ? D.getActiveSheetInstance() : null;
  }

  function gridOf(inst) {
    return (inst && inst.grid) || window.SheetVirtualGrid || null;
  }

  function worksheetOf(inst) {
    var book = (inst && inst.loadedSheet) || window.__LOADED_SHEET;
    if (!book || !book.worksheets) return null;
    var index = inst && typeof inst.worksheetIndex === "number" ? inst.worksheetIndex : 0;
    return book.worksheets[index] || book.worksheets[0] || null;
  }

  function colName(index) {
    var n = index + 1;
    var name = "";
    while (n > 0) {
      name = String.fromCharCode(65 + ((n - 1) % 26)) + name;
      n = Math.floor((n - 1) / 26);
    }
    return name;
  }

  function parseKey(key) {
    var text = String(key);
    var a1 = text.match(/^([A-Za-z]+)(\d+)$/);
    if (a1) {
      var col = 0, letters = a1[1].toUpperCase();
      for (var i = 0; i < letters.length; i += 1) col = col * 26 + (letters.charCodeAt(i) - 64);
      return { row: parseInt(a1[2], 10) - 1, col: col - 1 };
    }
    var pair = text.match(/^(\d+),(\d+)$/);
    if (!pair) return null;
    return { row: parseInt(pair[1], 10), col: parseInt(pair[2], 10) };
  }

  function refOf(row, col) {
    return colName(col) + String(row + 1);
  }

  function cellText(cell) {
    if (!cell) return "";
    var value = cell.value !== undefined && cell.value !== null ? cell.value : cell.v;
    return value !== undefined && value !== null ? String(value) : "";
  }

  // Formula results and typed numbers stay visible but are not replaceable.
  function isReplaceable(cell) {
    if (!cell) return false;
    if (cell.formula || cell.f) return false;
    var typed = cell.typed;
    if (typeof typed === "number" || typeof typed === "boolean") return false;
    if (typed && typeof typed === "object") {
      if (typed.Number !== undefined || typed.Bool !== undefined || typed.Error !== undefined) return false;
    }
    return true;
  }

  // The grid stores "row,col"; snapshots may carry A1 keys. Normalize once.
  function cellsIn(inst) {
    var cells = {};
    var grid = gridOf(inst);
    if (grid && grid.cells && typeof grid.cells.forEach === "function") {
      grid.cells.forEach(function (cell, key) {
        var pos = parseKey(key);
        if (!pos) return;
        cells[pos.row + "," + pos.col] = cell;
      });
    }
    var ws = worksheetOf(inst);
    if (ws && ws.data) {
      Object.keys(ws.data).forEach(function (key) {
        var pos = parseKey(key);
        if (!pos) return;
        var normalized = pos.row + "," + pos.col;
        if (!Object.prototype.hasOwnProperty.call(cells, normalized)) cells[normalized] = ws.data[key];
      });
    }
    return cells;
  }

  // #3894 — search the original string. Folding İ/ß can change the string
  // length, so offsets taken from a lowercased copy sliced neighbouring
  // characters. An escaped literal regex matches by code point and reports
  // original indices in both match modes.
  function literals(text, needle, matchCase) {
    var spans = [];
    if (!needle) return spans;
    var escaped = needle.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    var pattern = new RegExp(escaped, matchCase ? "gu" : "giu");
    var match;
    while ((match = pattern.exec(text)) !== null) {
      spans.push({ start: match.index, end: match.index + match[0].length });
    }
    return spans;
  }

  function collect(inst) {
    var query = state.query ? state.query.value : "";
    var matches = [];
    if (!query) return matches;
    var cells = cellsIn(inst);
    Object.keys(cells).sort(function (a, b) {
      var pa = parseKey(a);
      var pb = parseKey(b);
      return pa.row - pb.row || pa.col - pb.col;
    }).forEach(function (key) {
      var cell = cells[key];
      if (!isReplaceable(cell)) return;
      var text = cellText(cell);
      if (!text) return;
      var pos = parseKey(key);
      literals(text, query, options.matchCase).forEach(function (span) {
        matches.push({
          key: key,
          row: pos.row,
          col: pos.col,
          ref: refOf(pos.row, pos.col),
          start: span.start,
          end: span.end,
          value: text,
        });
      });
    });
    return matches;
  }

  function uniqueCells(matches) {
    var seen = {};
    matches.forEach(function (match) { seen[match.key] = true; });
    return Object.keys(seen).length;
  }

  function report(text) {
    state.statusText = text;
    if (typeof state.onStatus === "function") state.onStatus(text);
  }

  function renderStatus() {
    if (!state.query || !state.query.value) return report(t("docs-find-enter-term", "Enter text to find"));
    if (!state.matches.length) return report(t("docs-nav-no-results", "No matches"));
    var text = t("docs-find-matches", "{$n} matches", { n: state.matches.length }) +
      " · " + t("sheet-fill-cells", "{count} cells", { count: uniqueCells(state.matches) });
    if (state.currentMatch) text += " · " + state.currentMatch.ref;
    report(text);
  }

  // Read-only: rebuilds the hit list and never touches a cell.
  function scan() {
    state.matches = collect(activeInstance()); state.index = -1; state.currentMatch = null;
    renderStatus();
    return state.matches.length;
  }

  function select(match) {
    if (!match) return;
    state.currentMatch = match;
    if (window.SheetAdvanced && typeof window.SheetAdvanced.setRange === "function") {
      window.SheetAdvanced.setRange(match.row, match.col, match.row, match.col);
    } else {
      var grid = gridOf(activeInstance());
      if (grid && typeof grid.selectCell === "function") grid.selectCell(match.row, match.col);
    }
    renderStatus();
  }

  // Read-only navigation. delta=1 next, -1 previous. Wraps within the sheet.
  function go(delta) {
    if (!state.matches.length && state.query && state.query.value) scan();
    if (!state.matches.length) { renderStatus(); return false; }
    if (state.index < 0 && delta < 0) state.index = 0;
    state.index = (state.index + delta + state.matches.length) % state.matches.length;
    select(state.matches[state.index]);
    return true;
  }

  function sameMatch(a, b) {
    return !!a && !!b && a.key === b.key && a.start === b.start && a.end === b.end && a.value === b.value;
  }

  // #3893 — capture the owner before the first request and apply every reply
  // to that owner's grid, never to whatever is active when it resolves.
  function captureOwner() {
    var instance = activeInstance();
    if (!instance) return null;
    return {
      instance: instance, windowId: instance.windowId || null,
      sheetId: (instance.loadedSheet && instance.loadedSheet.id) || instance.sheetId || null,
      worksheetIndex: typeof instance.worksheetIndex === "number" ? instance.worksheetIndex : 0,
      grid: gridOf(instance),
    };
  }

  // The captured workbook/worksheet and its cell cache must still be live.
  function ownerLive(owner) {
    if (!owner || !owner.instance || !owner.grid) return false;
    var reg = window.__SHEET_INSTANCES__ || {};
    if (owner.windowId && reg[owner.windowId] && reg[owner.windowId] !== owner.instance) return false;
    if (owner.instance.body && owner.instance.body.isConnected === false) return false;
    if (owner.instance.grid && owner.instance.grid !== owner.grid) return false;
    var sheetId = (owner.instance.loadedSheet && owner.instance.loadedSheet.id) || owner.instance.sheetId || null;
    if (owner.sheetId && sheetId && String(owner.sheetId) !== String(sheetId)) return false;
    var index = typeof owner.instance.worksheetIndex === "number" ? owner.instance.worksheetIndex : 0;
    return index === owner.worksheetIndex;
  }

  function applyLocal(change, owner) {
    if (!ownerLive(owner)) return false;
    var grid = owner.grid;
    if (!grid.cells || typeof grid.cells.set !== "function") return false;
    var cell = grid.cells.get(change.key) || {};
    cell.value = change.after;
    delete cell.v;
    delete cell.typed;
    grid.cells.set(change.key, cell);
    grid.lastRenderedRange = null;
    if (typeof grid.requestRange === "function") grid.requestRange();
    return true;
  }

  // #3901 — the writer reports three refusals: `{ok:false, stale:true}` from
  // the version guard, `null` from a local validation refusal, and
  // `{ok:false, queued:true}` offline. Only `success:true` is applied.
  function classify(result) {
    if (!result) return "rejected";
    if (result.queued) return "pending";
    if (result.stale) return "conflict";
    return result.success === true ? "committed" : "rejected";
  }

  function beforeCellFor(owner, key) {
    var grid = owner && owner.grid;
    var cell = grid && grid.cells && typeof grid.cells.get === "function" ? grid.cells.get(key) : null;
    return cell ? Object.assign({}, cell) : null;
  }

  // Put the pre-replace cell back, but never over a value that changed while
  // the request was in flight (a peer or a newer local edit wins).
  function restoreLocal(change, owner) {
    if (!ownerLive(owner)) return false;
    var grid = owner.grid;
    if (!grid.cells || typeof grid.cells.set !== "function") return false;
    var current = grid.cells.get(change.key);
    if (current && change.after != null && String(current.value) !== String(change.after)) return false;
    if (change.beforeCell) grid.cells.set(change.key, change.beforeCell);
    else if (typeof grid.cells.delete === "function") grid.cells.delete(change.key);
    grid.lastRenderedRange = null;
    if (typeof grid.requestRange === "function") grid.requestRange();
    return true;
  }

  // Resolve a reply to an outcome without touching the grid: the caller
  // classifies every reply before it repaints.
  function writeChange(change, owner) {
    var bound = owner || captureOwner();
    var api = window.SheetAPI || (window.SheetCore && window.SheetCore.api && window.SheetCore.api());
    if (!api || typeof api.updateCell !== "function" || !bound) {
      return Promise.resolve({ change: change, owner: bound, outcome: "rejected" });
    }
    return Promise.resolve(api.updateCell(change.ref, change.after, bound.instance)).then(function (result) {
      return { change: change, owner: bound, outcome: classify(result), result: result };
    }, function (error) {
      return { change: change, owner: bound, outcome: "rejected", error: error };
    });
  }

  // Committed/queued writes show their value; refused/conflicting ones restore.
  function applyOutcome(entry) {
    if (!entry) return "rejected";
    var show = entry.outcome === "committed" || entry.outcome === "pending";
    (show ? applyLocal : restoreLocal)(entry.change, entry.owner);
    return entry.outcome;
  }

  function rejectText(entry) {
    var result = entry && entry.result;
    var error = entry && entry.error;
    var message = (result && result.error) || (error && error.message);
    if (entry && entry.outcome === "pending") {
      return t("sheet-find-pending", "{count} cell(s) waiting for network", { count: 1 });
    }
    if (message) return String(message);
    return t("sheet-find-rejected", "{count} cell(s) rejected", { count: 1 });
  }

  function replacementValue() {
    return state.replacement && state.replacement.value != null ? String(state.replacement.value) : "";
  }

  // Explicit action: only the highlighted occurrence is written.
  function replaceCurrent() {
    var target = state.currentMatch;
    if (!target) {
      report(t("docs-find-no-preview", "No matches to preview")); return Promise.resolve(false);
    }
    var owner = captureOwner();
    var matches = collect(owner ? owner.instance : activeInstance());
    var current = matches.filter(function (candidate) { return sameMatch(target, candidate); })[0] || null;
    if (!current) {
      state.matches = matches; state.index = -1; state.currentMatch = null;
      renderStatus(); report(t("docs-nav-no-results", "No matches")); return Promise.resolve(false);
    }
    var replacement = replacementValue();
    var change = {
      key: current.key, ref: current.ref, before: current.value,
      beforeCell: beforeCellFor(owner, current.key), spans: 1,
      after: current.value.slice(0, current.start) + replacement + current.value.slice(current.end),
    };
    return writeChange(change, owner).then(function (entry) {
      var committed = applyOutcome(entry) === "committed";
      if (owner && activeInstance() === owner.instance && ownerLive(owner)) {
        if (committed) {
          scan();
          report(t("docs-find-replaced", "Replaced {$n} occurrences", { n: 1 }));
        } else {
          report(rejectText(entry));
        }
      }
      return committed;
    });
  }

  // Explicit action: separate control, confirmed when more than one cell changes.
  function performReplaceAll(owner, matches, replacement) {
    var grouped = {};
    matches.forEach(function (match) {
      if (!grouped[match.key]) grouped[match.key] = { ref: match.ref, key: match.key, value: match.value, spans: [] };
      grouped[match.key].spans.push({ start: match.start, end: match.end });
    });
    var changes = Object.keys(grouped).map(function (key) {
      var group = grouped[key];
      var after = group.value;
      group.spans.slice().sort(function (a, b) { return b.start - a.start; }).forEach(function (span) {
        after = after.slice(0, span.start) + replacement + after.slice(span.end);
      });
      return {
        key: key, ref: group.ref, before: group.value,
        beforeCell: beforeCellFor(owner, key),
        spans: group.spans.length, after: after,
      };
    });
    var undo = window.SheetUndo;
    if (undo && typeof undo.beforeBulk === "function") {
      undo.beforeBulk(t("docs-find-replace-all", "Replace all"), changes.map(function (change) { return change.key; }));
    }
    return Promise.allSettled(changes.map(function (change) { return writeChange(change, owner); })).then(function (settled) {
      // Classify and apply every reply before the summary is built, so a
      // refusal in the middle never leaves a changed cell or a replaced count.
      var summary = { committed: 0, replaced: 0, rejected: 0, pending: 0 };
      settled.forEach(function (reply) {
        var entry = reply.status === "fulfilled" ? reply.value : { outcome: "rejected", error: reply.reason };
        var outcome = applyOutcome(entry);
        if (outcome === "committed") {
          summary.committed += 1;
          summary.replaced += (entry.change && entry.change.spans) || 1;
        } else if (outcome === "pending") summary.pending += 1;
        else summary.rejected += 1;
      });
      var stillOwner = !!owner && activeInstance() === owner.instance && ownerLive(owner);
      if (undo && typeof undo.recordBulk === "function") {
        // The undo snapshot reads the currently active grid: record only real
        // edits while the captured owner is still active, otherwise drop the
        // bulk entry instead of capturing the other workbook.
        if (stillOwner && summary.committed) undo.recordBulk();
        else if (typeof undo.cancelBulk === "function") undo.cancelBulk();
      }
      if (stillOwner) {
        scan();
        var text = t("docs-find-replaced", "Replaced {$n} occurrences", { n: summary.replaced });
        if (summary.pending) text += " · " + t("sheet-find-pending", "{count} cell(s) waiting for network", { count: summary.pending });
        if (summary.rejected) text += " · " + t("sheet-find-rejected", "{count} cell(s) rejected", { count: summary.rejected });
        report(text);
      }
      return summary.committed > 0 && !summary.rejected && !summary.pending;
    });
  }

  function replaceAll() {
    var owner = captureOwner(), matches = collect(owner ? owner.instance : activeInstance());
    state.matches = matches; state.index = -1; state.currentMatch = null;
    if (!matches.length) { renderStatus(); return Promise.resolve(false); }
    var cells = uniqueCells(matches), replacement = replacementValue();
    if (cells <= 1) return performReplaceAll(owner, matches, replacement);
    var message = t("docs-find-replace-all", "Replace all") + " · " +
      t("docs-find-matches", "{$n} matches", { n: matches.length }) + " · " + t("sheet-fill-cells", "{count} cells", { count: cells });
    if (!window.GBModal || typeof window.GBModal.confirm !== "function") {
      renderStatus();
      return Promise.resolve(false);
    }
    return window.GBModal.confirm(message).then(function (answer) {
      if (answer === true) return performReplaceAll(owner, matches, replacement);
      renderStatus();
      return false;
    }, function () { renderStatus(); return false; });
  }

  function reset() {
    state.matches = [];
    state.index = -1;
    state.currentMatch = null;
    state.form = state.query = state.replacement = state.onStatus = null;
    state.statusText = "";
  }

  window.GBSheetFindCore = {
    state: state,
    options: options,
    t: t,
    activeInstance: activeInstance,
    gridOf: gridOf,
    worksheetOf: worksheetOf,
    refOf: refOf,
    cellsIn: cellsIn,
    collect: collect,
    uniqueCells: uniqueCells,
    scan: scan,
    go: go,
    replace: replaceCurrent,
    replaceAll: replaceAll,
    reset: reset,
  };
})();
