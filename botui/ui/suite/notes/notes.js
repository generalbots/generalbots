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
  const COLOR_NAMES = { yellow: "#fef3c7", amber: "#fde68a", green: "#d9f99d", cyan: "#a7f3d0", blue: "#bfdbfe", pink: "#fbcfe8", purple: "#fbcfe8" };
  let serverMode = false;
  let denied = false;
  let serverNotes = [];
  const patchTimers = {};
  const failedPatches = {};
  const textBases = {};
  const textTimers = {};
  const noteConflicts = {};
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
    if (window.GBNotesStatus) window.GBNotesStatus.update(failedPatches, patch, noteConflicts, resolveConflict);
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
      return Promise.resolve().then(function () { return res.json(); }).catch(function () { return null; })
        .then(function (data) {
          if (!res.ok) {
            const err = new Error((data && (data.error || data.code)) || ("HTTP " + res.status));
            err.status = res.status; err.code = data && data.code; err.data = data;
            throw err;
          }
          return data;
        });
    });
  }
  function list() { return serverMode ? serverNotes : readLocal(); }
  function canEdit(note) {
    if (!serverMode) return true;
    return note.role === "owner" || note.role === "editor" || note.mine === true;
  }
  function canDelete(note) { return !serverMode || (note.mine === true && !note.pending); }
  function entryKey(note) { return note && note.id ? String(note.id) : String(note.ts); }
  function announceAdd(kind) {
    const fn = window.GBNotesStatus && window.GBNotesStatus[kind === "failed" ? "addFailed" : kind];
    if (fn) fn();
  }
  function replaceNote(key, next) {
    if (!next) return null;
    const at = indexOfKey(serverNotes, key);
    const merged = Object.assign({}, at === -1 ? {} : serverNotes[at], next);
    if (at === -1) serverNotes.unshift(merged);
    else serverNotes[at] = merged;
    return merged;
  }
  function applyServerData(data) {
    const incoming = Array.isArray(data.notes) ? data.notes : [];
    serverNotes = incoming.map(function (note) {
      const key = entryKey(note);
      if (noteConflicts[key]) noteConflicts[key].current = note;
      if (failedPatches[key] === undefined) return note;
      return Object.assign({}, note, { text: failedPatches[key] });
    });
    if (window.GBNotesGroups && window.GBNotesGroups.applyServer) window.GBNotesGroups.applyServer(data);
    if (window.GBNotesPin && window.GBNotesPin.applyServer) window.GBNotesPin.applyServer(serverNotes);
    if (window.GBNotesReminders && window.GBNotesReminders.applyServer) window.GBNotesReminders.applyServer(serverNotes);
    if (window.GBNotesView && window.GBNotesView.applyServer) window.GBNotesView.applyServer(data.preferences);
  }
  function applyPatchResult(key, text, data) {
    if (data && data.note) replaceNote(key, data.note);
    else {
      const current = serverNotes[indexOfKey(serverNotes, key)];
      if (current) {
        current.text = text;
        if (data && data.version !== undefined) current.version = data.version;
        if (data && data.updated_at) current.updated_at = data.updated_at;
      }
    }
    if (failedPatches[key] === text) delete failedPatches[key];
    delete noteConflicts[key];
    updateStatus();
    if (typeof flushText === "function") flushText(key);
  }
  function handlePatchFailure(key, text, err) {
    if (err && err.status === 409 && err.data && err.data.current) {
      noteConflicts[key] = { local: text, current: err.data.current };
      replaceNote(key, err.data.current);
    }
    failedPatches[key] = text;
    updateStatus();
    if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-save-failed");
    window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: patch failed: " + err) : null;
  }
  function expectedFields(key) {
    const at = indexOfKey(serverNotes, key);
    const note = at !== -1 ? serverNotes[at] : null;
    const fields = {};
    if (note && note.version !== undefined) fields.expected_version = note.version;
    else if (note && note.updated_at) fields.expected_updated_at = note.updated_at;
    return fields;
  }
  function sendTextPatch(key, value) {
    const payload = Object.assign({ text: value }, expectedFields(key));
    return api("/api/notes/" + encodeURIComponent(key), { method: "PATCH", body: JSON.stringify(payload) })
      .then(function (data) { applyPatchResult(key, value, data); })
      .catch(function (err) { handlePatchFailure(key, value, err); });
  }
  function resolveConflict(key, useServer) {
    const conflict = noteConflicts[key];
    if (!conflict) return false;
    if (useServer) {
      delete failedPatches[key]; delete noteConflicts[key];
      replaceNote(key, conflict.current);
      render(); updateStatus();
      return true;
    }
    const draft = failedPatches[key] !== undefined ? failedPatches[key] : conflict.local;
    delete noteConflicts[key];
    return patch(key, draft);
  }
  // Notes created before the server list arrived stay marked `pending` in local
  // storage (modules/17_pending.js): a successful sync shows them immediately
  // and posts them once, so a quick Add is never dropped (#4134).
  function syncFromServer() {
    syncInFlight = true;
    return api("/api/notes")
      .then(function (data) {
        if (window.GBNotesLegacy && typeof window.GBNotesLegacy.migrate === "function") {
          return window.GBNotesLegacy.migrate(api).then(function (migrated) {
            return migrated ? api("/api/notes") : data;
          });
        }
        return data;
      })
      .then(function (data) {
        applyServerData(data);
        denied = false;
        if (window.GBNotesPending) window.GBNotesPending.merge(serverNotes);
        serverMode = true; render(); updateStatus(); syncInFlight = false;
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
        if (window.GBNotesPending) {
          window.GBNotesPending.flush(api, function (created, note, slot) {
            const temp = indexOfKey(serverNotes, "pending-" + note.ts);
            if (temp !== -1) serverNotes.splice(temp, 1);
            serverNotes.unshift(Object.assign({}, created, {
              id: created.id, ts: created.ts, text: note.text, color: note.color, role: "owner", mine: true,
              x: slot ? slot.x : created.x, y: slot ? slot.y : created.y,
            }));
            if (window.GBNotesGroups && window.GBNotesGroups.remapKey) window.GBNotesGroups.remapKey(note.ts, created.id);
            if (window.GBNotesPin && window.GBNotesPin.remapKey) window.GBNotesPin.remapKey(note.ts, created.id);
            if (window.GBNotesReminders && window.GBNotesReminders.remapKey) window.GBNotesReminders.remapKey(note.ts, created.id);
            render();
          }, function (err) {
            window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: pending note not synced: " + err) : null;
          });
        }
      })
      .catch(function (err) {
        if (err && (err.status === 401 || err.status === 403)) {
          // Authentication/authorization failures are not offline mode. Do
          // not expose a browser-local profile when PostgreSQL has rejected
          // the request; the server remains the authority for this session.
          denied = true;
          serverMode = true;
          serverNotes = [];
        } else {
          serverMode = false;
        }
        syncInFlight = false;
        if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-sync-failed");
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: server sync failed: " + err) : null;
        render();
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
      });
  }
  // Drawing lives in modules/11_render.js; this keeps the store call sites stable.
  function render() { if (window.GBNotesRender) window.GBNotesRender.draw(); }
  function focusWhenRendered(key) { if (window.GBNotesRender) window.GBNotesRender.focusOn(key); }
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
      api("/api/notes", { method: "POST", body: JSON.stringify(payload) }).then(function (created) {
        addInFlight = false;
        serverNotes.unshift(Object.assign({}, created, {
          id: created.id, ts: created.ts, text: clean, color: pick, role: "owner", mine: true,
          x: slot ? slot.x : created.x, y: slot ? slot.y : created.y,
        }));
        if (window.GBNotesGroups) window.GBNotesGroups.assignNew(created.id);
        focusWhenRendered(created.id);
        render();
        announceAdd("added");
      }).catch(function (err) {
        addInFlight = false;
        window.GBNotesPreferences?.notice(err);
        announceAdd("failed");
        if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-add-failed");
        window.gbLogError ? gbLogError(err, "add") : console.error("add", err);
      });
      return null;
    }
    const local = readLocal();
    const newest = local.reduce(function (max, n) { return Math.max(max, Number(n.ts) || 0); }, 0);
    const ts = Math.max(Date.now(), newest + 1);
    const note = { text: clean, color: pick, ts: ts, pending: true };
    if (slot) { note.x = slot.x; note.y = slot.y; }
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
    if (failedPatches[key] !== undefined || noteConflicts[key]) {
      delete failedPatches[key];
      delete noteConflicts[key];
      updateStatus();
    }
    patchTimers[key] = setTimeout(function () { sendTextPatch(key, value); }, 600);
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
    clearTimeout(patchTimers[key]);
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1 || !canEdit(serverNotes[at])) return false;
      serverNotes[at].text = text;
      sendTextPatch(key, text);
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
      const payload = Object.assign({ x: nx, y: ny }, expectedFields(key));
      api("/api/notes/" + encodeURIComponent(key), {
        method: "PATCH",
        body: JSON.stringify(payload),
      }).then(function (data) {
        if (data && data.note) replaceNote(key, data.note);
      }).catch(function (err) {
        if (err && err.status === 409 && err.data && err.data.current) {
          replaceNote(key, err.data.current);
          render();
          if (window.GBNotesSync) window.GBNotesSync.announce("notes-sync-conflict-reload", "This note changed in another window. Server state was reloaded.");
        } else if (window.GBNotesSync) {
          window.GBNotesSync.reportError(err, "notes-save-failed");
        }
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: move failed: " + err) : null;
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
          text: String(copy.text || ""), color: copy.color,
          x: typeof copy.x === "number" ? Math.round(copy.x) : null,
          y: typeof copy.y === "number" ? Math.round(copy.y) : null,
        }),
      }).then(function (created) {
        serverNotes.unshift(Object.assign({}, copy, created, {
          id: created.id, ts: created.ts, role: "owner", mine: true, text: copy.text, color: copy.color,
        }));
        render();
      }).catch(function (err) {
        if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-save-failed");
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
          delete noteConflicts[key];
          updateStatus();
          clearAddStatus();
          if (record) recordUndo({ kind: "delete", key: String(key), note: snapshot });
          render();
        })
        .catch(function (err) {
          if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-delete-failed");
          window.gbLogError ? gbLogError(err, "remove") : console.error("remove", err);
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
  function boot() { attach(); syncFromServer(); }
  window.GBNotesCore = {
    board: boardElement, escape: escapeHtml, colors: COLORS, api: api,
    isServer: function () { return serverMode; },
    replaceNote: replaceNote,
    note: function (key) { const at = indexOfKey(serverNotes, key); return at === -1 ? null : serverNotes[at]; },
    conflicts: function () { return noteConflicts; },
  };
  window.GBNotes = {
    add: add, patch: patch, remove: remove, render: render, sync: syncFromServer,
    move: move, restore: restore, textChanged: textChanged, flushText: flushText,
    recordUndo: recordUndo, list: list, keyOf: entryKey, canEdit: canEdit,
    attach: attach, canDelete: canDelete, resolveConflict: resolveConflict,
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else boot();
})();
