"use strict";
/*
 * Keyboard, navigation, fill and the server history for the sheet (#3210).
 *
 * Split out of 04_undo.js so that file stays the history/adapters module and
 * this one owns the entry points: key bindings, fill recording, and the
 * transport that asks the server to plan an undo. Fill records one atomic entry
 * through `SheetUndo.pushEntry`, which also registers the change set on the
 * shared per-author engine, so Ctrl+D / Ctrl+R stay undoable as a single step.
 *
 * #3210 — the server keeps the authoritative per-author history
 * (`botsheet/src/collaboration/undo.rs`). `undo`/`redo` frames reach it over the
 * collaboration socket and answer with `undo_ack` / `undo_refused`; the inverse
 * cells in the ack are what this browser repaints. The local `GBUndoEngine`
 * stack remains the offline path, so a disconnected tab keeps undoing.
 */
(function () {
  let pending = null;      // "undo" | "redo" while a frame is in flight
  let pendingTimer = null;
  let serverDepth = null;  // undo steps the server last reported for us

  function undoApi() {
    return window.SheetUndo || null;
  }

  function tr(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    return fallback || key;
  }

  function collab() {
    return window.GBCollab || null;
  }

  function docId() {
    if (window.SheetCore && window.SheetCore.currentSheetId) return window.SheetCore.currentSheetId();
    return window.__SHEET_INITIAL_ID || "current";
  }

  function socketOpen() {
    const c = collab();
    return !!(c && typeof c.isConnected === "function" && c.isConnected() &&
      c.ws && c.ws.readyState === 1);
  }

  function refreshGrid(g) {
    if (!g) return;
    const sv = window.SheetVersion;
    if (sv && typeof sv.forceRangeRefresh === "function") return sv.forceRangeRefresh(g);
    g.lastRenderedRange = null; if (g.requestRange) g.requestRange(null, { force: true });
  }
  /** Repaint the cells the server committed, at most once per seq. */
  function applyRemoteCells(cells, version) {
    const api = undoApi();
    const g = api && api.grid ? api.grid() : null;
    if (version && window.SheetVersion && window.SheetVersion.observe) {
      window.SheetVersion.observe(docId(), version);
    }
    let touched = false;
    (cells || []).forEach(function (cell) {
      if (!cell) return;
      const msg = {
        row: cell.row,
        col: cell.col,
        worksheet_index: cell.worksheet_index,
        value: cell.value,
        formula: cell.formula,
        display_value: cell.display_value,
        seq: cell.seq,
        user_id: api && api.me ? api.me() : "",
      };
      if (window.SheetVersion && window.SheetVersion.applyRemote) {
        window.SheetVersion.applyRemote(docId(), g, msg);
        touched = true;
        return;
      }
      if (!g || !g.cells) return;
      const key = cell.row + "," + cell.col;
      const data = g.cells.get(key) || {};
      data.value = cell.value == null ? "" : String(cell.value);
      if (typeof g.cells.applyServer === "function") g.cells.applyServer(key, data);
      else g.cells.set(key, data);
      touched = true;
    });
    // The ack only carries changed operands: dependents (formulas) and any
    // range fetch issued before the ack need one authoritative server read.
    if (touched) refreshGrid(g);
  }
  function settle(direction, applied) {
    pending = null;
    if (pendingTimer) { clearTimeout(pendingTimer); pendingTimer = null; }
    const api = undoApi();
    if (api && api.settledRemote) api.settledRemote(direction, applied);
  }

  function onAck(msg) {
    const direction = pending || "undo";
    if (msg && typeof msg.remaining === "number") serverDepth = msg.remaining;
    applyRemoteCells(msg && msg.applied, msg && msg.version);
    settle(direction, true);
    const api = undoApi();
    const applied = msg && msg.applied ? msg.applied.length : 0;
    if (api && api.showToast && msg && msg.skipped && applied) {
      api.showToast(tr("collab-undo-partial",
        "Undid only your own changes: { $count } cell(s) belong to a collaborator.",
        { count: msg.skipped }));
    }
  }

  function onRefused(msg) {
    const direction = pending || "undo";
    // `empty` means the server holds no step for this author (the process
    // restarted since the edit): nothing was spent on either side, and the next
    // press falls back to the local stack. Any other reason spent the step, so
    // the local stack must stop offering it.
    const empty = !!msg && msg.reason === "empty";
    if (empty) serverDepth = 0;
    settle(direction, empty ? null : false);
    const api = undoApi();
    if (!api || !api.showToast || empty) return;
    api.showToast(tr("collab-undo-skipped",
      "A collaborator changed this cell — nothing was undone."));
  }

  const REPLIES = { undo_ack: onAck, undo_refused: onRefused };

  /**
   * Routes the control replies the sheet's own message callback cannot see.
   * The collaboration socket dispatches every inbound frame through one
   * method; the sheet's handler lives in the boot module and only knows
   * presence/edits, so the two control replies are claimed here and every
   * other frame is passed through untouched.
   */
  function watch(c) {
    if (!c || c.__sheetHistoryWatched) return;
    const original = c._dispatch;
    if (typeof original !== "function") return;
    c.__sheetHistoryWatched = true;
    c._dispatch = function (msg) {
      const handle = msg && REPLIES[msg.msg_type];
      if (handle) {
        try {
          handle(msg);
        } catch (error) {
          if (window.gbLogError) window.gbLogError(error, "sheet-history:reply");
        }
        return;
      }
      return original.apply(this, arguments);
    };
  }

  /**
   * Asks the server to undo/redo the caller's latest step. Returns false when
   * there is no live socket, so the caller keeps the local (offline) path.
   */
  function request(direction) {
    const c = collab();
    watch(c);
    if (!socketOpen()) return false;
    if (pending) return true;
    if (!c.send(direction, {})) return false;
    pending = direction;
    // A frame that is never answered must not swallow the next keystroke.
    if (pendingTimer) clearTimeout(pendingTimer);
    pendingTimer = setTimeout(function () {
      pending = null;
      pendingTimer = null;
    }, 5000);
    return true;
  }

  window.SheetHistoryRemote = {
    request: request,
    available: socketOpen,
    /** Undo steps the server last reported, or null while unknown. */
    depth: function () { return serverDepth; },
  };

  // Install the reply route now: an undo_ack can arrive for a request another
  // module made (a toolbar button) before this file's first keystroke.
  watch(collab());

  function grid() {
    const api = undoApi();
    return api && api.grid ? api.grid() : null;
  }

  function sheetApi() {
    const api = undoApi();
    return api && api.api ? api.api() : null;
  }

  function colName(idx) {
    const api = undoApi();
    if (api && api.colName) return api.colName(idx);
    let n = idx + 1;
    let s = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

  function hasValue(r, c) {
    const data = grid().cells.get(r + "," + c);
    return !!(data && (data.value || data.formula));
  }

  function jumpEdge(dr, dc) {
    const g = grid();
    if (!g) return;
    let r = g.selectedRow || 0;
    let c = g.selectedCol || 0;
    const startHas = hasValue(r, c);
    if (dr !== 0) {
      if (startHas) {
        while (r + dr >= 0 && r + dr < g.totalRows && hasValue(r + dr, c)) r += dr;
      } else {
        while (r + dr >= 0 && r + dr < g.totalRows && !hasValue(r + dr, c)) r += dr;
      }
    }
    if (dc !== 0) {
      if (startHas) {
        while (c + dc >= 0 && c + dc < g.totalCols && hasValue(r, c + dc)) c += dc;
      } else {
        while (c + dc >= 0 && c + dc < g.totalCols && !hasValue(r, c + dc)) c += dc;
      }
    }
    g.selectCell(r, c);
  }

  function fillDirection(dr, dc) {
    const g = grid();
    const api = undoApi();
    if (!g || !api) return;
    if (g.selectedRow == null || g.selectedCol == null) return;
    const sel = window.SheetAdvanced && window.SheetAdvanced.getSelection
      ? window.SheetAdvanced.getSelection() : null;
    const r1 = sel ? sel.startRow : g.selectedRow;
    const c1 = sel ? sel.startCol : g.selectedCol;
    const r2 = sel ? sel.endRow : g.selectedRow;
    const c2 = sel ? sel.endCol : g.selectedCol;
    window.__gbSuspendUndo = true;
    const keys = [];
    const updates = [];
    const rangeKeys = [];
    for (let r = r1; r <= r2; r++) {
      for (let c = c1; c <= c2; c++) {
        rangeKeys.push(r + "," + c);
      }
    }
    const beforeSnapshot = api.snapshot(rangeKeys);
    const writer = sheetApi();
    for (let r = r1; r <= r2; r++) {
      for (let c = c1; c <= c2; c++) {
        const srcR = r - dr;
        const srcC = c - dc;
        if (srcR < 0 || srcC < 0) continue;
        const src = g.cells.get(srcR + "," + srcC);
        if (!src) continue;
        const val = src.formula || (src.value != null ? src.value : "");
        if (window.SheetClipboard && window.SheetClipboard.writeCell) {
          window.SheetClipboard.writeCell(g, r, c, val, !!src.formula);
        } else {
          g.cells.set(r + "," + c, src.formula
            ? { value: "", formula: src.formula }
            : { value: src.value != null ? src.value : "" });
        }
        keys.push(r + "," + c);
        if (writer) updates.push(writer.updateCell(colName(c) + (r + 1), val));
      }
    }
    Promise.all(updates).then(function () {
      window.__gbSuspendUndo = false;
      const after = {};
      keys.forEach(function (k) {
        const d = g.cells.get(k);
        after[k] = d ? { value: d.value != null ? String(d.value) : "", formula: d.formula || "" } : null;
      });
      api.pushEntry(dr !== 0 ? "Fill Down" : "Fill Right", beforeSnapshot, after);
      g.lastRenderedRange = null;
      g.requestRange();
      api.updateButtons();
    });
  }

  function onKeyDown(e) {
    const g = grid();
    if (!g) return;
    if (g.editingCell != null) return;
    const target = e.target;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT" || target.isContentEditable)) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = String(e.key || "").toLowerCase();

    if (mod && key === "z") {
      e.preventDefault();
      if (e.shiftKey) window.SheetUndo.redo();
      else window.SheetUndo.undo();
      return;
    }
    if (mod && key === "y") {
      e.preventDefault();
      window.SheetUndo.redo();
      return;
    }
    if (mod && key === "a") {
      e.preventDefault();
      if (window.SheetAdvanced && window.SheetAdvanced.setRange) {
        window.SheetAdvanced.setRange(0, 0, g.totalRows - 1, g.totalCols - 1);
      }
      g.selectCell(0, 0);
      return;
    }
    if (mod && key === "d") {
      e.preventDefault();
      fillDirection(1, 0);
      return;
    }
    if (mod && key === "r") {
      e.preventDefault();
      fillDirection(0, 1);
      return;
    }
    if (mod && e.key === "ArrowDown" && !e.shiftKey) { e.preventDefault(); jumpEdge(1, 0); return; }
    if (mod && e.key === "ArrowUp" && !e.shiftKey) { e.preventDefault(); jumpEdge(-1, 0); return; }
    if (mod && e.key === "ArrowRight" && !e.shiftKey) { e.preventDefault(); jumpEdge(0, 1); return; }
    if (mod && e.key === "ArrowLeft" && !e.shiftKey) { e.preventDefault(); jumpEdge(0, -1); return; }
    if (mod && e.key === "Home") {
      e.preventDefault();
      g.selectCell(g.selectedRow, 0);
      return;
    }
    if (mod && e.key === "End") {
      e.preventDefault();
      g.selectCell(g.selectedRow, g.totalCols - 1);
      return;
    }
    if (mod && e.key === "PageUp") {
      e.preventDefault();
      g.selectCell(Math.max(0, g.selectedRow - 40), g.selectedCol);
      return;
    }
    if (mod && e.key === "PageDown") {
      e.preventDefault();
      g.selectCell(Math.min(g.totalRows - 1, g.selectedRow + 40), g.selectedCol);
      return;
    }
  }
  /* --------------------------------------------- undo entry points (#3210) */

  function editOwner(ctx) {
    const api = window.SheetUndoOwner;
    return api && api.resolve ? api.resolve(ctx) : null;
  }
  /**
   * The user's edit reaches the grid through `SheetAPI.updateCell`. Capturing
   * it here keeps 04_undo the history/adapters module and this file the entry
   * points (keys, fill, buttons, edit capture).
   */
  function wrapUpdateCell() {
    const writer = sheetApi();
    const api = undoApi();
    if (!writer || !api || writer.__undoWrapped) return;
    writer.__undoWrapped = true;
    const orig = writer.updateCell.bind(writer);
    writer.updateCell = function (ref, value) {
      const rest = Array.prototype.slice.call(arguments, 2);
      const owner = editOwner(rest[0]);
      const suspended = window.__gbSuspendUndo === true;
      const p = api.parseRef ? api.parseRef(ref) : null;
      const key = p ? p.row + "," + p.col : null;
      const g = owner ? owner.grid : grid();
      const before = key && g ? g.cells.get(key) : null;
      const strVal = value == null ? "" : String(value);
      if (!suspended && !strVal.startsWith("=") && key && window.SheetCore && window.SheetCore.validateEdit) {
        const check = window.SheetCore.validateEdit(p.row, p.col, strVal);
        if (!check.valid && !check.advisory) {
          api.showToast(check.message || tr("sheet-invalid-value", "Invalid value"));
          if (g && g.bodyInner) {
            const node = g.bodyInner.querySelector('[data-row="' + p.row + '"][data-col="' + p.col + '"]');
            if (node) {
              const cur = g.cells.get(key);
              node.textContent = cur && cur.value != null ? cur.value : "";
              window.SheetDefaults?.syncCellLines?.(node);
              node.blur();
            }
          }
          return Promise.resolve(null);
        }
      }
      const res = orig.apply(writer, [ref, value].concat(rest));
      // A guardrail refusal resolves with {ok:false}. Nothing was written, so
      // nothing may be recorded as undoable.
      if (!suspended && key) {
        const oldSnap = {};
        oldSnap[key] = before ? { value: before.value != null ? String(before.value) : "", formula: before.formula || "" } : null;
        const newValue = value == null ? "" : String(value);
        const newSnap = {};
        newSnap[key] = { value: newValue.startsWith("=") ? "" : newValue, formula: newValue.startsWith("=") ? newValue : (before ? before.formula || "" : "") };
        res.then(function (result) {
          // A queued (offline) write still happened locally: keep it undoable.
          if (result && result.ok === false && !result.queued) return;
          api.pushEntry("Edit", oldSnap, newSnap, owner);
          api.updateButtons();
        });
      }
      return res;
    };
  }
  /** Undo/redo buttons plus the edit wrap, once the sheet API is present. */
  function wireUndo() {
    if (!sheetApi()) {
      setTimeout(wireUndo, 100);
      return;
    }
    wrapUpdateCell();
    const buttonFor = (window.SheetUndo && window.SheetUndo.buttonFor) || function (direction) {
      return document.getElementById(direction === "redo" ? "sheetRedoBtn" : "sheetUndoBtn") ||
        document.getElementById(direction === "redo" ? "redoBtn" : "undoBtn");
    };
    const ub = buttonFor("undo");
    const rb = buttonFor("redo");
    const undoTitle = window.gbT ? window.gbT("action-undo", "Undo (Ctrl+Z)") : "Undo (Ctrl+Z)";
    const redoTitle = window.gbT ? window.gbT("action-redo", "Redo (Ctrl+Y)") : "Redo (Ctrl+Y)";
    if (ub) {
      ub.onclick = function (e) { e.preventDefault(); window.SheetUndo.undo(); };
      ub.setAttribute("title", undoTitle);
    }
    if (rb) {
      rb.onclick = function (e) { e.preventDefault(); window.SheetUndo.redo(); };
      rb.setAttribute("title", redoTitle);
    }
    if (window.SheetUndo && window.SheetUndo.updateButtons) window.SheetUndo.updateButtons();
  }

  function bind() {
    if (document.__saUndoKeysBound) return;
    document.__saUndoKeysBound = true;
    document.addEventListener("keydown", onKeyDown, true);
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();

  // The button/edit wiring waits for SheetAPI, exactly like the undo module did.
  setTimeout(wireUndo, 0);
})();
