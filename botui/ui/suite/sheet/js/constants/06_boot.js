"use strict";

(function () {
  var D = window.SheetDefaults;
  var colName = D.colName;
  var initSidebar = D.initSidebar;
  var SheetAPI = D.SheetAPI;
  var fallbackVirtualGrid = D.virtualGrid;

  function tr(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    const text = params ? window.gbT(key, fallback, params) : window.gbT(key, fallback);
    return text || fallback;
  }

  function announce(grid, message) {
    if (grid && typeof grid.announce === "function") {
      grid.announce(message, true);
      return;
    }
    var live = (grid && grid.a11yLive) ? grid.a11yLive : document.querySelector(".sheet-a11y-live");
    if (live) live.textContent = message;
  }

  function activeInstance(context) {
    if (context && context.windowId && (context.grid || context.body)) return context;
    if (D.getSheetInstance) {
      var inst = D.getSheetInstance(context);
      if (inst) return inst;
    }
    return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
  }
  function activeGrid(context) {
    var inst = activeInstance(context);
    if (context && context.cells && context.selectCell) return context;
    return (inst && inst.grid) || window.SheetVirtualGrid || D.virtualGrid || fallbackVirtualGrid;
  }
  function scopeEl(id, instOrBody) {
    var body = instOrBody && instOrBody.nodeType ? instOrBody : (instOrBody && instOrBody.body ? instOrBody.body : null);
    if (!body && instOrBody && instOrBody.windowId) body = document.getElementById('window-body-' + instOrBody.windowId);
    if (!body && D.getActiveSheetInstance) { var a = D.getActiveSheetInstance(); body = a && a.body; }
    if (body && body.querySelector) {
      var byId = body.querySelector('#' + id);
      if (byId) return byId;
    }
    return document.getElementById(id);
  }
  function scopeAll(sel, instOrBody) {
    var body = instOrBody && instOrBody.nodeType ? instOrBody : (instOrBody && instOrBody.body ? instOrBody.body : null);
    if (!body && instOrBody && instOrBody.windowId) body = document.getElementById('window-body-' + instOrBody.windowId);
    if (!body && D.getActiveSheetInstance) { var a = D.getActiveSheetInstance(); body = a && a.body; }
    if (body && body.querySelectorAll) return body.querySelectorAll(sel);
    return document.querySelectorAll(sel);
  }

  function formatSelectedRange(payload, gridOrCtx) {
    var inst = activeInstance(gridOrCtx);
    var grid = activeGrid(gridOrCtx || inst);
    var row = grid && grid.selectedRow;
    var col = grid && grid.selectedCol;
    if (row == null || col == null || !grid) return Promise.resolve(null);
    var body = {
      sheet_id: D.currentSheetId(inst || grid),
      worksheet_index: (inst && typeof inst.worksheetIndex === "number") ? inst.worksheetIndex : D.WORKSHEET_INDEX,
      start_row: row,
      start_col: col,
      end_row: row,
      end_col: col,
    };
    if (payload && payload.style) body.style = payload.style;
    if (payload && payload.format !== undefined) body.format = payload.format;
    var rangeKey = row + "," + col;
    var undo = window.SheetUndo;
    var before = undo && typeof undo.formatSnapshot === "function" ? undo.formatSnapshot([rangeKey]) : null;
    return D.SheetAPI.format(body)
      .then(function () {
        if (body.sheet_id !== D.currentSheetId(inst || grid)) return;
        var key = rangeKey;
        var existing = grid.cells.get(key) || {};
        if (payload && payload.format !== undefined) existing.format = payload.format;
        if (payload && payload.style) {
          existing.style = Object.assign({}, existing.style || {}, payload.style);
        }
        grid.cells.set(key, existing);
        grid.lastRenderedRange = null;
        if (grid.requestRange) grid.requestRange();
        if (undo && before && typeof undo.recordFormat === "function") {
          undo.recordFormat("Format", before, undo.formatSnapshot([rangeKey]));
          if (undo.updateButtons) undo.updateButtons();
        }
      })
      .catch(function (err) {
        if (window.sheetNotify) window.sheetNotify(err.message, true);
      });
  }

  function cellRefPosition(ref) {
    if (D.parseCellRef) return D.parseCellRef(ref);
    var m = /^([A-Z]+)(\d+)$/.exec(String(ref || "").toUpperCase());
    if (!m) return null;
    var col = 0;
    for (var i = 0; i < m[1].length; i += 1) col = col * 26 + (m[1].charCodeAt(i) - 64);
    return { row: parseInt(m[2], 10) - 1, col: col - 1 };
  }

  function cellText(cell) {
    if (!cell) return "";
    if (cell.formula != null) return String(cell.formula);
    if (cell.value != null) return String(cell.value);
    return "";
  }

  function commitText(key, template, ref) {
    var fallback = String(template || "").replace(/\{cell\}/g, ref);
    if (typeof window.gbT === "function") {
      try {
        var text = window.gbT(key, fallback, { cell: ref });
        if (text) return text;
      } catch (error) { /* fall through to the English text */ }
    }
    return fallback;
  }

  function liveSheetId(inst, grid) {
    if (inst && inst.loadedSheet && inst.loadedSheet.id) return String(inst.loadedSheet.id);
    if (inst && inst.sheetId) return String(inst.sheetId);
    if (D.currentSheetId) return String(D.currentSheetId(inst || grid));
    return "";
  }

  function bindingMatches(inst, grid, sheetId, wsIndex) {
    if (!grid) return false;
    if (liveSheetId(inst, grid) !== sheetId) return false;
    if (wsIndex != null && inst && typeof inst.worksheetIndex === "number" &&
        Number(inst.worksheetIndex) !== Number(wsIndex)) return false;
    return true;
  }

  // #3851 — one awaitable editor commit shared by the formula bar and Chat
  // automation. The promise settles with `status: "committed"` only after the
  // workbook acknowledges the write; queued, rejected and stale outcomes never
  // count as success.
  function commitCellEdit(ref, value, options) {
    options = options || {};
    var pos = cellRefPosition(ref);
    var inst = options.inst || activeInstance(options.context || options.grid);
    var grid = options.grid || (inst && inst.grid) || activeGrid(inst || options.context);
    var api = options.api || D.SheetAPI || window.SheetAPI || SheetAPI;
    var sheetId = options.sheetId || liveSheetId(inst, grid);
    var wsIndex = options.worksheetIndex;
    if (wsIndex == null) {
      wsIndex = (inst && typeof inst.worksheetIndex === "number") ? inst.worksheetIndex : D.WORKSHEET_INDEX;
    }
    var revision = options.revision;
    if (revision == null && window.SheetVersion && typeof window.SheetVersion.cursor === "function") {
      revision = window.SheetVersion.cursor(sheetId);
    }
    var formulaInput = options.formulaInput || scopeEl("formulaInput", inst);
    var valueText = value == null ? "" : String(value);
    var outcome = {
      ok: false,
      status: "rejected",
      ref: ref,
      sheetId: sheetId,
      worksheetIndex: wsIndex == null ? null : wsIndex,
      revision: revision == null ? null : revision,
      before: "",
      after: valueText,
      sameBinding: false
    };
    if (!pos || !grid) {
      outcome.error = pos ? "editor unavailable" : "invalid cell";
      outcome.sameBinding = bindingMatches(inst, grid, sheetId, wsIndex);
      if (outcome.sameBinding && formulaInput && formulaInput.value === valueText) {
        formulaInput.value = outcome.before;
      }
      return Promise.resolve(outcome);
    }
    var key = pos.row + "," + pos.col;
    var beforeCell = grid.cells && typeof grid.cells.get === "function" ? grid.cells.get(key) : null;
    outcome.before = cellText(beforeCell);
    if (!api || typeof api.updateCell !== "function") {
      outcome.error = "editor unavailable";
      outcome.sameBinding = bindingMatches(inst, grid, sheetId, wsIndex);
      if (outcome.sameBinding && formulaInput && formulaInput.value === valueText) {
        formulaInput.value = outcome.before;
      }
      return Promise.resolve(outcome);
    }

    function restoreBar() {
      if (bindingMatches(inst, grid, sheetId, wsIndex) && formulaInput &&
          formulaInput.value === valueText) {
        formulaInput.value = outcome.before;
      }
    }

    function reportFailure() {
      var message;
      if (outcome.status === "queued") {
        message = commitText("sheet-cell-update-queued",
          "{cell} was not saved yet — the change is queued for the next connection.", ref);
      } else if (outcome.status === "stale") {
        message = commitText("sheet-cell-update-stale",
          "Could not update {cell}. The workbook changed first, so the previous value was kept.", ref);
      } else {
        message = commitText("sheet-cell-update-failed",
          "Could not update {cell}. The previous value was kept.", ref);
      }
      if (bindingMatches(inst, grid, sheetId, wsIndex)) {
        if (window.sheetNotify) window.sheetNotify(message, true);
        announce(grid, message);
      }
      return message;
    }

    // #3705 — paint the edit into the grid model immediately instead of
    // waiting for the REST acknowledgement. A slow round trip used to leave
    // the cell showing its old value (and let the local undo preview mistake
    // its own edit for a conflict). A rejected write rolls the model back.
    var previousCell = grid.cells && typeof grid.cells.get === "function"
      ? grid.cells.get(key) : null;
    var previousSnapshot = previousCell ? Object.assign({}, previousCell) : null;
    var optimisticCell = null;
    function cellNode() {
      return grid.bodyInner
        ? grid.bodyInner.querySelector('[data-row="' + pos.row + '"][data-col="' + pos.col + '"]')
        : null;
    }
    function displayText(cell) {
      if (!cell) return "";
      if (cell.value !== undefined && cell.value !== null && cell.value !== "") return String(cell.value);
      return cell.formula ? String(cell.formula) : "";
    }
    function applyOptimisticCell() {
      if (!grid.cells || typeof grid.cells.set !== "function") return;
      var next = Object.assign({}, previousSnapshot || {});
      if (valueText.charAt(0) === "=") {
        next.formula = valueText;
        next.value = previousSnapshot && previousSnapshot.value !== undefined &&
          previousSnapshot.value !== null && !previousSnapshot.formula
          ? String(previousSnapshot.value) : "";
      } else {
        next.value = valueText;
        next.formula = undefined;
      }
      optimisticCell = next;
      grid.cells.set(key, next);
      var node = cellNode();
      if (node) {
        node.dataset.formula = next.formula || "";
        node.textContent = valueText;
        D.syncCellLines?.(node, valueText);
      }
      grid.lastRenderedRange = null;
    }
    function rollbackOptimisticCell() {
      if (!grid.cells || !optimisticCell || grid.cells.get(key) !== optimisticCell) return;
      if (previousSnapshot) grid.cells.set(key, previousSnapshot);
      else if (typeof grid.cells.delete === "function") grid.cells.delete(key);
      else grid.cells.set(key, { value: "", formula: "" });
      var node = cellNode();
      if (node) {
        node.dataset.formula = previousSnapshot && previousSnapshot.formula ? previousSnapshot.formula : "";
        node.textContent = displayText(previousSnapshot);
        D.syncCellLines?.(node);
      }
    }

    applyOptimisticCell();
    var request;
    try {
      request = api.updateCell(ref, valueText, inst || grid);
    } catch (error) {
      outcome.status = "rejected";
      rollbackOptimisticCell();
      restoreBar();
      outcome.error = reportFailure();
      return Promise.resolve(outcome);
    }

    return Promise.resolve(request).then(function (result) {
      outcome.sameBinding = bindingMatches(inst, grid, sheetId, wsIndex);
      if (result && result.queued === true) {
        outcome.status = "queued";
      } else if (!result || result.ok === false || result.success === false || result.stale === true) {
        outcome.status = result && result.stale === true ? "stale" : "rejected";
      } else if (result.ok === true || result.success === true) {
        outcome.status = "committed";
        outcome.ok = true;
      } else {
        // An unrecognised reply is not an acknowledgement.
        outcome.status = "rejected";
      }
      if (outcome.status === "committed") {
        if (outcome.sameBinding) {
          grid.lastRenderedRange = null;
          if (grid.requestRange) grid.requestRange(D.markSheetRecalc);
          if (typeof grid.onCellValueChanged === "function") {
            grid.onCellValueChanged(pos.row, pos.col, valueText);
          }
        }
        return outcome;
      }
      // A queued offline edit stays visible locally; only a refusal rolls
      // the optimistic value back to what the grid held before.
      if (outcome.status !== "queued") {
        rollbackOptimisticCell();
        restoreBar();
      }
      outcome.error = reportFailure();
      return outcome;
    }, function () {
      // A thrown/rejected transport is not an acknowledgement either.
      outcome.sameBinding = bindingMatches(inst, grid, sheetId, wsIndex);
      outcome.status = "rejected";
      rollbackOptimisticCell();
      restoreBar();
      outcome.error = reportFailure();
      return outcome;
    });
  }

  D.commitCell = commitCellEdit;
  window.GBSheetCellCommit = { commit: commitCellEdit };

  function initToolbar(scopeBody) {
    var inst = activeInstance(scopeBody);
    var gridFn = function () { return activeGrid(inst || scopeBody); };
    var byId = function (id) { return scopeEl(id, inst || scopeBody); };
    var all = function (sel) { return scopeAll(sel, inst || scopeBody); };
    var fmtSync = function () {
      if (window.SheetFormatUndo && typeof window.SheetFormatUndo.syncButtons === "function") {
        window.SheetFormatUndo.syncButtons();
      }
    };
    function toggleFormat(btn, onStyle, offStyle) {
      var g = gridFn();
      if (!g || !g.formatSelectedCell) return;
      fmtSync();
      var active = !!(btn && btn.getAttribute("aria-pressed") === "true");
      var pending = g.formatSelectedCell(active ? offStyle : onStyle);
      if (pending && typeof pending.then === "function") pending.then(fmtSync, fmtSync);
      else fmtSync();
    }
    var boldBtn = byId("boldBtn");
    if (boldBtn) {
      boldBtn.addEventListener("click", function (e) {
        e.preventDefault();
        toggleFormat(boldBtn, { font_weight: "bold" }, { font_weight: "normal" });
      });
    }
    var italicBtn = byId("italicBtn");
    if (italicBtn) {
      italicBtn.addEventListener("click", function (e) {
        e.preventDefault();
        toggleFormat(italicBtn, { font_style: "italic" }, { font_style: "normal" });
      });
    }
    var underlineBtn = byId("underlineBtn");
    if (underlineBtn) {
      underlineBtn.addEventListener("click", function (e) {
        e.preventDefault();
        toggleFormat(underlineBtn, { text_decoration: "underline" }, { text_decoration: "none" });
      });
    }
    var strikeBtn = byId("strikeBtn");
    if (strikeBtn) {
      strikeBtn.addEventListener("click", function (e) {
        e.preventDefault();
        toggleFormat(strikeBtn, { text_decoration: "line-through" }, { text_decoration: "none" });
      });
    }
    // #3675 — the shared catalogue advertises Control+B / I / U on the Sheet
    // toolbar, so route those keys through the same formatting buttons.
    if (scopeBody && !scopeBody.__sheetFormatKeysBound) {
      scopeBody.__sheetFormatKeysBound = true;
      scopeBody.addEventListener("keydown", function (e) {
        var target = e.target;
        if (target && target.nodeType === 1 && (target.isContentEditable ||
          (target.closest && target.closest("input,textarea,select,[contenteditable='true']")))) return;
        if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
        var btn = { b: boldBtn, i: italicBtn, u: underlineBtn }[String(e.key || "").toLowerCase()];
        if (!btn) return;
        e.preventDefault();
        btn.click();
      });
    }
    var fontSizeInput = byId("fontSizeInput");
    if (fontSizeInput) {
      var parseFontSize = function (raw) {
        var text = String(raw == null ? "" : raw).trim().toLowerCase();
        var m = text.match(/(\d+(?:\.\d+)?)/);
        if (!m) return null;
        var n = Math.round(parseFloat(m[1]) * 100) / 100;
        if (!isFinite(n) || n < 1 || n > 200) return null;
        return n;
      };
      var applyFontSize = function () {
        var size = parseFontSize(fontSizeInput.value);
        if (size == null) return;
        fontSizeInput.value = String(size);
        var g = gridFn(); if (g && g.formatSelectedCell) g.formatSelectedCell({ font_size: size });
      };
      fontSizeInput.addEventListener("change", applyFontSize);
      fontSizeInput.addEventListener("blur", applyFontSize);
      fontSizeInput.addEventListener("keydown", function (e) {
        if (e.key === "Enter") {
          e.preventDefault();
          applyFontSize();
        }
      });
    }
    var fontFamilySelect = byId("fontFamilySelect");
    if (fontFamilySelect) {
      fontFamilySelect.addEventListener("change", function () {
        var g = gridFn();
        if (g && g.formatSelectedCell) g.formatSelectedCell({ font_family: fontFamilySelect.value || "" });
      });
    }
    var fillBtn = byId("fillColorBtn");
    if (fillBtn) {
      var fillTrigger = (inst && inst.body ? inst.body : document).querySelector('[data-gb-color-for="fillColorBtn"]') || document.querySelector('[data-gb-color-for="fillColorBtn"]');
      if (window.GBColorPicker) window.GBColorPicker.enhance(fillBtn, { trigger: fillTrigger, title: "Fill color" });
      var applyFill = function () { var g = gridFn(); if (g && g.formatSelectedCell) g.formatSelectedCell({ background: fillBtn.value }); };
      fillBtn.addEventListener("gb-color-commit", applyFill);
      fillBtn.addEventListener("change", function () { if (!fillBtn._gbColorEnhanced) applyFill(); });
    }
    var textBtn = byId("textColorBtn");
    if (textBtn) {
      var textTrigger = (inst && inst.body ? inst.body : document).querySelector('[data-gb-color-for="textColorBtn"]') || document.querySelector('[data-gb-color-for="textColorBtn"]');
      if (window.GBColorPicker) window.GBColorPicker.enhance(textBtn, { trigger: textTrigger, title: "Text color" });
      var applyText = function () { var g = gridFn(); if (g && g.formatSelectedCell) g.formatSelectedCell({ color: textBtn.value }); };
      textBtn.addEventListener("gb-color-commit", applyText);
      textBtn.addEventListener("change", function () { if (!textBtn._gbColorEnhanced) applyText(); });
    }
    Array.prototype.forEach.call(
      all("#alignLeftBtn, #alignCenterBtn, #alignRightBtn"),
      function (btn) {
        btn.addEventListener("click", function (e) {
          e.preventDefault();
          var align = btn.getAttribute("data-align") || "left";
          Array.prototype.forEach.call(all("#alignLeftBtn, #alignCenterBtn, #alignRightBtn"), function (other) {
            other.setAttribute("aria-pressed", other === btn ? "true" : "false");
          });
          var g = gridFn(); if (g && g.formatSelectedCell) g.formatSelectedCell({ text_align: align });
        });
      },
    );
    var NUMBER_FORMATS = {
      currency: "R$ #,##0.00",
      percent: "0.00%",
      decimal: "0.00",
      general: "",
    };
    Array.prototype.forEach.call(
      all("#currencyBtn, #percentBtn, #decimalBtn, #clearFormatBtn"),
      function (btn) {
        btn.addEventListener("click", function (e) {
          e.preventDefault();
          var key = btn.getAttribute("data-number-format") || "general";
          formatSelectedRange({ format: NUMBER_FORMATS[key] || "" }, inst || gridFn());
        });
      },
    );
    var formulaInput = byId("formulaInput");
    if (formulaInput) {
      var original, dirty = false;
      formulaInput.addEventListener("focus", function () {
        original = formulaInput.value;
        dirty = false;
      });
      formulaInput.addEventListener("input", function () { dirty = true; });
      var commitFormula = function () {
        var g = gridFn();
        var val = formulaInput.value;
        dirty = false;
        original = val;
        if (!g || g.selectedRow == null || g.selectedCol == null) return Promise.resolve(null);
        var ref = colName(g.selectedCol) + (g.selectedRow + 1);
        return commitCellEdit(ref, val, { inst: inst, grid: g, formulaInput: formulaInput });
      };
      formulaInput.addEventListener("keydown", function (e) {
        if (e.isComposing || e.keyCode === 229) return;
        if (D.handleCellInput && D.handleCellInput(e, formulaInput)) return;
        if (e.key === "Escape") {
          e.preventDefault();
          formulaInput.value = original;
          dirty = false;
          formulaInput.blur();
        } else if (e.key === "Enter") {
          e.preventDefault();
          formulaInput.blur();
        }
      });
      // One commit path for Enter, Tab and pointer navigation. A scripted
      // textarea replacement does not necessarily trigger a change event.
      formulaInput.addEventListener("blur", function () {
        if (dirty && formulaInput.value !== original) commitFormula();
      });
    }
    fmtSync();
  }
  window.initToolbar = initToolbar;
  window.syncSheetFormatButtons = function () {
    if (window.SheetFormatUndo && typeof window.SheetFormatUndo.syncButtons === "function") {
      return window.SheetFormatUndo.syncButtons();
    }
    return null;
  };
  window.__gbSheetInitCollab = initCollab;

  window.addEventListener("resize", function () {
    var g = activeGrid();
    if (g && g.root) { g.updateViewport(); g.lastRenderedRange = null; g.requestRange(); }
  });

  function initCollab(scopeBody) {
    var inst = activeInstance(scopeBody);
    var docId = D.currentSheetId(inst);
    var SV = window.SheetVersion;
    var gridFn = function () { return activeGrid(inst || scopeBody); };
    // #4690 — a reloaded workbook must reconcile/show any persisted save-back
    // marker as soon as its real id is bound, even when collab is unavailable.
    // Scratch/unsaved ids are refused here and the open pipeline de-duplicates
    // the boot/open passes so the endpoint is not fetched twice.
    var realDoc = !D.isRealSheetId || D.isRealSheetId(docId);
    if (realDoc) {
      if (window.SheetOpenPipeline && typeof window.SheetOpenPipeline.refreshSaveStatus === "function") {
        window.SheetOpenPipeline.refreshSaveStatus(docId, { instance: inst, ctx: inst || scopeBody });
      } else if (window.SheetSaveStatus && typeof window.SheetSaveStatus.refresh === "function") {
        window.SheetSaveStatus.refresh(docId, inst || scopeBody);
      }
    }
    if (!window.GBCollab) return;
    function noteReconciled(result) {
      if (!SV || !result || !result.applied) return;
      SV.announce(tr(
        "sheet-collab-reconciled",
        "Synced { $count } change(s) you missed",
        { count: result.applied }
      ));
    }

    // #3210 — reconnect replays one merged `offline_replay` batch (06a).
    var offlineReplay = window.SheetOfflineReplay && typeof window.SheetOfflineReplay.wireSheet === "function"
      ? window.SheetOfflineReplay.wireSheet(docId, SV, gridFn, D) : null;
    // #3208 — every full load (boot or opening another workbook) shows the
    // workbook at its current server version, so the cursor is re-seeded.
    // A reconnect never re-seeds: it reconciles from the op log instead.
    // The boot sentinel "current" is an unsaved scratch workbook with no
    // server session: `/version` and `/ws/sheet/:id` would 404/refuse. Wait
    // for `loadSheet`/`newSheet` to bind a real id and call this again.
    if (SV && realDoc) {
      SV.refresh(docId);
    }
    if (!realDoc) return;
    function audienceContext() {
      var level = "";
      if (window.SheetControls && typeof window.SheetControls.state === "function") {
        var state = window.SheetControls.state();
        level = state && state.classification ? state.classification.level : "";
      }
      return { classification: level, role: "editor" };
    }
    function offlineToast(count) {
      var toast = window.SheetUndo && window.SheetUndo.showToast;
      if (!toast) return;
      toast(window.SheetI18n && window.SheetI18n.t
        ? window.SheetI18n.t("collab-offline-synced", "Back online — { $count } offline edit(s) merged", { count: count })
        : "Back online — offline edits merged");
    }
    function catchUpSheet(force) {
      var shared = window.GBUndoEngine;
      if (offlineReplay && typeof offlineReplay.catchUp === "function") {
        return offlineReplay.catchUp(shared, noteReconciled, offlineToast, { force: !!force });
      }
      var ready = Promise.resolve();
      if (SV && realDoc) {
        if (force || SV.isStale(docId)) {
          ready = Promise.resolve(SV.reconcile(docId, gridFn)).then(noteReconciled);
        } else if (!SV.hasCursor(docId)) {
          ready = Promise.resolve(SV.refresh(docId));
        }
      }
      return ready.catch(function () {}).then(function () {
        if (!shared || typeof shared.flush !== "function") return null;
        if (typeof shared.setOnline === "function") shared.setOnline(true);
        return shared.flush();
      }).then(function (result) {
        if (result && result.synced) offlineToast(result.synced);
        return result;
      }).catch(function () {});
    }
    window.GBCollab.connect(Object.assign({
      app: "sheet",
      docId: docId,
      collaboratorsEl: scopeEl("collaborators", inst || scopeBody),
      opLogUrl: function (id, since) {
        return "/api/sheet/" + encodeURIComponent(id) + "/ops?since=" + since;
      },
      opSeqOf: function (op) { return op.seq; },
      onConnect: function () {
        catchUpSheet(false);
      },
      onDisconnect: function () {
        if (SV) SV.markStale(docId);
        if (window.GBUndoEngine && typeof window.GBUndoEngine.setOnline === "function") {
          window.GBUndoEngine.setOnline(false);
        }
        if (window.SheetPresence) window.SheetPresence.clearAll();
      },
      onResync: function (info) {
        window.__gbSheetResync = info || { reason: "lagged", skipped: 0 };
        if (SV) SV.markStale(docId);
        var text = window.gbT ? window.gbT("collab-resync", "Syncing missed changes…") : "Syncing missed changes…";
        if (window.GBCollabA11y) window.GBCollabA11y.announce(text);
        catchUpSheet(true);
      },
      onMessage: function (msg) {
        if (!msg) return;
        // #3210 — the merge reply for the reconnect batch is addressed to this
        // connection; 06a resolves the flush and repaints the cells kept.
        if (offlineReplay && offlineReplay.consume(msg)) return;
        // #3208 — a write rejected as stale by the socket path answers with the
        // authoritative cell; the resolution affordance itself is driven by the
        // REST write, which knows the rejected local text.
        if (msg.msg_type === "cell_conflict" && SV) {
          SV.applyRemote(docId, gridFn(), msg);
          SV.announce(tr(
            "sheet-conflict-peer-updated",
            "Another author saved this cell first — showing their value"
          ));
          return;
        }
        // #4834 — server validation refusal addressed to this writer. Keep
        // the last committed value and surface the structured worksheet/address
        // refusal instead of leaving an optimistic edit painted locally.
        if (msg.msg_type === "cell_refusal") {
          var me = window.GBCollab && typeof window.GBCollab.getUser === "function"
            ? window.GBCollab.getUser() : null;
          if (!msg.target_user_id || !me || !me.id || msg.target_user_id === me.id) {
            var refusal = {};
            try { refusal = JSON.parse(msg.content || "{}"); } catch (_) { refusal = {}; }
            var g = gridFn();
            if (g && g.cells && typeof msg.row === "number" && typeof msg.col === "number") {
              var key = msg.row + "," + msg.col;
              var existing = g.cells.get(key) || {};
              var committed = msg.value == null ? "" : String(msg.value);
              g.cells.set(key, Object.assign({}, existing, { value: committed, formula: undefined }));
              g.lastRenderedRange = null;
              if (typeof g.requestRange === "function") g.requestRange();
            }
            var who = refusal.worksheet ? refusal.worksheet + "!" : "";
            var addr = refusal.address || (msg.col != null && msg.row != null
              ? D.colName(msg.col) + (msg.row + 1) : "");
            var text = tr("sheet-validation-refused",
              "{address}: {message}",
              { address: who + addr, message: refusal.message || refusal.error || "" });
            if (window.sheetNotify) window.sheetNotify(text, true);
            announce(g, text);
          }
          return;
        }
        if (!window.SheetPresence) return;
        if (msg.msg_type === "cursor" || msg.msg_type === "cell_select") {
          window.SheetPresence.cursor(msg);
        }
      },
      onSelection: function (msg) {
        if (window.SheetPresence) window.SheetPresence.selection(msg);
      },
      onTyping: function (msg) {
        if (!msg || !window.SheetPresence) return;
        if (msg.msg_type === "typing_start") window.SheetPresence.typing(msg);
        else if (msg.msg_type === "typing_stop") window.SheetPresence.clearTyping(msg.user_id);
      },
      onPresence: function (users) {
        if (window.SheetPresence) window.SheetPresence.sync(users);
      },
      onEdit: function (msg) {
        // One apply path: the grid only changes when the stamped seq is newer
        // than the seq already applied to that cell (#3208).
        if (!SV || !msg) return;
        SV.applyRemote(docId, gridFn(), msg);
      }
    }, audienceContext()));
  }

  function initAuth(scopeBody) {
    if (window.GBAuthGuard) window.GBAuthGuard.injectLoginButton(scopeEl("gb-auth-button", scopeBody));
  }

  function bootSheet() {
    var myBody = document.currentScript ? document.currentScript.closest('[id^="window-body-"]') : null;
    if (!myBody) {
      var els = document.querySelectorAll('#sheet-content');
      for (var i = 0; i < els.length; i++) {
        var p = els[i].closest('[id^="window-body-"]');
        if (p && !p.dataset.__sheetBooted) { myBody = p; break; }
      }
    }
    var winId = myBody ? (myBody.dataset.windowId || myBody.id.replace('window-body-', '')) : null;
    var inst = winId && D.ensureSheetInstance ? D.ensureSheetInstance(winId) : (D.getActiveSheetInstance ? D.getActiveSheetInstance() : null);
    if (inst) {
      inst.body = myBody || inst.body;
      if (D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    }
    var myData = (winId && window.__SHEET_DATA_MAP) ? window.__SHEET_DATA_MAP[winId] : null;

    initSidebar(myBody || inst);
    initAuth(myBody || inst);
    initToolbar(myBody || inst);

    var bootPromise = (inst && inst.bootPromise) || (myData && myData.boot) ||
      ((!inst && !myData) ? window.__SHEET_BOOT : null) || Promise.resolve();
    bootPromise.then(function () {
      var host = myBody ? myBody.querySelector('#sheet-content') : (inst && inst.body ? inst.body.querySelector('#sheet-content') : document.getElementById("sheet-content"));
      if (inst) inst.body = myBody || inst.body;
      var loadError = (inst && inst.loadError) || (myData && myData.loadError ? { message: myData.loadError, bucket: myData.requestedBucket || '', path: myData.requestedPath || '' } : null) ||
        ((!inst && !myData) ? window.__SHEET_LOAD_ERROR : null);
      if (host && loadError) {
        gbSheetShowLoadError(host, loadError);
        if (myBody) {
          myBody.dataset.__sheetBooted = '1';
          myBody.dataset.__sheetBootFailed = '1';
        }
        return;
      }
      if (host) {
        var grid = (inst && inst.grid) || activeGrid(inst);
        if (!inst || !inst.grid || grid === window.SheetVirtualGrid && (window.__SHEET_ACTIVE_WINDOW_ID__ && winId && window.__SHEET_ACTIVE_WINDOW_ID__ !== winId)) {
          if (D.createVirtualGrid) {
            grid = D.createVirtualGrid();
            if (inst) { inst.grid = grid; grid.instance = inst; }
            else if (D) {
              // Direct /suite/sheet/sheet.html navigation has no window-body
              // wrapper, so no instance existed. Keep the booted grid reachable
              // as the active grid for range selection, charts and pivots.
              D.virtualGrid = grid;
              window.SheetVirtualGrid = grid;
            }
          }
        }
        if (inst) {
          inst.grid = grid || inst.grid;
          if (inst.grid) inst.grid.instance = inst;
        }
        if (!grid) return;
        if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
        var bootId = (inst && inst.loadedSheet && inst.loadedSheet.id) ||
          (inst && inst.sheetId) || (myData && myData.loadedSheet && myData.loadedSheet.id) || "";
        var realBoot = D.isRealSheetId ? D.isRealSheetId(bootId) : (bootId && bootId !== "current" && bootId !== "loading");
        var loaded = (inst && inst.loadedSheet) || (myData && myData.loadedSheet) ||
          ((!inst && !myData) ? window.__LOADED_SHEET : null);
        var bootIndex = 0;
        if (loaded && loaded.worksheets && loaded.worksheets.length > 0) {
          try {
            bootIndex = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10) || 0;
          } catch (_) {
            bootIndex = 0;
          }
          if (inst && typeof inst.worksheetIndex === "number") bootIndex = inst.worksheetIndex;
          if (bootIndex < 0 || bootIndex >= loaded.worksheets.length) bootIndex = 0;
          D.WORKSHEET_INDEX = bootIndex;
          if (inst) inst.worksheetIndex = bootIndex;
          try { sessionStorage.setItem("sheet_active_index", String(bootIndex)); } catch (_) { window.gbLogError ? gbLogError(_, "bootSheet") : console.error("bootSheet", _); }
        }
        if (inst && !realBoot) grid.skipFirstRange = true;
        // #4180 — reuse the bounded first tile supplied by the open response;
        // do not immediately ask the server for the same first viewport.
        if (realBoot && loaded && window.SheetOpenPipeline &&
            typeof window.SheetOpenPipeline.coversFirstViewport === "function") {
          if (window.SheetOpenPipeline.coversFirstViewport(loaded, grid, { worksheetIndex: bootIndex })) {
            grid.skipFirstRange = true;
          }
        }
        grid.init(host);
        if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);

        if (loaded && loaded.worksheets && loaded.worksheets.length > 0) {
          // #3701 — prime only the first viewport from the workbook model;
          // scrolling reads bounded ranges instead of copying every cell.
          if (window.SheetOpenPipeline && typeof window.SheetOpenPipeline.prime === "function") {
            window.SheetOpenPipeline.prime(loaded, grid, { worksheetIndex: bootIndex, reset: true });
          } else {
            var ws = loaded.worksheets[bootIndex];
            if (ws && ws.data) {
              for (var cellRef in ws.data) {
                grid.cells.set(cellRef, ws.data[cellRef]);
              }
            }
          }
          grid.requestSeq++;
          grid.totalRows = Math.max(grid.totalRows, 50);
          grid.render();
        }
        // #4180 — optional panels/collaboration start after the grid has a
        // populated first paint instead of delaying the initial frame.
        initCollab(myBody || inst);
        if (window.SheetAdvanced && window.SheetAdvanced.init) {
          var sid = (host.dataset.sheetId || (inst && inst.sheetId) || (loaded && loaded.id) || window.__SHEET_INITIAL_ID || "current");
          var adv = window.SheetAdvanced.init(host, D.isRealSheetId && D.isRealSheetId(sid) ? { sheetId: sid } : {});
          if (adv) {
            if (inst) inst.advanced = adv; else window.SheetAdvancedInstance = adv;
          }
        }
      }
      var bootCell = (inst && inst.bootCell) || (myData && myData.bootCell) ||
        ((!inst && !myData) ? window.__SHEET_BOOT_CELL : null);
      if (bootCell && typeof gbSheetGotoCell === 'function') {
        if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
        gbSheetGotoCell(bootCell);
      }
      if (inst) inst.bootCell = null;
      if (!inst) window.__SHEET_BOOT_CELL = null;
      window.SheetAPI = SheetAPI;
      if (inst && inst.grid) window.SheetVirtualGrid = inst.grid;
      if (myBody) {
        myBody.dataset.__sheetBooted = '1';
        delete myBody.dataset.__sheetBootFailed;
      }
    });
  }

  if (document.readyState === "loading") {
    (function(){ var __cb = bootSheet; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    bootSheet();
  }
})();
