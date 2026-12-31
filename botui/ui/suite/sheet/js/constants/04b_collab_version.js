"use strict";

/**
 * Sheet version cursor (#3208).
 *
 * The server stamps every accepted cell write with a sheet-wide `seq`. This
 * module keeps the last `seq` this browser applied (`cursor`), sends it with a
 * write, applies remote ops exactly once, and surfaces a rejected (stale) write
 * with keep-mine / take-theirs / merge instead of dropping the edit.
 */
(function (window) {
  var cursors = {};
  var applied = {};
  var staleDocs = {};
  var banner = null;

  function interpolate(text, params) {
    if (text === null || text === undefined) return "";
    var out = String(text);
    if (!params || typeof params !== "object") return out;
    Object.keys(params).forEach(function (name) {
      var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      var value = params[name] === null || params[name] === undefined ? "" : String(params[name]);
      out = out.replace(new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"), function () { return value; });
    });
    return out;
  }
  function T(key, fallback, params) {
    var text = fallback;
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      text = window.SheetI18n.t(key, fallback, params);
    } else if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params);
    }
    if (text === null || text === undefined || text === "" || text === key) text = fallback;
    return interpolate(text, params);
  }
  function docKey(docId) { return docId || "current"; }

  function cursor(docId) {
    return cursors[docKey(docId)] || 0;
  }
  function observe(docId, seq) {
    if (typeof seq !== "number" || !isFinite(seq)) return;
    var key = docKey(docId);
    if (seq > (cursors[key] || 0)) cursors[key] = seq;
  }
  function reset(docId, seq) {
    var key = docKey(docId);
    cursors[key] = typeof seq === "number" && isFinite(seq) ? seq : 0;
    applied[key] = {};
    delete staleDocs[key];
  }
  function hasCursor(docId) {
    return Object.prototype.hasOwnProperty.call(cursors, docKey(docId));
  }
  function markStale(docId) { staleDocs[docKey(docId)] = true; }
  function isStale(docId) { return staleDocs[docKey(docId)] === true; }

  function seenSeq(docId, key) {
    var map = applied[docKey(docId)];
    return (map && map[key]) || 0;
  }
  function markApplied(docId, key, seq) {
    var doc = docKey(docId);
    if (!applied[doc]) applied[doc] = {};
    if (!seq || seq > (applied[doc][key] || 0)) applied[doc][key] = seq;
  }

  function cellOf(msg) {
    if (!msg) return null;
    var payload = msg.payload || {};
    var row = msg.row !== undefined && msg.row !== null ? msg.row : payload.row;
    var col = msg.col !== undefined && msg.col !== null ? msg.col : payload.col;
    if (row === undefined || row === null || col === undefined || col === null) return null;
    var value = msg.content !== undefined && msg.content !== null ? msg.content : msg.value;
    if (value === undefined || value === null) value = payload.value;
    var formula = msg.formula !== undefined ? msg.formula : payload.formula;
    var hasDisplay =
      (Object.prototype.hasOwnProperty.call(msg, "display_value") && msg.display_value !== undefined) ||
      (Object.prototype.hasOwnProperty.call(payload, "display_value") && payload.display_value !== undefined);
    var display = hasDisplay
      ? (msg.display_value !== undefined ? msg.display_value : payload.display_value)
      : null;
    var worksheet = msg.worksheet_index !== undefined && msg.worksheet_index !== null
      ? msg.worksheet_index : payload.worksheet_index;
    return {
      worksheet: worksheet === undefined || worksheet === null ? null : Number(worksheet),
      row: row,
      col: col,
      value: value === undefined || value === null ? "" : String(value),
      formula: formula === undefined || formula === null || formula === "" ? null : String(formula),
      hasDisplay: hasDisplay,
      displayValue: display === undefined || display === null ? "" : String(display),
      seq: typeof msg.seq === "number" ? msg.seq : 0
    };
  }

  /** The worksheet this grid is showing, when the grid knows its binding. */
  function activeWorksheet(grid) {
    var inst = grid && grid.instance;
    if (inst && typeof inst.worksheetIndex === "number") return inst.worksheetIndex;
    return null;
  }

  function refreshFormulaBar(grid) {
    if (!grid) return;
    if (window.SheetDefaults && typeof window.SheetDefaults.updateFormulaBar === "function") {
      window.SheetDefaults.updateFormulaBar(grid);
      return;
    }
    if (grid.selectedRow == null || grid.selectedCol == null) return;
    var body = grid.windowBody || (typeof document !== "undefined" ? document : null);
    var input = body && typeof body.querySelector === "function" ? body.querySelector("#formulaInput") : null;
    if (!input) return;
    var data = grid.cells && typeof grid.cells.get === "function"
      ? grid.cells.get(grid.selectedRow + "," + grid.selectedCol) : null;
    var formula = data && data.formula ? String(data.formula) : "";
    var value = data && data.value !== null && data.value !== undefined ? String(data.value) : "";
    input.value = formula || value;
  }

  function paint(grid, row, col, value, formula) {
    if (!grid) return false;
    var display = value === null || value === undefined ? "" : String(value);
    var formulaText = formula ? String(formula) : "";
    var el = grid.bodyInner && typeof grid.bodyInner.querySelector === "function"
      ? grid.bodyInner.querySelector('[data-row="' + row + '"][data-col="' + col + '"]') : null;
    if (el) {
      el.textContent = display;
      if (el.dataset) el.dataset.formula = formulaText;
      window.SheetDefaults?.syncCellLines?.(el, display);
    }
    if (grid.selectedRow === row && grid.selectedCol === col) refreshFormulaBar(grid);
    return !!el;
  }

  /** Applies one server op at most once. Returns true when the grid changed. */
  function applyRemote(docId, grid, msg) {
    var cell = cellOf(msg);
    if (!grid || !cell) return false;
    // #3705 — the collaboration channel is per workbook, but the grid only
    // shows one worksheet. A frame for another tab must never paint this
    // tab's cell at the same row/column; switching tabs reloads that scope.
    var active = activeWorksheet(grid);
    if (active !== null && cell.worksheet !== null && cell.worksheet !== active) {
      if (!cell.seq || cell.seq > cursor(docId)) window.SheetDefaults?.notifyChartDataChanged?.(docId);
      observe(docId, cell.seq);
      return false;
    }
    var key = cell.row + "," + cell.col;
    if (cell.seq && cell.seq <= seenSeq(docId, key)) {
      observe(docId, cell.seq);
      return false;
    }
    var existing = grid.cells.get(key) || {};
    var merged = Object.assign({}, existing);
    var displayValue;
    var needsRefresh = false;
    if (cell.hasDisplay) {
      merged.value = cell.displayValue;
      if (cell.formula) merged.formula = cell.formula;
      else delete merged.formula;
      displayValue = merged.value;
    } else if (cell.value.charAt(0) === "=") {
      // #3705 — older frames only carried the raw formula. Keep it for the
      // editor/formula bar, never paint it as the grid value, and ask for the
      // authoritative evaluated tile.
      merged.formula = cell.value;
      if (existing.formula && existing.value !== undefined && existing.value !== null &&
          String(existing.value) !== cell.value) {
        merged.value = existing.value;
      } else if (merged.value === undefined || merged.value === null || String(merged.value) === cell.value) {
        merged.value = "";
      }
      displayValue = merged.value;
      needsRefresh = true;
    } else {
      merged.value = cell.value;
      delete merged.formula;
      displayValue = merged.value;
    }
    if (cell.seq) merged.__seq = cell.seq;
    if (grid.cells && typeof grid.cells.applyServer === "function") {
      grid.cells.applyServer(key, merged);
    } else {
      grid.cells.set(key, merged);
    }
    if (cell.seq) markApplied(docId, key, cell.seq);
    observe(docId, cell.seq);
    paint(grid, cell.row, cell.col, displayValue, merged.formula || "");
    if (needsRefresh) {
      grid.lastRenderedRange = null;
      grid.lastSuccessRange = null;
      if (typeof grid.requestRange === "function") grid.requestRange(null, { force: true });
    }
    window.SheetDefaults?.notifyChartDataChanged?.(docId);
    if (window.GBUndoEngine && typeof window.GBUndoEngine.observeRemote === "function") {
      // #3210 — the register is keyed by cell anchor, so a peer's win must land
      // under the same key the local undo entry was recorded with. A cell this
      // browser never edited has no anchor and no history to guard.
      var engineKey = key;
      if (window.SheetAnchors && typeof window.SheetAnchors.lookup === "function") {
        engineKey = window.SheetAnchors.lookup(key);
      }
      if (engineKey) {
        window.GBUndoEngine.observeRemote(engineKey, {
          actor: msg.user_id || msg.user_name || "peer",
          clock: cell.seq || 0,
          value: cell.value
        });
      }
    }
    return true;
  }

  function versionUrl(docId) {
    return "/api/sheet/" + encodeURIComponent(docId) + "/version";
  }

  /** Adopts the server version as this browser's cursor (after a full load). */
  function refresh(docId) {
    if (!docId || docId === "current") return Promise.resolve(0);
    return fetch(versionUrl(docId))
      .then(function (r) { return r.ok ? r.json() : null; })
      .catch(function () { return null; })
      .then(function (data) {
        var version = data && typeof data.version === "number" ? data.version : 0;
        reset(docId, version);
        return version;
      });
  }

  function opsUrl(docId, since) {
    return "/api/sheet/" + encodeURIComponent(docId) + "/ops?since=" + since;
  }

  /**
   * Re-reads the visible range after inverse writes or a remote undo ack.
   * Clears cached range state and invalidates any in-flight read issued
   * before this point so its stale reply cannot repaint dependent cells.
   */
  function forceRangeRefresh(grid) {
    if (!grid) return;
    if (typeof grid.requestSeq === "number") grid.requestSeq += 1;
    grid.rangeInFlight = null;
    grid.failedRange = null;
    grid.pendingRange = null;
    grid.lastSuccessRange = null;
    grid.lastRenderedRange = null;
    if (typeof grid.hideRangeFailure === "function") grid.hideRangeFailure();
    if (typeof grid.requestRange === "function") grid.requestRange(null, { force: true });
  }

  /** Reconciles from the op log after a reconnect: missing ops applied once. */
  function reconcile(docId, gridFn) {
    if (!docId || docId === "current") return Promise.resolve({ ok: false });
    var since = cursor(docId);
    return fetch(opsUrl(docId, since))
      .then(function (r) { return r.ok ? r.json() : null; })
      .catch(function () { return null; })
      .then(function (data) {
        if (!data) return { ok: false };
        var grid = typeof gridFn === "function" ? gridFn() : gridFn;
        if (data.truncated || data.resync_required || data.state === "resync_required") {
          return reload(docId, data.version);
        }
        var ops = data.ops || [];
        var touched = 0;
        for (var i = 0; i < ops.length; i += 1) {
          var op = ops[i];
          if (op.kind === "cells_batch") {
            var cells = op.payload && Array.isArray(op.payload.cells) ? op.payload.cells : [];
            if (!cells.length) return reload(docId, data.version);
            for (var c = 0; c < cells.length; c += 1) {
              var batchCell = cells[c] || {};
              if (applyRemote(docId, grid, {
                row: batchCell.row,
                col: batchCell.col,
                worksheet_index: batchCell.worksheet_index,
                value: batchCell.value,
                formula: batchCell.formula,
                display_value: batchCell.display_value,
                seq: op.seq,
                user_id: op.user_id
              })) touched += 1;
            }
            continue;
          }
          if (op.kind !== "cell_update") return reload(docId, data.version);
          var payload = op.payload || {};
          if (applyRemote(docId, grid, {
            row: payload.row,
            col: payload.col,
            worksheet_index: payload.worksheet_index,
            value: payload.value,
            formula: payload.formula,
            display_value: payload.display_value,
            seq: op.seq,
            user_id: op.user_id
          })) touched += 1;
        }
        observe(docId, data.version);
        // A gap left by a rejected write never carries an op: jump the cursor
        // to the authoritative version so the next write is not stale forever.
        if (typeof data.version === "number" && data.version > cursor(docId)) {
          observe(docId, data.version);
        }
        delete staleDocs[docKey(docId)];
        return { ok: true, applied: touched };
      });
  }

  /** The retained tail no longer covers the cursor: reload the workbook. */
  function reload(docId, version) {
    delete staleDocs[docKey(docId)];
    if (typeof window.loadSheet === "function" && docId) {
      reset(docId, typeof version === "number" ? version : 0);
      window.loadSheet(docId);
      return { ok: true, reloaded: true };
    }
    return { ok: false, reloaded: false };
  }

  function ensureBanner() {
    if (banner && banner.parentNode) return banner;
    banner = document.createElement("div");
    banner.id = "sheet-conflict-bar";
    banner.className = "sheet-conflict-bar";
    banner.setAttribute("role", "status");
    banner.setAttribute("aria-live", "polite");
    document.body.appendChild(banner);
    return banner;
  }
  function hide() {
    if (banner && banner.parentNode) banner.parentNode.removeChild(banner);
    banner = null;
  }
  function button(label, cls, onClick) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = "sheet-conflict-action " + (cls || "");
    b.textContent = label;
    b.addEventListener("click", onClick);
    return b;
  }

  /**
   * Shows the resolution affordance for a rejected write.
   * opts: { docId, ref, mine, conflict, onResolve(kind, value) }
   */
  function showConflict(opts) {
    var conflict = opts.conflict || {};
    var cell = opts.ref || "";
    var theirs = conflict.current_value === null || conflict.current_value === undefined
      ? "" : String(conflict.current_value);
    var mine = opts.mine === null || opts.mine === undefined ? "" : String(opts.mine);
    var actor = conflict.current_actor || T("sheet-conflict-someone", "Another author");
    var bar = ensureBanner();
    bar.innerHTML = "";
    var head = document.createElement("div");
    head.className = "sheet-conflict-head";
    head.textContent = T("sheet-conflict-title", "This cell changed while you were editing");
    bar.appendChild(head);
    var body = document.createElement("div");
    body.className = "sheet-conflict-body";
    body.textContent = T(
      "sheet-conflict-body",
      "{ $cell }: { $actor } saved “{ $value }”. Your edit was not applied.",
      { cell: cell, actor: actor, value: theirs || T("sheet-conflict-empty", "(empty)") }
    );
    bar.appendChild(body);
    var actions = document.createElement("div");
    actions.className = "sheet-conflict-actions";
    actions.appendChild(button(T("sheet-conflict-keep", "Keep mine"), "is-primary", function () {
      hide();
      if (opts.onResolve) opts.onResolve("keep", mine);
    }));
    actions.appendChild(button(T("sheet-conflict-take", "Take theirs"), "", function () {
      hide();
      if (opts.onResolve) opts.onResolve("take", theirs);
    }));
    actions.appendChild(button(T("sheet-conflict-merge", "Merge both"), "", function () {
      hide();
      var merged = mine && theirs ? mine + "\n" + theirs : (mine || theirs);
      if (opts.onResolve) opts.onResolve("merge", merged);
    }));
    bar.appendChild(actions);
    return bar;
  }

  function announce(message) {
    if (!message) return;
    if (window.sheetNotify) { window.sheetNotify(message, false); return; }
    var live = document.querySelector(".sheet-a11y-live");
    if (live) live.textContent = message;
  }

  window.SheetVersion = {
    cursor: cursor,
    observe: observe,
    reset: reset,
    hasCursor: hasCursor,
    markStale: markStale,
    isStale: isStale,
    markApplied: markApplied,
    seenSeq: seenSeq,
    applyRemote: applyRemote,
    forceRangeRefresh: forceRangeRefresh,
    refresh: refresh,
    reconcile: reconcile,
    showConflict: showConflict,
    hideConflict: hide,
    announce: announce
  };
})(window);
