"use strict";
(function () {
  // The desktop injects an app fragment again whenever the window is reopened.
  // The store survives, but the new toolbar is a fresh DOM: it still needs the
  // Add binding, a render and the status strip (#4134).
  if (window.GBNotes) {
    if (typeof window.GBNotes.attach === "function") window.GBNotes.attach();
    if (typeof window.GBNotes.sync === "function") window.GBNotes.sync();
    return;
  }
  const KEY = "gb-sticky-notes";
  const COLORS = ["#fef3c7", "#fde68a", "#d9f99d", "#a7f3d0", "#bfdbfe", "#fbcfe8"];
  const COLOR_NAMES = {
    yellow: "#fef3c7", amber: "#fde68a", green: "#d9f99d", cyan: "#a7f3d0",
    blue: "#bfdbfe", pink: "#fbcfe8", purple: "#fbcfe8",
  };
  let serverMode = false;
  let denied = false;
  let serverNotes = [];
  const patchTimers = {};
  const failedPatches = {};
  const textBases = {};
  const textTimers = {};
  let addInFlight = false;
  let syncInFlight = false;
  let visibilityBound = false;
  function recordUndo(entry) {
    if (window.GBNotesRecover) window.GBNotesRecover.record(entry);
  }
  function boardElement() {
    return document.getElementById("notesBoard") || document.getElementById("notes-list") || document.querySelector(".notes-list.notes-board, .notes-list#gb-notes .notes-board, #gb-notes .notes-list");
  }
  function updateStatus() {
    if (window.GBNotesStatus) window.GBNotesStatus.update(failedPatches, patch);
  }
  function readLocal() {
    try {
      return gbStoreGet(KEY, []);
    } catch (e) {
      return [];
    }
  }
  function writeLocal(list) {
    try {
      localStorage.setItem(KEY, JSON.stringify(list));
    } catch (e) { window.gbLogError ? gbLogError(e, "write") : console.error("write", e); }
  }
  function authHeaders() {
    const headers = { "Content-Type": "application/json" };
    const security = window.GBSecurity;
    return security && typeof security.buildAuthHeaders === "function"
      ? security.buildAuthHeaders(headers) : headers;
  }
  function api(path, options) {
    const opts = Object.assign({ headers: authHeaders() }, options || {});
    return fetch(path, opts).then(function (res) {
      if (!res.ok) throw new Error("HTTP " + res.status);
      return res.json();
    });
  }
  function list() {
    return denied ? [] : (serverMode ? serverNotes : readLocal());
  }
  function canEdit(note) {
    if (!serverMode) return true;
    return note.role === "owner" || note.role === "editor" || note.mine === true;
  }
  function canDelete(note) {
    return !serverMode || (note.mine === true && !note.pending);
  }
  function entryKey(note) {
    return note && note.id ? String(note.id) : String(note.ts);
  }
  function announceAdd(kind) {
    const fn = window.GBNotesStatus && window.GBNotesStatus[kind === "failed" ? "addFailed" : kind];
    if (fn) fn();
  }
  // Notes created before the server list arrived stay marked `pending` in local
  // storage (modules/17_pending.js): a successful sync shows them immediately
  // and posts them once, so a quick Add is never dropped (#4134).
  function syncFromServer() {
    syncInFlight = true;
    return api("/api/notes")
      .then(async function (data) {
        const incoming = Array.isArray(data.notes) ? data.notes : [];
        if (window.GBNotesPreferences) await window.GBNotesPreferences.load(api, incoming);
        serverNotes = incoming.map(function (note) {
          const key = entryKey(note);
          if (failedPatches[key] === undefined) return note;
          return Object.assign({}, note, { text: failedPatches[key] });
        });
        if (window.GBNotesPending) window.GBNotesPending.merge(serverNotes);
        denied = false;
        serverMode = true;
        if (window.GBNotesView?.restore) window.GBNotesView.restore();
        render();
        updateStatus();
        syncInFlight = false;
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
        if (window.GBNotesPending) {
          window.GBNotesPending.flush(api, function (created, note, slot) {
            const temp = indexOfKey(serverNotes, "pending-" + note.ts);
            if (temp !== -1) serverNotes.splice(temp, 1);
            serverNotes.unshift({
              id: created.id,
              ts: created.ts,
              text: note.text,
              color: note.color,
              role: "owner",
              mine: true,
              x: slot ? slot.x : created.x,
              y: slot ? slot.y : created.y,
            });
            render();
          }, function (err) {
            window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: pending note not synced: " + err) : null;
          });
        }
      })
      .catch(function (err) {
        denied = !!window.GBNotesPreferences?.disconnect(err);
        serverMode = false;
        syncInFlight = false;
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: server sync failed: " + err) : null;
        render();
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
      });
  }
  // Drawing lives in modules/11_render.js; this keeps the store call sites stable.
  function render() {
    if (window.GBNotesRender) window.GBNotesRender.draw();
  }
  function focusWhenRendered(key) {
    if (window.GBNotesRender) window.GBNotesRender.focusOn(key);
  }
  function colorValue(color) {
    if (typeof color !== "string" || !color) return null;
    return COLOR_NAMES[color.toLowerCase()] || color;
  }
  // The body is literal content at the persistence boundary (#3964): color is
  // a separate field, so a sentence that mentions blue/red/amber keeps every
  // word. Only the command parser interprets an explicit style instruction.
  function add(text, color) {
    if (addInFlight || denied) return null;
    const clean = typeof text === "string" ? text : "";
    const chosen = colorValue(color);
    const pick = chosen || COLORS[Math.floor(Math.random() * COLORS.length)];
    const slot = window.GBNotesPlacement ? window.GBNotesPlacement.freeSlot(boardElement()) : null;
    if (serverMode) {
      const payload = { text: clean, color: pick };
      if (slot) { payload.x = slot.x; payload.y = slot.y; }
      addInFlight = true;
      announceAdd("adding");
      api("/api/notes", {
        method: "POST",
        body: JSON.stringify(payload),
      }).then(function (created) {
        addInFlight = false;
        serverNotes.unshift({
          id: created.id,
          ts: created.ts,
          text: clean,
          color: pick,
          role: "owner",
          mine: true,
          x: slot ? slot.x : created.x,
          y: slot ? slot.y : created.y,
        });
        if (window.GBNotesGroups) window.GBNotesGroups.assignNew(created.id);
        focusWhenRendered(created.id);
        render();
        announceAdd("added");
      }).catch(function (err) {
        addInFlight = false;
        window.GBNotesPreferences?.notice(err);
        announceAdd("failed");
        window.gbLogError ? gbLogError(err, "add") : console.error("add", err);
      });
      return null;
    }
    const local = readLocal();
    const newest = local.reduce(function (max, n) { return Math.max(max, Number(n.ts) || 0); }, 0);
    const ts = Math.max(Date.now(), newest + 1);
    const note = { text: clean, color: pick, ts: ts, pending: true };
    if (slot) {
      note.x = slot.x;
      note.y = slot.y;
    }
    announceAdd("adding");
    local.unshift(note);
    writeLocal(local);
    if (window.GBNotesGroups) window.GBNotesGroups.assignNew(ts);
    focusWhenRendered(ts);
    render();
    if (syncInFlight) {
      if (window.GBNotesStatus && window.GBNotesStatus.deferCount) window.GBNotesStatus.deferCount();
    } else {
      announceAdd("added");
    }
    return ts;
  }
  function indexOfKey(items, key) {
    for (let i = 0; i < items.length; i += 1) {
      if (entryKey(items[i]) === String(key)) return i;
    }
    return -1;
  }
  function textChanged(key, value) {
    const items = list();
    const at = indexOfKey(items, key);
    if (at === -1 || typeof value !== "string") return false;
    if (!canEdit(items[at])) return false;
    if (textBases[key] === undefined) textBases[key] = String(items[at].text || "");
    items[at].text = value;
    if (!serverMode) {
      const local = readLocal();
      const index = indexOfKey(local, key);
      if (index === -1) return false;
      local[index].text = value;
      writeLocal(local);
      clearTimeout(textTimers[key]);
      textTimers[key] = setTimeout(function () { flushText(key); }, 700);
      return true;
    }
    clearTimeout(patchTimers[key]);
    if (failedPatches[key] !== undefined) {
      delete failedPatches[key];
      updateStatus();
    }
    patchTimers[key] = setTimeout(function () {
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ text: value }),
      }).then(function () {
        const current = serverNotes[indexOfKey(serverNotes, key)];
        if (!current || current.text !== value) return;
        if (failedPatches[key] === value) delete failedPatches[key];
        updateStatus();
        flushText(key);
      }).catch(function (err) {
        failedPatches[key] = value;
        updateStatus();
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: patch failed: " + err) : null;
      });
    }, 600);
    return true;
  }
  function flushText(key) {
    clearTimeout(textTimers[key]);
    delete textTimers[key];
    const before = textBases[key];
    delete textBases[key];
    if (before === undefined) return false;
    const items = list();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    const after = String(items[at].text || "");
    if (before === after) return false;
    recordUndo({ kind: "text", key: String(key), before: before, after: after });
    return true;
  }
  function patch(key, text) {
    if (typeof text !== "string") return false;
    clearTimeout(patchTimers[key]);
    clearTimeout(textTimers[key]);
    delete textTimers[key];
    delete textBases[key];
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1 || !canEdit(serverNotes[at])) return false;
      serverNotes[at].text = text;
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ text: text }),
      }).then(function () {
        if (failedPatches[String(key)] === text) delete failedPatches[String(key)];
        updateStatus();
      }).catch(function (err) {
        failedPatches[String(key)] = text;
        updateStatus();
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: patch failed: " + err) : null;
      });
      render();
      return true;
    }
    const items = readLocal();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    items[at].text = text;
    writeLocal(items);
    render();
    return true;
  }
  async function recolor(key) {
    const items = list();
    const note = items[indexOfKey(items, key)];
    if (!note || note.pending || !canEdit(note)) return false;
    const color = COLORS[(COLORS.indexOf(note.color) + 1) % COLORS.length];
    try {
      if (serverMode) await api("/api/notes/" + encodeURIComponent(key), { method: "PATCH", body: JSON.stringify({ color }) });
      else { note.color = color; writeLocal(items); }
      note.color = color;
      render();
      return true;
    } catch (err) {
      window.GBNotesPreferences?.notice(err);
      return false;
    }
  }
  function move(key, x, y) {
    if (typeof x !== "number" || typeof y !== "number" || !isFinite(x) || !isFinite(y)) return false;
    const nx = Math.max(0, Math.round(x));
    const ny = Math.max(0, Math.round(y));
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1 || !canEdit(serverNotes[at])) return false;
      const note = serverNotes[at];
      const previous = { x: note.x, y: note.y };
      serverNotes[at].x = nx;
      serverNotes[at].y = ny;
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify({ x: nx, y: ny }),
      }).catch(function (err) {
        if (note.x === nx && note.y === ny) { Object.assign(note, previous); render(); }
        window.GBNotesPreferences?.notice(err);
      });
      render();
      return true;
    }
    const items = readLocal();
    const at = indexOfKey(items, key);
    if (at === -1) return false;
    items[at].x = nx;
    items[at].y = ny;
    writeLocal(items);
    render();
    return true;
  }
  function restore(note) {
    if (!note) return false;
    const copy = Object.assign({}, note);
    if (serverMode) {
      api("/api/notes", {
        method: "POST",
        body: JSON.stringify({
          text: String(copy.text || ""),
          color: copy.color,
          x: typeof copy.x === "number" ? Math.round(copy.x) : null,
          y: typeof copy.y === "number" ? Math.round(copy.y) : null,
        }),
      }).then(function (created) {
        serverNotes.unshift(Object.assign(copy, {
          id: created.id,
          ts: created.ts,
          role: "owner",
          mine: true,
          text: copy.text,
          color: copy.color,
        }));
        render();
      }).catch(function (err) {
        window.gbLogError ? gbLogError(err, "restore") : console.error("restore", err);
      });
      return true;
    }
    const items = readLocal();
    items.push(copy);
    items.sort(function (a, b) { return (Number(b.ts) || 0) - (Number(a.ts) || 0); });
    writeLocal(items);
    render();
    return true;
  }
  function clearAddStatus() {
    const status = document.getElementById("notesAddStatus");
    if (status) status.textContent = "";
  }
  function remove(key, options) {
    const record = !!(options && options.record);
    const items = list();
    const at = indexOfKey(items, key);
    if (at === -1 || !canDelete(items[at])) return false;
    const snapshot = Object.assign({}, items[at]);
    if (serverMode) {
      api("/api/notes/" + encodeURIComponent(key), { method: "DELETE" })
        .then(function () {
          // A new card may have moved the original index during the request.
          window.GBNotesPreferences?.forget(String(key));
          serverNotes = serverNotes.filter(note => entryKey(note) !== String(key));
          clearTimeout(patchTimers[key]);
          delete failedPatches[key];
          updateStatus();
          clearAddStatus();
          if (record) recordUndo({ kind: "delete", key: String(key), note: snapshot });
          render();
        })
        .catch(function (err) {
          window.GBNotesPreferences?.notice(err);
        });
      return true;
    }
    items.splice(at, 1);
    writeLocal(items);
    clearAddStatus();
    if (record) recordUndo({ kind: "delete", key: String(key), note: snapshot });
    render();
    return true;
  }
  function escapeHtml(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function bindAdd() {
    const addBtn = document.getElementById("notesAdd");
    if (!addBtn || addBtn.__gbNotesAddBound) return;
    addBtn.__gbNotesAddBound = true;
    addBtn.addEventListener("click", add);
  }
  // Idempotent: a re-injected window keeps the store but gets new elements.
  function attach() {
    bindAdd();
    render();
    updateStatus();
    if (visibilityBound) return;
    visibilityBound = true;
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) syncFromServer();
    });
  }
  function boot() {
    attach();
    syncFromServer();
  }
  window.GBNotesCore = {
    board: boardElement,
    escape: escapeHtml,
    colors: COLORS,
    isServer: function () { return serverMode; },
    denied: function () { return denied; },
  };
  window.GBNotes = {
    add: add, patch: patch, remove: remove, render: render, sync: syncFromServer,
    move: move, restore: restore, textChanged: textChanged, flushText: flushText,
    recordUndo: recordUndo, list: list, keyOf: entryKey, canEdit: canEdit,
    attach: attach, canDelete: canDelete, recolor: recolor,
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else boot();
})();
