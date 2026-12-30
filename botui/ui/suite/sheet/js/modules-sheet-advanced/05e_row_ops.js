"use strict";
/*
 * #3705 — row insert/delete commands on the Sheet toolbar.
 *
 * The live collaboration socket owns structural edits: the client sends a
 * `row_op` control frame with a stable control id, shifts the local grid and
 * workbook optimistically, and settles on `row_applied` / `refused`. The server
 * records one author-scoped undo group, shifts anchors and rebases remote
 * cursors/selections. When the socket/preview is unavailable the command is
 * refused instead of producing an unpersisted local row shift.
 */
(function (window) {
  var pending = new Map();
  var applied = new Set();
  var seq = 0;

  function shiftLib() { return window.GBSheetRowShift || null; }
  function defaults() { return window.SheetDefaults || {}; }
  function rowState() { return window.GBSheetRowState || {}; }
  function collab() { return window.GBCollab || null; }
  function tr(key, fallback, params) {
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      return window.SheetI18n.t(key, fallback, params);
    }
    return fallback || key;
  }
  function toast(message, error) {
    if (window.sheetNotify) { window.sheetNotify(message, !!error); return; }
    if (window.SheetUndo && typeof window.SheetUndo.showToast === "function") {
      window.SheetUndo.showToast(message);
      return;
    }
    if (window.GBCollabA11y && typeof window.GBCollabA11y.announce === "function") {
      window.GBCollabA11y.announce(message);
    }
  }
  function activeInstance(opts) {
    if (opts && opts.inst) return opts.inst;
    var d = defaults();
    return d.getActiveSheetInstance ? d.getActiveSheetInstance() : null;
  }
  function gridOf(inst, opts) {
    if (opts && opts.grid) return opts.grid;
    if (inst && inst.grid) return inst.grid;
    return window.SheetVirtualGrid || defaults().virtualGrid || null;
  }
  function sheetModel(inst) {
    return (inst && inst.loadedSheet) || window.__LOADED_SHEET || null;
  }
  function sheetId(inst) {
    var model = sheetModel(inst);
    if (model && model.id) return String(model.id);
    if (inst && inst.sheetId) return String(inst.sheetId);
    var d = defaults();
    return d.currentSheetId ? String(d.currentSheetId()) : "current";
  }
  function connected(c) {
    return !!(c && typeof c.isConnected === "function" && c.isConnected() &&
      c.ws && c.ws.readyState === 1 && typeof c.send === "function");
  }
  function protectionAllows(op) {
    var P = window.SheetControlsProtection;
    if (!P || typeof P.isAllowed !== "function" || !window.SheetControls) return true;
    try {
      return P.isAllowed(op === "insert" ? "insertRows" : "deleteRows", null);
    } catch (_) {
      return true;
    }
  }
  function readOnly() {
    var C = window.SheetControls;
    return !!(C && typeof C.canEdit === "function" && !C.canEdit());
  }
  function availability(op, opts) {
    var inst = activeInstance(opts);
    var grid = gridOf(inst, opts);
    if (!grid) return { ok: false, reason: "no_sheet" };
    if (readOnly()) return { ok: false, reason: "read_only" };
    if (!protectionAllows(op)) return { ok: false, reason: "protected" };
    if (!connected(collab())) return { ok: false, reason: "offline" };
    return { ok: true, reason: "", inst: inst, grid: grid };
  }
  function selection(opts) {
    var sel = null;
    if (window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function") {
      sel = window.SheetAdvanced.getSelection();
    }
    if (!sel && window.SheetCore && typeof window.SheetCore.getSelection === "function") {
      sel = window.SheetCore.getSelection();
    }
    if (!sel && opts && opts.grid) {
      if (typeof opts.grid.selectedRow === "number") {
        sel = { startRow: opts.grid.selectedRow, endRow: opts.grid.selectedRow };
      }
    }
    return sel;
  }
  function bounds(op) {
    var inst = activeInstance();
    var grid = gridOf(inst);
    var d = defaults();
    var ws = inst && typeof inst.worksheetIndex === "number" ? inst.worksheetIndex : (d.WORKSHEET_INDEX || 0);
    var sel = selection({ grid: grid });
    var at = sel ? Math.min(sel.startRow, sel.endRow) : (grid && typeof grid.selectedRow === "number" ? grid.selectedRow : 0);
    var count = op === "delete" && sel ? Math.abs(sel.endRow - sel.startRow) + 1 : 1;
    return { ws: ws, at: at, count: count };
  }

  function generateId(actor, op, at) {
    seq += 1;
    return String(actor || "local") + ":" + op + ":" + at + ":" + Date.now().toString(36) + ":" + seq;
  }

  function run(op, opts) {
    opts = opts || {};
    var avail = availability(op, opts);
    var inst = avail.inst || activeInstance(opts);
    var grid = avail.grid || gridOf(inst, opts);
    var b = bounds(op);
    var ws = typeof opts.worksheetIndex === "number" ? opts.worksheetIndex : b.ws;
    var at = typeof opts.at === "number" ? opts.at : b.at;
    var count = typeof opts.count === "number" ? opts.count : b.count;
    var out = { ok: false, op: op, at: at, count: count, worksheet_index: ws };
    if (!avail.ok) {
      out.reason = avail.reason;
      if (avail.reason === "protected") {
        toast(tr("sheet-ctrl-prot-status-locked", "Protected - enforced by the server"), true);
      } else if (avail.reason === "read_only") {
        toast(tr("sheet-ctrl-review-readonly", "Read-only review. Only the workbook owner can change the policy."), true);
      } else if (avail.reason === "offline") {
        toast(tr("collab-unavailable", "Collaboration unavailable"), true);
      }
      return out;
    }
    if (!(count > 0) || count > 1048576 || at < 0 || at > 1048576) {
      out.reason = "invalid_range";
      return out;
    }
    var c = collab();
    var user = c && typeof c.getUser === "function" ? c.getUser() : null;
    var controlId = opts.control_id || generateId(user && user.id, op, at);
    var snapshot = rowState().snapshotLocal(inst, grid);
    rowState().applyLocal(inst, grid, ws, op, at, count);
    var payload = {
      op: op,
      at: at,
      count: count,
      worksheet_index: ws,
      control_id: controlId,
    };
    pending.set(controlId, {
      op: op, at: at, count: count, worksheet_index: ws,
      inst: inst, grid: grid, snapshot: snapshot,
    });
    if (!c.send("row_op", payload)) {
      pending.delete(controlId);
      rowState().restoreLocal(snapshot, inst, grid);
      out.reason = "send_failed";
      return out;
    }
    return {
      ok: true, queued: true, control_id: controlId,
      op: op, at: at, count: count, worksheet_index: ws,
    };
  }

  function announceRefusal(msg) {
    var reason = msg && (msg.code || msg.reason) || "";
    if (reason === "worksheet_protected" || reason === "protected") {
      toast(tr("sheet-ctrl-prot-status-locked", "Protected - enforced by the server"), true);
    } else {
      toast(tr("collab-unavailable", "Collaboration unavailable"), true);
    }
  }

  function settlePending(list, refused, msg) {
    list.forEach(function (entry) {
      pending.delete(entry.id);
      if (refused) rowState().restoreLocal(entry.value.snapshot, entry.value.inst, entry.value.grid);
      else {
        applied.add(entry.id);
        observeVersion(entry.value.inst, msg && msg.version);
        refreshGrid(entry.value.grid);
      }
    });
  }

  function pendingEntries(id) {
    if (id != null && pending.has(String(id))) {
      return [{ id: String(id), value: pending.get(String(id)) }];
    }
    if (id != null) return [];
    var list = [];
    pending.forEach(function (value, key) { list.push({ id: key, value: value }); });
    return list;
  }

  function handleApplied(msg) {
    var id = msg && (msg.control_id || msg.id);
    var list = pendingEntries(id);
    if (!list.length && id && !applied.has(String(id))) {
      list = [{ id: String(id), value: {
        inst: activeInstance(), grid: gridOf(activeInstance()),
        snapshot: null, op: msg.op, at: msg.at, count: msg.count,
        worksheet_index: msg.worksheet_index,
      } }];
      if (msg.op && typeof msg.at === "number") {
        rowState().applyLocal(list[0].value.inst, list[0].value.grid,
          msg.worksheet_index || 0, msg.op, msg.at, msg.count || 1);
      }
    }
    settlePending(list, false, msg);
    syncButtons();
    return true;
  }

  function handleRefused(msg) {
    if (!pending.size) return false;
    var id = msg && (msg.control_id || msg.id);
    var list = pendingEntries(id);
    if (!list.length) list = pendingEntries(null);
    settlePending(list, true, msg);
    announceRefusal(msg);
    syncButtons();
    return true;
  }

  function handleRemoteRowOp(msg) {
    var detail = null;
    if (msg && typeof msg.content === "string") {
      try { detail = JSON.parse(msg.content); } catch (_) { detail = null; }
    }
    if (!detail) detail = msg || {};
    var op = detail.op;
    var ws = typeof detail.worksheet_index === "number" ? detail.worksheet_index : (msg.worksheet_index || 0);
    var at = typeof detail.at === "number" ? detail.at : (typeof msg.row === "number" ? msg.row : null);
    var count = typeof detail.count === "number" ? detail.count : 1;
    var controlId = detail.control_id || msg.control_id;
    if (!op || at === null) return false;
    if (controlId && applied.has(String(controlId))) return true;
    var inst = activeInstance();
    var grid = gridOf(inst);
    if (!inst && !grid) return false;
    rowState().applyLocal(inst, grid, ws, op, at, count);
    if (controlId) applied.add(String(controlId));
    if (typeof detail.version === "number") observeVersion(inst, detail.version);
    else if (typeof msg.seq === "number") observeVersion(inst, msg.seq);
    try {
      document.dispatchEvent(new CustomEvent("gb-sheet-row-op", {
        detail: { op: op, at: at, count: count, worksheet_index: ws, control_id: controlId },
        bubbles: true,
      }));
    } catch (_) { /* CustomEvent unavailable in minimal test sandboxes */ }
    refreshGrid(grid);
    syncButtons();
    return true;
  }

  function handleFrame(msg) {
    if (!msg || !msg.msg_type) return false;
    if (msg.msg_type === "row_applied") return handleApplied(msg);
    if (msg.msg_type === "row_op") return handleRemoteRowOp(msg);
    if (msg.msg_type === "refused" && pending.size) {
      var code = String(msg.code || msg.reason || "");
      if (code === "worksheet_protected" || code === "unknown_worksheet" ||
          code === "invalid_count" || code === "out_of_bounds" ||
          code === "not_permitted" || code === "refused") {
        return handleRefused(msg);
      }
    }
    return false;
  }

  function watch(c) {
    if (!c || c.__sheetRowOpsWatched) return;
    var original = c._dispatch;
    if (typeof original !== "function") return;
    c.__sheetRowOpsWatched = true;
    c._dispatch = function (msg) {
      try {
        if (handleFrame(msg)) return;
      } catch (error) {
        if (window.gbLogError) window.gbLogError(error, "sheet-row-ops:frame");
      }
      return original.apply(this, arguments);
    };
  }

  function button(id) {
    return document.getElementById(id) || null;
  }
  function syncButtons() {
    [["insertRowsBtn", "insert"], ["deleteRowsBtn", "delete"]].forEach(function (pair) {
      var el = button(pair[0]);
      if (!el) return;
      var avail = availability(pair[1]);
      el.disabled = !avail.ok;
      if (!avail.ok) el.setAttribute("data-row-op-reason", avail.reason);
      else el.removeAttribute("data-row-op-reason");
    });
  }
  function bindButtons() {
    var insert = button("insertRowsBtn");
    var del = button("deleteRowsBtn");
    if (insert) insert.onclick = function (e) {
      if (e && e.preventDefault) e.preventDefault();
      run("insert");
    };
    if (del) del.onclick = function (e) {
      if (e && e.preventDefault) e.preventDefault();
      run("delete");
    };
    syncButtons();
  }

  var api = {
    insertRows: function (opts) { return run("insert", opts); },
    insertRow: function (opts) { return run("insert", opts); },
    deleteRows: function (opts) { return run("delete", opts); },
    deleteRow: function (opts) { return run("delete", opts); },
    availability: availability,
    syncButtons: syncButtons,
    applyLocal: function (inst, grid, ws, op, at, count) {
      return rowState().applyLocal(inst, grid, ws, op, at, count);
    },
    handleFrame: handleFrame,
    rebasePoint: function (point, op, at, count) {
      var lib = shiftLib();
      return lib ? lib.rebasePoint(point, op, at, count) : null;
    },
    rebaseSelection: function (sel, op, at, count) {
      var lib = shiftLib();
      return lib ? lib.rebaseSelection(sel, op, at, count) : null;
    },
    shiftFormula: function (formula, op, at, count, opts) {
      var lib = shiftLib();
      return lib ? lib.shiftFormula(formula, op, at, count, opts) : String(formula);
    },
    pendingCount: function () { return pending.size; },
    watch: function () { watch(collab()); },
  };
  window.SheetRowOps = api;
  if (window.SheetCore) {
    window.SheetCore.insertRows = api.insertRows;
    window.SheetCore.deleteRows = api.deleteRows;
    window.SheetCore.rebaseSelection = api.rebaseSelection;
    window.SheetCore.shiftFormulaRows = api.shiftFormula;
  }

  function boot() {
    watch(collab());
    bindButtons();
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  if (document.addEventListener) {
    ["gb-sheet-selection", "gb-sheet-tab", "htmx:afterSwap"].forEach(function (name) {
      document.addEventListener(name, function () { syncButtons(); });
    });
  }
  if (window.addEventListener) {
    window.addEventListener("online", syncButtons);
    window.addEventListener("offline", syncButtons);
  }
  setTimeout(function () {
    watch(collab());
    syncButtons();
  }, 0);
})(typeof window !== "undefined" ? window : globalThis);
