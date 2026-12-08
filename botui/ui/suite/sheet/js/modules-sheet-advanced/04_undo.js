"use strict";

(function () {
  const MAX_UNDO = 100;
  let undoStack = [];
  let redoStack = [];
  let pendingBulk = null;

  function grid() {
    return window.SheetVirtualGrid || null;
  }

  function api() {
    return window.SheetAPI || null;
  }

  // Who is editing: the collaboration identity the server already trusts for
  // this tab. Undo is per author (#3210), so every recorded entry is stamped.
  function me() {
    try {
      if (window.GBCollab && window.GBCollab.getUser) {
        const user = window.GBCollab.getUser();
        if (user && user.id) return String(user.id);
      }
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "sheet-undo:me");
    }
    return "local";
  }

  // The shared engine keeps the LWW register per cell, the per-author stacks,
  // the stable anchors and the offline queue (js/collab-undo.js).
  function engine() {
    const shared = window.GBUndoEngine;
    if (!shared || typeof shared.configure !== "function") return null;
    const who = me();
    if (!shared.__sheetBound) {
      shared.__sheetBound = true;
      shared.configure({
        actor: who,
        app: "sheet",
        read: readKey,
        apply: applyKey,
        persist: persistKey,
      });
    } else if (who !== "local" && shared.actor && shared.actor() === "local") {
      // The collaboration identity arrives after boot; keep every entry under
      // the real author instead of the placeholder.
      shared.setActor(who);
    }
    return shared;
  }

  function cellText(key) {
    const g = grid();
    const data = g && g.cells ? g.cells.get(key) : null;
    if (!data) return "";
    return data.formula || (data.value != null ? String(data.value) : "");
  }

  function readKey(key) {
    return cellText(key);
  }

  let renderPending = false;

  function applyKey(key, value) {
    const g = grid();
    if (!g || !g.cells) return;
    const text = value == null ? "" : String(value);
    const isFormula = text.charAt(0) === "=";
    g.cells.set(key, { value: isFormula ? "" : text, formula: isFormula ? text : undefined });
    const parts = String(key).split(",");
    const node = g.bodyInner
      ? g.bodyInner.querySelector('[data-row="' + parts[0] + '"][data-col="' + parts[1] + '"]')
      : null;
    if (node) node.textContent = text;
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
    try {
      return a.updateCell(colName(col) + (row + 1), value == null ? "" : String(value));
    } finally {
      window.__gbSuspendUndo = previous;
    }
  }

  // Pop the newest entry that belongs to this author; a peer's entry (should
  // one ever land in the stack) is left untouched.
  function popMine(stack) {
    const who = me();
    for (let i = stack.length - 1; i >= 0; i--) {
      if (!stack[i].author || stack[i].author === who) return stack.splice(i, 1)[0];
    }
    return null;
  }

  // #3210 — with a live collaboration socket the server plans and commits the
  // inverse: per author, and only while that author still wins the cell, so the
  // browser must not replay its own snapshot. With no socket there is no server
  // history, and the local engine stays the path (and the offline queue).
  function remoteStep(direction) {
    const remote = window.SheetHistoryRemote;
    return !!(remote && remote.request(direction) === true);
  }

  // Whether the server holds a step to take. A `null` depth means no ack has
  // arrived yet, so the action should still be offered.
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

  function colName(idx) {
    let n = idx + 1;
    let s = "";
    while (n > 0) {
      const r = (n - 1) % 26;
      s = String.fromCharCode(65 + r) + s;
      n = Math.floor((n - 1) / 26);
    }
    return s;
  }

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

  function persistSnapshot(snap) {
    const a = api();
    if (!a) return;
    const updates = [];
    for (const k in snap) {
      const p = k.split(",");
      const row = parseInt(p[0], 10);
      const col = parseInt(p[1], 10);
      if (isNaN(row) || isNaN(col)) continue;
      const val = snap[k] === null ? "" : (snap[k].formula || snap[k].value);
      updates.push(a.updateCell(colName(col) + (row + 1), val));
    }
    Promise.all(updates).then(function () {
      const g = grid();
      if (g) {
        g.lastRenderedRange = null;
        g.requestRange();
      }
    });
  }

  function applySnapshot(snap) {
    const g = grid();
    for (const k in snap) {
      if (snap[k] === null) {
        g.cells.set(k, { value: "" });
      } else {
        const cur = g.cells.get(k) || {};
        g.cells.set(k, { value: snap[k].value, formula: snap[k].formula || undefined });
        if (!cur.value && !cur.formula && snap[k].value) g.cells.set(k, { value: snap[k].value, formula: snap[k].formula || undefined });
      }
    }
    g.lastRenderedRange = null;
    g.requestRange();
  }

  function pushEntry(label, oldSnap, newSnap) {
    const shared = engine();
    if (shared && !shared.noteBulk(changesOf({ old: oldSnap, new: newSnap }))) return;
    const entry = { label: label, old: oldSnap, new: newSnap, author: me() };
    undoStack.push(entry);
    if (undoStack.length > MAX_UNDO) undoStack.shift();
    redoStack = [];
  }

  // Flatten a snapshot entry into the engine's {key, before, after} contract,
  // normalising to the same text the adapter reads back (formula wins).
  function changesOf(entry) {
    const changes = [];
    for (const key in entry.new) {
      const before = entry.old[key];
      const after = entry.new[key];
      changes.push({
        key: key,
        before: before === null ? "" : (before.formula || before.value || ""),
        after: after === null ? "" : (after.formula || after.value || ""),
      });
    }
    return changes;
  }

  function persistQuietly(snap) {
    const previous = window.__gbSuspendUndo;
    window.__gbSuspendUndo = true;
    try {
      persistSnapshot(snap);
    } finally {
      window.__gbSuspendUndo = previous;
    }
  }

  window.SheetUndo = {
    beforeBulk: function (label, keys) {
      pendingBulk = { label: label, keys: keys, old: snapshot(keys) };
    },
    recordBulk: function () {
      if (!pendingBulk) return;
      const snap = snapshot(pendingBulk.keys);
      pushEntry(pendingBulk.label, pendingBulk.old, snap);
      pendingBulk = null;
    },
    cancelBulk: function () {
      pendingBulk = null;
    },
    suspend: function () {
      window.__gbSuspendUndo = true;
    },
    resume: function () {
      window.__gbSuspendUndo = false;
    },
    undo: function () {
      if (remoteStep("undo")) { updateButtons(); return true; }
      const shared = engine();
      if (shared) {
        const other = popMine(undoStack);
        if (!other) return false;
        const result = shared.undo();
        if (!result || !result.ok) {
          // A peer overwrote the cell since our edit: keep their value.
          showToast(t("collab-undo-skipped",
            "A collaborator changed this cell — nothing was undone."));
          updateButtons();
          return false;
        }
        redoStack.push(other);
        if (result.skipped && result.skipped.length) {
          showToast(t("collab-undo-partial",
            "Undid only your own changes: { $count } cell(s) belong to a collaborator.",
            { count: result.skipped.length }));
        }
        updateButtons();
        return true;
      }
      const entry = popMine(undoStack);
      if (!entry) return false;
      redoStack.push(entry);
      applySnapshot(entry.old);
      persistQuietly(entry.old);
      updateButtons();
      return true;
    },
    redo: function () {
      if (remoteStep("redo")) { updateButtons(); return true; }
      const shared = engine();
      if (shared) {
        const other = popMine(redoStack);
        if (!other) return false;
        const result = shared.redo();
        if (!result || !result.ok) {
          showToast(t("collab-undo-skipped",
            "A collaborator changed this cell — nothing was redone."));
          updateButtons();
          return false;
        }
        undoStack.push(other);
        updateButtons();
        return true;
      }
      const entry = popMine(redoStack);
      if (!entry) return false;
      undoStack.push(entry);
      applySnapshot(entry.new);
      persistQuietly(entry.new);
      updateButtons();
      return true;
    },
    canUndo: function () {
      const mine = undoStack.some(function (entry) { return !entry.author || entry.author === me(); });
      return mine || serverHas("undo");
    },
    canRedo: function () {
      return redoStack.some(function (entry) { return !entry.author || entry.author === me(); });
    },
    // The server answered this author's latest step: on success the entry moves
    // to the opposite stack, on a refusal it was spent and is dropped. The
    // shared register already holds the new value (the ack applies via
    // SheetVersion).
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
    // Consumers outside this module: 04a_undo_keys.js (fill + navigation) and
    // 19_notes.js (stable comment anchors).
    grid: grid,
    api: api,
    colName: colName,
    snapshot: snapshot,
    pushEntry: pushEntry,
    updateButtons: updateButtons,
    showToast: showToast,
    me: me,
    engine: engine,
  };

  function updateButtons() {
    const u = document.getElementById("undoBtn");
    const r = document.getElementById("redoBtn");
    if (u) u.style.opacity = window.SheetUndo.canUndo() ? "1" : "0.35";
    if (r) r.style.opacity = window.SheetUndo.canRedo() ? "1" : "0.35";
  }

  function wrapUpdateCell() {
    const a = api();
    if (!a || a.__undoWrapped) return;
    a.__undoWrapped = true;
    const orig = a.updateCell.bind(a);
    a.updateCell = function (ref, value) {
      const suspended = window.__gbSuspendUndo === true;
      const p = parseRef(ref);
      const key = p ? p.row + "," + p.col : null;
      const before = key && grid() ? grid().cells.get(key) : null;
      const strVal = value == null ? "" : String(value);
      if (!suspended && !strVal.startsWith("=") && key && window.SheetCore && window.SheetCore.validateEdit) {
        const check = window.SheetCore.validateEdit(p.row, p.col, strVal);
        if (!check.valid) {
          showToast(check.message || t("sheet-invalid-value", "Invalid value"));
          if (grid() && key) {
            const node = grid().bodyInner.querySelector('[data-row="' + p.row + '"][data-col="' + p.col + '"]');
            if (node) {
              const cur = grid().cells.get(key);
              node.textContent = cur && cur.value != null ? cur.value : "";
              node.blur();
            }
          }
          return Promise.resolve(null);
        }
      }
      const res = orig(ref, value);
      if (!suspended && key) {
        const oldSnap = {};
        oldSnap[key] = before ? { value: before.value != null ? String(before.value) : "", formula: before.formula || "" } : null;
        const newValue = value == null ? "" : String(value);
        const newSnap = {};
        newSnap[key] = { value: newValue.startsWith("=") ? "" : newValue, formula: newValue.startsWith("=") ? newValue : (before ? before.formula || "" : "") };
        res.then(function (result) {
          // A queued (offline) write still happened locally: keep it undoable.
          if (result && result.ok === false && !result.queued) return;
          pushEntry("Edit", oldSnap, newSnap);
          updateButtons();
        });
      }
      return res;
    };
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

  function wire() {
    if (!api()) {
      setTimeout(wire, 100);
      return;
    }
    wrapUpdateCell();
    const ub = document.getElementById("undoBtn");
    const rb = document.getElementById("redoBtn");
    if (ub) {
      ub.onclick = function (e) { e.preventDefault(); window.SheetUndo.undo(); };
      ub.setAttribute("title", "Undo (Ctrl+Z)");
    }
    if (rb) {
      rb.onclick = function (e) { e.preventDefault(); window.SheetUndo.redo(); };
      rb.setAttribute("title", "Redo (Ctrl+Y)");
    }
    updateButtons();
  }

  setTimeout(wire, 0);
})();