"use strict";

/*
 * #3798 — read-only matching for Sheet Find.
 *
 * Nothing in this file writes until a caller explicitly asks for replace() or
 * replaceAll(). Typing, Enter, arrows and Esc only change the selected match.
 * The panel in 20b_find_replace_panel.js binds these commands to controls.
 */
(function () {
  var options = { matchCase: false };
  var state = {
    matches: [],
    index: -1,
    currentMatch: null,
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
    if (D && typeof D.getActiveSheetInstance === "function") return D.getActiveSheetInstance();
    return null;
  }

  function gridOf(inst) {
    if (inst && inst.grid) return inst.grid;
    return window.SheetVirtualGrid || null;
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
      var rest = (n - 1) % 26;
      name = String.fromCharCode(65 + rest) + name;
      n = Math.floor((n - 1) / 26);
    }
    return name;
  }

  function parseKey(key) {
    var text = String(key);
    var a1 = text.match(/^([A-Za-z]+)(\d+)$/);
    if (a1) {
      var col = 0;
      var letters = a1[1].toUpperCase();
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
    if (cell.value !== undefined && cell.value !== null) return String(cell.value);
    if (cell.v !== undefined && cell.v !== null) return String(cell.v);
    return "";
  }

  // Formula results and typed numbers stay visible for navigation but cannot
  // be overwritten by a text replacement.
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

  // The grid stores "row,col"; snapshots may still carry A1 keys. Normalize
  // once so a match always addresses the same logical cell.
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

  function literals(text, needle, matchCase) {
    var spans = [];
    if (!needle) return spans;
    var haystack = matchCase ? text : text.toLocaleLowerCase();
    var probe = matchCase ? needle : needle.toLocaleLowerCase();
    if (!probe) return spans;
    var from = 0;
    while (from <= haystack.length) {
      var at = haystack.indexOf(probe, from);
      if (at < 0) break;
      spans.push({ start: at, end: at + probe.length });
      from = at + Math.max(probe.length, 1);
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
      if (pa.row !== pb.row) return pa.row - pb.row;
      return pa.col - pb.col;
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
    var count = 0;
    matches.forEach(function (match) {
      if (seen[match.key]) return;
      seen[match.key] = true;
      count += 1;
    });
    return count;
  }

  function report(text) {
    state.statusText = text;
    if (typeof state.onStatus === "function") state.onStatus(text);
  }

  function renderStatus() {
    if (!state.query || !state.query.value) {
      report(t("docs-find-enter-term", "Enter text to find"));
      return;
    }
    if (!state.matches.length) {
      report(t("docs-nav-no-results", "No matches"));
      return;
    }
    var text = t("docs-find-matches", "{$n} matches", { n: state.matches.length }) +
      " · " + t("sheet-fill-cells", "{count} cells", { count: uniqueCells(state.matches) });
    if (state.currentMatch) text += " · " + state.currentMatch.ref;
    report(text);
  }

  // Read-only: rebuilds the hit list and never touches a cell.
  function scan() {
    state.matches = collect(activeInstance());
    state.index = -1;
    state.currentMatch = null;
    renderStatus();
    return state.matches.length;
  }

  function select(match) {
    if (!match) return;
    state.currentMatch = match;
    var inst = activeInstance();
    if (window.SheetAdvanced && typeof window.SheetAdvanced.setRange === "function") {
      window.SheetAdvanced.setRange(match.row, match.col, match.row, match.col);
    } else {
      var grid = gridOf(inst);
      if (grid && typeof grid.selectCell === "function") grid.selectCell(match.row, match.col);
    }
    renderStatus();
  }

  // Read-only navigation. delta=1 next, -1 previous. Wraps within the sheet.
  function go(delta) {
    if (!state.matches.length && state.query && state.query.value) scan();
    if (!state.matches.length) {
      renderStatus();
      return false;
    }
    if (state.index < 0 && delta < 0) state.index = 0;
    state.index = (state.index + delta + state.matches.length) % state.matches.length;
    select(state.matches[state.index]);
    return true;
  }

  function sameMatch(a, b) {
    return !!a && !!b && a.key === b.key && a.start === b.start && a.end === b.end && a.value === b.value;
  }

  // #3893 — a Replace All reply can arrive after the author switched to another
  // workbook. Capture the owner before the first request and apply the reply to
  // that owner's grid, never to whatever happens to be active when it resolves.
  function captureOwner() {
    var instance = activeInstance();
    if (!instance) return null;
    return {
      instance: instance,
      windowId: instance.windowId || null,
      sheetId: (instance.loadedSheet && instance.loadedSheet.id) || instance.sheetId || null,
      worksheetIndex: typeof instance.worksheetIndex === "number" ? instance.worksheetIndex : 0,
      grid: gridOf(instance),
    };
  }

  // The captured window must still be the same workbook and worksheet, and its
  // cell cache must not have been swapped, before a late reply may touch it.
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

  function writeChange(change, owner) {
    var bound = owner || captureOwner();
    var api = window.SheetAPI || (window.SheetCore && window.SheetCore.api && window.SheetCore.api());
    if (!api || typeof api.updateCell !== "function" || !bound) {
      return Promise.reject(new Error(t("status-error", "Error")));
    }
    return Promise.resolve(api.updateCell(change.ref, change.after, bound.instance)).then(function (result) {
      if (result && result.success === false) throw new Error(result.error || t("status-error", "Error"));
      // A reply whose owner window/worksheet is gone is discarded: the server
      // write stays with the captured workbook and no other cache is touched.
      applyLocal(change, bound);
      return result;
    });
  }

  function replacementValue() {
    return state.replacement && state.replacement.value != null ? String(state.replacement.value) : "";
  }

  // Explicit action: only the highlighted occurrence is written.
  function replaceCurrent() {
    var target = state.currentMatch;
    if (!target) {
      report(t("docs-find-no-preview", "No matches to preview"));
      return Promise.resolve(false);
    }
    var owner = captureOwner();
    var matches = collect(owner ? owner.instance : activeInstance());
    var current = null;
    matches.forEach(function (candidate) {
      if (!current && sameMatch(target, candidate)) current = candidate;
    });
    if (!current) {
      state.matches = matches;
      state.index = -1;
      state.currentMatch = null;
      renderStatus();
      report(t("docs-nav-no-results", "No matches"));
      return Promise.resolve(false);
    }
    var replacement = replacementValue();
    var change = {
      key: current.key,
      ref: current.ref,
      before: current.value,
      after: current.value.slice(0, current.start) + replacement + current.value.slice(current.end),
    };
    return writeChange(change, owner).then(function () {
      if (owner && activeInstance() === owner.instance && ownerLive(owner)) {
        scan();
        report(t("docs-find-replaced", "Replaced {$n} occurrences", { n: 1 }));
      }
      return true;
    }, function (error) {
      if (!owner || activeInstance() === owner.instance) {
        report(error && error.message ? error.message : t("status-error", "Error"));
      }
      return false;
    });
  }

  // Explicit action: separate control, confirmed when more than one cell changes.
  function replaceAll() {
    var owner = captureOwner();
    var matches = collect(owner ? owner.instance : activeInstance());
    state.matches = matches;
    state.index = -1;
    state.currentMatch = null;
    if (!matches.length) {
      renderStatus();
      return Promise.resolve(false);
    }
    var cells = uniqueCells(matches);
    var replacement = replacementValue();
    if (cells > 1) {
      var prompt = t("docs-find-replace-all", "Replace all") + " · " +
        t("docs-find-matches", "{$n} matches", { n: matches.length }) + " · " +
        t("sheet-fill-cells", "{count} cells", { count: cells });
      if (typeof window.confirm !== "function" || !window.confirm(prompt)) {
        renderStatus();
        return Promise.resolve(false);
      }
    }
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
      return { key: key, ref: group.ref, before: group.value, after: after };
    });
    var undo = window.SheetUndo;
    if (undo && typeof undo.beforeBulk === "function") {
      undo.beforeBulk(t("docs-find-replace-all", "Replace all"), changes.map(function (change) { return change.key; }));
    }
    return Promise.all(changes.map(function (change) { return writeChange(change, owner); })).then(function () {
      var stillOwner = !!owner && activeInstance() === owner.instance && ownerLive(owner);
      if (undo && typeof undo.recordBulk === "function") {
        // The undo snapshot reads the currently active grid: only record while
        // the captured owner is still active, otherwise drop the bulk entry
        // instead of capturing the other workbook.
        if (stillOwner) undo.recordBulk();
        else if (typeof undo.cancelBulk === "function") undo.cancelBulk();
      }
      if (stillOwner) {
        scan();
        report(t("docs-find-replaced", "Replaced {$n} occurrences", { n: matches.length }));
      }
      return true;
    }, function (error) {
      if (undo && typeof undo.cancelBulk === "function") undo.cancelBulk();
      if (!owner || activeInstance() === owner.instance) {
        report(error && error.message ? error.message : t("status-error", "Error"));
      }
      return false;
    });
  }

  function reset() {
    state.matches = [];
    state.index = -1;
    state.currentMatch = null;
    state.form = null;
    state.query = null;
    state.replacement = null;
    state.statusText = "";
    state.onStatus = null;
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
