"use strict";
(function () {
  const MAX_UNDO = 100;
  let undoStack = [], redoStack = [], pendingBulk = null, boundDocument = null;
  function grid() { return window.SheetVirtualGrid || null; }
  function api() { return window.SheetAPI || null; }
  function me() {
    try {
      const user = window.GBCollab && window.GBCollab.getUser ? window.GBCollab.getUser() : null;
      if (user && user.id) return String(user.id);
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "sheet-undo:me");
    }
    return "local";
  }
  function engine() {
    const shared = window.GBUndoEngine;
    if (!shared || typeof shared.configure !== "function") return null;
    const who = me();
    if (!shared.__sheetBound) {
      shared.__sheetBound = true;
      // The engine keys a cell by its anchor, the grid by its coordinates (04_undo_anchors.js).
      const anchored = window.SheetAnchors && window.SheetAnchors.adapters
        ? window.SheetAnchors.adapters(readKey, applyKey, persistKey)
        : { read: readKey, apply: applyKey, persist: persistKey };
      shared.configure({
        actor: who,
        app: "sheet",
        read: anchored.read,
        apply: anchored.apply,
        persist: anchored.persist,
      });
    } else if (who !== "local" && shared.actor && shared.actor() === "local") {
      // The collaboration identity arrives after boot; keep every entry under the real author.
      shared.setActor(who);
    }
    return shared;
  }
  function cellText(key) {
    const g = grid(), data = g && g.cells ? g.cells.get(key) : null;
    return data ? (data.formula || (data.value != null ? String(data.value) : "")) : "";
  }
  function readKey(key) { return cellText(key); }
  let renderPending = false, pendingKeyWrites = 0, keyWriteAccepted = false;
  function settleKeyWrite(result) {
    if (result && (result.success === true || result.ok === true)) keyWriteAccepted = true;
    pendingKeyWrites = Math.max(0, pendingKeyWrites - 1);
    if (pendingKeyWrites > 0) return;
    const force = keyWriteAccepted;
    keyWriteAccepted = false;
    const g = force ? grid() : null;
    if (!g) return;
    const sv = window.SheetVersion;
    if (sv && typeof sv.forceRangeRefresh === "function") return sv.forceRangeRefresh(g);
    g.lastRenderedRange = null;
    if (typeof g.requestRange === "function") g.requestRange(null, { force: true });
  }
  function applyKey(key, value) {
    const g = grid();
    if (!g || !g.cells) return;
    const text = value == null ? "" : String(value);
    const isFormula = text.charAt(0) === "=";
    const next = Object.assign({}, g.cells.get(key) || {}, { value: isFormula ? "" : text, formula: isFormula ? text : undefined });
    g.cells.set(key, next);
    const parts = String(key).split(",");
    const node = g.bodyInner
      ? g.bodyInner.querySelector('[data-row="' + parts[0] + '"][data-col="' + parts[1] + '"]')
      : null;
    if (node) node.textContent = text;
    window.SheetDefaults?.syncCellLines?.(node, text);
    // A bulk undo touches many cells: coalesce the repaint into one pass.
    if (renderPending) return;
    renderPending = true;
    setTimeout(function () {
      renderPending = false;
      const current = grid();
      if (!current) return;
      current.lastRenderedRange = null;
      if (typeof current.requestRange === "function") current.requestRange();
    }, 0);
  }
  function persistKey(key, value) {
    const a = api();
    const parts = String(key).split(",");
    const row = parseInt(parts[0], 10);
    const col = parseInt(parts[1], 10);
    if (!a || isNaN(row) || isNaN(col)) return null;
    const previous = window.__gbSuspendUndo;
    window.__gbSuspendUndo = true;
    let result = null;
    try {
      result = a.updateCell(colName(col) + (row + 1), value == null ? "" : String(value));
    } finally {
      window.__gbSuspendUndo = previous;
    }
    if (result && typeof result.then === "function") {
      pendingKeyWrites += 1;
      result.then(settleKeyWrite, function () { settleKeyWrite(null); });
    }
    return result;
  }
  // Pop the newest entry that belongs to this author; leave peer entries untouched.
  function popMine(stack) {
    const who = me();
    for (let i = stack.length - 1; i >= 0; i--) {
      if (!stack[i].author || stack[i].author === who) return stack.splice(i, 1)[0];
    }
    return null;
  }
  // #3210 — anchors restart per document: a closed workbook's history is dropped.
  function bindDocument() {
    const anchors = window.SheetAnchors;
    if (!anchors || typeof anchors.ensure !== "function") return false;
    const changed = anchors.ensure();
    const documentKey = String(anchors.docId() || "current");
    // `undo()` and `redo()` call this guard before every action. Rebinding the
    // same workbook must not erase the stack that the button is about to use.
    if (!changed && boundDocument === documentKey) return true;
    boundDocument = documentKey;
    undoStack = [];
    redoStack = [];
    pendingBulk = null;
    return true;
  }
  // null when revertible, else `other` worksheet or `orphaned` cell.
  function blockedReason(entry) {
    const anchors = window.SheetAnchors;
    if (!anchors || typeof anchors.statusOf !== "function") return null;
    for (const key in entry.anchors || {}) {
      const state = anchors.statusOf(entry.anchors[key]);
      if (state === "other" || state === "orphaned") return state;
    }
    return null;
  }
  // Nothing was spent: keep the step for its own worksheet/document, never retarget the visible sheet.
  function refuse(entry, stack, reason) {
    stack.push(entry);
    showToast(reason === "orphaned"
      ? t("collab-undo-cell-gone", "That cell is no longer on the sheet — nothing was undone.")
      : t("collab-undo-other-worksheet", "That change is on another worksheet — switch to it to undo."));
    updateButtons();
    return false;
  }
  // #3210 — with a live socket the server plans the inverse; otherwise local.
  function remoteStep(direction) {
    const remote = window.SheetHistoryRemote;
    return !!(remote && remote.request(direction) === true);
  }
  // Whether the server holds a step to take; unknown depth still offers it.
  function serverHas(direction) {
    const remote = window.SheetHistoryRemote;
    if (!remote || !remote.available()) return false;
    const depth = remote.depth();
    return direction === "undo" && (depth === null || depth > 0);
  }
  function t(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    return fallback || key;
  }
  const colName = window.SheetCore.colName;
  function parseRef(ref) {
    const m = String(ref).match(/^([A-Z]+)(\d+)$/);
    if (!m) return null;
    let n = 0;
    for (let i = 0; i < m[1].length; i++) n = n * 26 + (m[1].charCodeAt(i) - 64);
    return { row: parseInt(m[2], 10) - 1, col: n - 1 };
  }
  function snapshot(keys) {
    const g = grid();
    const snap = {};
    for (const k of keys) {
      const d = g.cells.get(k);
      snap[k] = d ? { value: d.value != null ? String(d.value) : "", formula: d.formula || "" } : null;
    }
    return snap;
  }
  function formatSnapshot(keys) {
    const handler = window.SheetFormatUndo;
    return handler && typeof handler.snapshot === "function" ? handler.snapshot(keys) : {};
  }
  function formatStep(direction, entry, stack) {
    const handler = window.SheetFormatUndo;
    if (!handler || typeof handler.apply !== "function") return true;
    if (direction === "undo") handler.apply(entry.old, entry.new, entry.owner);
    else handler.apply(entry.new, entry.old, entry.owner);
    return true;
  }
  function persistSnapshot(snap, owner) {
    const a = api();
    if (!a) return;
    const updates = [];
    for (const k in snap) {
      const p = k.split(",");
      const row = parseInt(p[0], 10);
      const col = parseInt(p[1], 10);
      if (isNaN(row) || isNaN(col)) continue;
      const val = snap[k] === null ? "" : (snap[k].formula || snap[k].value);
      updates.push(a.updateCell(colName(col) + (row + 1), val, owner && owner.ctx));
    }
    Promise.all(updates).then(function (results) {
      const g = owner ? owner.grid : grid();
      if (!g) return;
      const accepted = results.some(function (result) { return result && (result.success === true || result.ok === true); });
      g.lastRenderedRange = null;
      // Force one authoritative range read so recalculated dependents match the server after inverse writes.
      if (accepted && window.SheetVersion && typeof window.SheetVersion.forceRangeRefresh === "function") {
        window.SheetVersion.forceRangeRefresh(g);
      } else if (accepted && typeof g.requestRange === "function") g.requestRange(null, { force: true });
      else if (typeof g.requestRange === "function") g.requestRange();
    });
  }
  // #3900 — an owner captured at edit time keeps the inverse on its own workbook/worksheet.
  function applySnapshot(snap, owner) {
    const g = owner && owner.grid
      ? owner.grid
      : (owner && owner.foreign ? null : grid());
    if (!g) return;
    for (const k in snap) {
      const cell = snap[k];
      const parts = String(k).split(",");
      const write = window.SheetClipboard && window.SheetClipboard.writeCell;
      const value = cell === null ? "" : (cell.formula || cell.value);
      if (write) write(g, parseInt(parts[0], 10), parseInt(parts[1], 10), value, !!(cell && cell.formula));
      else g.cells.set(k, { value: value, formula: cell && cell.formula ? cell.formula : undefined });
    }
    g.lastRenderedRange = null;
    g.requestRange();
  }
  function pushEntry(label, oldSnap, newSnap, owner) {
    bindDocument();
    const anchors = owner && owner.foreign ? {} : cellAnchors(newSnap);
    const shared = engine();
    if (shared && !(owner && owner.foreign) && !shared.noteBulk(changesOf({ old: oldSnap, new: newSnap, anchors: anchors }))) return;
    const entry = { label: label, old: oldSnap, new: newSnap, anchors: anchors, author: me(), owner: owner || null };
    undoStack.push(entry);
    if (undoStack.length > MAX_UNDO) undoStack.shift();
    redoStack = [];
  }
  // Stamp each changed cell with its anchor so rows/columns/worksheets can move (#3210).
  function cellAnchors(snap) {
    const anchors = {};
    const registry = window.SheetAnchors;
    if (!registry || typeof registry.keyFor !== "function") return anchors;
    for (const key in snap) anchors[key] = registry.keyFor(key);
    return anchors;
  }
  // Flatten a snapshot entry into the engine's {key, before, after} contract; engine key is the anchor.
  function changesOf(entry) {
    const changes = [];
    for (const key in entry.new) {
      const before = entry.old[key];
      const after = entry.new[key];
      const anchor = entry.anchors && entry.anchors[key];
      changes.push({
        key: anchor === undefined ? key : anchor,
        before: before === null ? "" : (before.formula || before.value || ""),
        after: after === null ? "" : (after.formula || after.value || ""),
      });
    }
    return changes;
  }
  function persistQuietly(snap, owner) {
    const previous = window.__gbSuspendUndo;
    window.__gbSuspendUndo = true;
    try {
      persistSnapshot(snap, owner);
    } finally {
      window.__gbSuspendUndo = previous;
    }
  }
  function undoButton(direction) {
    const scoped = direction === "redo" ? "sheetRedoBtn" : "sheetUndoBtn", legacy = direction === "redo" ? "redoBtn" : "undoBtn";
    const app = document.getElementById("sheet-app") || (document.querySelector && document.querySelector('[data-gb-app="sheets"]')), host = app && app.closest ? (app.closest(".gb-window-content") || app) : app;
    const local = host && host.querySelector ? (host.querySelector("#" + scoped) || host.querySelector("#" + legacy)) : null;
    return local || document.getElementById(scoped) || document.getElementById(legacy);
  }
  window.SheetUndo = {
    bindDocument: function () { return bindDocument(); },
    updateButtons: function () { updateButtons(); },
    beforeBulk: function (label, keys) { pendingBulk = { label: label, keys: keys, old: snapshot(keys) }; },
    recordBulk: function () {
      if (!pendingBulk) return;
      const snap = snapshot(pendingBulk.keys);
      pushEntry(pendingBulk.label, pendingBulk.old, snap);
      pendingBulk = null;
    },
    cancelBulk: function () { pendingBulk = null; },
    formatSnapshot: formatSnapshot,
    recordFormat: function (label, before, after, owner) {
      bindDocument();
      const entry = { kind: "format", label: label, old: before, new: after, anchors: cellAnchors(after), author: me(), owner: owner || null };
      undoStack.push(entry);
      if (undoStack.length > MAX_UNDO) undoStack.shift();
      redoStack = [];
    },
    recordPaste: function (label, before, after, owner) {
      const h = window.SheetPasteUndo;
      if (!before || !after || (h && typeof h.equal === "function" && h.equal(before, after))) return;
      bindDocument();
      const entry = { kind: "paste", label: label, old: before, new: after, anchors: cellAnchors(after), author: me(), owner: owner || null };
      undoStack.push(entry);
      if (undoStack.length > MAX_UNDO) undoStack.shift();
      redoStack = [];
    },
    suspend: function () { window.__gbSuspendUndo = true; },
    resume: function () { window.__gbSuspendUndo = false; },
    undo: function () {
      bindDocument();
      const top = peekMine(undoStack);
      if (top && (top.kind === "format" || top.kind === "paste")) {
        const entry = popMine(undoStack);
        const away = blockedReason(entry);
        if (away) return refuse(entry, undoStack, away);
        redoStack.push(entry);
        if (entry.kind === "paste") window.SheetPasteUndo.apply(entry.old, entry.new, entry.owner);
        else formatStep("undo", entry, undoStack);
        updateButtons();
        return true;
      }
      if (remoteStep("undo")) { updateButtons(); return true; }
      const shared = engine();
      const entry = popMine(undoStack);
      if (!entry) return false;
      const foreign = !!(entry.owner && entry.owner.foreign);
      if (!foreign) {
        const away = blockedReason(entry);
        if (away) return refuse(entry, undoStack, away);
        if (shared) {
          const result = shared.undo();
          if (!result || !result.ok) {
            // A peer overwrote the cell since our edit: keep their value.
            showToast(t("collab-undo-skipped",
              "A collaborator changed this cell — nothing was undone."));
            updateButtons();
            return false;
          }
          redoStack.push(entry);
          if (result.skipped && result.skipped.length) {
            showToast(t("collab-undo-partial",
              "Undid only your own changes: { $count } cell(s) belong to a collaborator.",
              { count: result.skipped.length }));
          }
          updateButtons();
          return true;
        }
      }
      redoStack.push(entry);
      applySnapshot(entry.old, entry.owner);
      persistQuietly(entry.old, entry.owner);
      updateButtons();
      return true;
    },
    redo: function () {
      bindDocument();
      const top = peekMine(redoStack);
      if (top && (top.kind === "format" || top.kind === "paste")) {
        const entry = popMine(redoStack);
        const away = blockedReason(entry);
        if (away) return refuse(entry, redoStack, away);
        undoStack.push(entry);
        if (entry.kind === "paste") window.SheetPasteUndo.apply(entry.new, entry.old, entry.owner);
        else formatStep("redo", entry, redoStack);
        updateButtons();
        return true;
      }
      if (remoteStep("redo")) { updateButtons(); return true; }
      const shared = engine();
      const entry = popMine(redoStack);
      if (!entry) return false;
      const foreign = !!(entry.owner && entry.owner.foreign);
      if (!foreign) {
        const away = blockedReason(entry);
        if (away) return refuse(entry, redoStack, away);
        if (shared) {
          const result = shared.redo();
          if (!result || !result.ok) {
            showToast(t("collab-undo-skipped",
              "A collaborator changed this cell — nothing was redone."));
            updateButtons();
            return false;
          }
          undoStack.push(entry);
          updateButtons();
          return true;
        }
      }
      undoStack.push(entry);
      applySnapshot(entry.new, entry.owner);
      persistQuietly(entry.new, entry.owner);
      updateButtons();
      return true;
    },
    canUndo: function () {
      return undoStack.some(function (entry) { return !entry.author || entry.author === me(); }) || serverHas("undo");
    },
    canRedo: function () { return redoStack.some(function (entry) { return !entry.author || entry.author === me(); }); },
    // The server answered this author's latest step: move or drop the entry; the ack applies via SheetVersion.
    settledRemote: function (direction, applied) {
      if (applied === null) return;   // nothing spent on either side
      const undo = direction !== "redo";
      const entry = popMine(undo ? undoStack : redoStack);
      if (entry && applied !== false) (undo ? redoStack : undoStack).push(entry);
      const shared = engine();
      if (shared && typeof shared.stacksFor === "function") {
        const stacks = shared.stacksFor(me());
        const from = undo ? stacks.undo : stacks.redo;
        const to = undo ? stacks.redo : stacks.undo;
        const record = from.pop();
        if (record && applied !== false) to.push(record);
      }
      updateButtons();
    },
    // Consumers outside this module: 04a_undo_keys.js and 19_notes.js.
    grid: grid, api: api, buttonFor: undoButton,
    colName: colName,
    parseRef: parseRef,
    snapshot: snapshot,
    pushEntry: pushEntry,
    updateButtons: updateButtons,
    showToast: showToast,
    me: me,
    engine: engine,
    // #3607 — preview peeks without popping; a refused step keeps the local entry.
    peekEntry: function (direction) { return peekMine(direction === "redo" ? redoStack : undoStack); },
    restoreEntry: function (direction, entry) { if (entry) (direction === "redo" ? redoStack : undoStack).push(entry); },
  };
  function peekMine(stack) { return Array.isArray(stack) && stack.length ? stack[stack.length - 1] : null; }
  function updateButtons() {
    const u = undoButton("undo"), r = undoButton("redo");
    if (u) u.style.opacity = window.SheetUndo.canUndo() ? "1" : "0.35";
    if (r) r.style.opacity = window.SheetUndo.canRedo() ? "1" : "0.35";
    if (window.SheetFormatUndo && window.SheetFormatUndo.syncButtons) window.SheetFormatUndo.syncButtons();
  }
  function showToast(msg) {
    const id = "ss-validation-toast";
    let toast = document.getElementById(id);
    if (!toast) {
      toast = document.createElement("div");
      toast.id = id;
      toast.setAttribute("role", "status");
      toast.setAttribute("aria-live", "polite");
      toast.style.cssText = "position:fixed;bottom:24px;left:50%;transform:translateX(-50%);background:var(--id-danger);color:var(--id-surface-solid);padding:10px 18px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);box-shadow:0 4px 12px color-mix(in srgb, var(--id-ink) 30%, transparent);";
      document.body.appendChild(toast);
    }
    toast.textContent = msg;
    toast.style.display = "block";
    clearTimeout(toast.__timer);
    toast.__timer = setTimeout(function () { toast.style.display = "none"; }, 2600);
  }
})();
