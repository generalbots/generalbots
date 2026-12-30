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
  let syncTicket = 0;
  let session = 0;
  const writes = new Map();
  const cache = new Map();
  const localKeys = new Set();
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
      const rows = typeof gbStoreGet === "function" ? gbStoreGet(KEY, []) : JSON.parse(localStorage.getItem(KEY) || "[]");
      return Array.isArray(rows) ? rows : [];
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
    const epoch = session;
    const opts = Object.assign({ headers: authHeaders() }, options || {});
    return fetch(path, opts).then(function (res) {
      return Promise.resolve().then(function () { return res.json(); }).catch(function () { return null; })
        .then(function (data) {
          if (epoch !== session) throw new Error("stale session");
          if (!res.ok) {
            const err = new Error((data && (data.error || data.code)) || ("HTTP " + res.status));
            err.status = res.status; err.code = data && data.code; err.data = data;
            if (res.status === 401) denyAccess(err);
            throw err;
          }
          if (!data || data.ok === false) throw new Error("Invalid Notes response");
          return data;
        });
    });
  }
  function list() { return serverMode ? serverNotes : readLocal().filter(n => localKeys.has(n.ts)); }
  function canEdit(note) {
    if (denied || !note || (serverMode && note.pending)) return false;
    if (!serverMode) return true;
    return note.role === "owner" || note.role === "editor" || note.mine === true;
  }
  function canDelete(note) { return !denied && (!serverMode || (note.mine === true && !note.pending)); }
  function entryKey(note) { return note && note.id ? String(note.id) : String(note.ts); }
  function announceAdd(kind) {
    const fn = window.GBNotesStatus && window.GBNotesStatus[kind === "failed" ? "addFailed" : kind];
    if (fn) fn();
  }
  function noteFor(key) { return serverNotes.find(note => entryKey(note) === String(key)); }
  // Personal-state responses also contain a snapshot of the content. They
  // must never replace the editor draft or advance its optimistic version.
  function replaceNote(key, next) {
    const note = noteFor(key);
    if (!note || !next || denied) return null;
    for (const field of ["pinned", "group_id", "reminder_at", "reminder_zone", "reminder_state",
      "reminder_snoozed_from", "preferences_updated_at"]) {
      if (field in next) note[field] = next[field];
    }
    return note;
  }
  function forgetDraft(key) {
    clearTimeout(patchTimers[key]);
    clearTimeout(textTimers[key]);
    writes.delete(key);
    for (const map of [patchTimers, textTimers, textBases, failedPatches, noteConflicts]) delete map[key];
  }
  function applyServerData(data) {
    const incoming = new Map(data.notes.map(note => [entryKey(note), note]));
    for (const old of serverNotes) {
      const key = entryKey(old);
      const next = incoming.get(key);
      if (!next || !canEdit(next)) forgetDraft(key);
      else if (noteConflicts[key]) noteConflicts[key].current = next;
      else if (patchTimers[key] || writes.has(key) || failedPatches[key] !== undefined || next.version < old.version) {
        incoming.set(key, old);
      }
    }
    serverNotes = Array.from(incoming.values());
    if (window.GBNotesGroups && window.GBNotesGroups.applyServer) window.GBNotesGroups.applyServer(data);
    if (window.GBNotesPin && window.GBNotesPin.applyServer) window.GBNotesPin.applyServer(serverNotes);
    if (window.GBNotesReminders && window.GBNotesReminders.applyServer) window.GBNotesReminders.applyServer(serverNotes);
    if (window.GBNotesView && window.GBNotesView.applyServer) window.GBNotesView.applyServer(data.preferences);
  }
  // Serialize all versioned writes for a card. A drag or color change also
  // saves the debounced text so a response cannot restore an older draft.
  function save(key, fields) {
    const note = noteFor(key);
    if (!canEdit(note) || noteConflicts[key]) return Promise.resolve(false);
    if (patchTimers[key]) {
      clearTimeout(patchTimers[key]);
      delete patchTimers[key];
      fields.text = note.text;
    }
    let job = writes.get(key);
    if (job) {
      Object.assign(job.next, fields);
      return job.done;
    }
    job = { next: fields };
    writes.set(key, job);
    job.done = drain(key, note, job);
    return job.done;
  }
  async function drain(key, note, job) {
    try {
      while (Object.keys(job.next).length) {
        const fields = job.next;
        job.next = {};
        const payload = Object.assign({}, fields);
        if (note.version !== undefined) payload.expected_version = note.version;
        else if (note.updated_at) payload.expected_updated_at = note.updated_at;
        try {
          const data = await api("/api/notes/" + encodeURIComponent(key), { method: "PATCH", body: JSON.stringify(payload) });
          if (writes.get(key) !== job) return false;
          const saved = data.note || data;
          if (saved.version !== undefined) note.version = saved.version;
          if (saved.updated_at) note.updated_at = saved.updated_at;
          if (fields.text !== undefined && note.text === fields.text) {
            delete failedPatches[key];
            flushText(key);
          }
        } catch (err) {
          if (writes.get(key) !== job) return false;
          const draft = note.text;
          const dirty = fields.text !== undefined || job.next.text !== undefined || patchTimers[key];
          forgetDraft(key);
          if (err.status === 409 && err.data && err.data.current) {
            Object.assign(note, err.data.current);
            if (dirty) noteConflicts[key] = { local: draft, current: err.data.current };
          } else if (err.status === 403 || err.status === 404) {
            serverNotes = serverNotes.filter(item => item !== note);
          } else if (err.status !== 401) {
            if (dirty) failedPatches[key] = draft;
            if (fields.color || fields.x !== undefined || Object.keys(job.next).length) syncFromServer();
          }
          window.GBNotesSync?.reportError(err, "notes-save-failed");
          render();
          return false;
        }
      }
      return true;
    } finally {
      if (writes.get(key) === job) writes.delete(key);
      updateStatus();
    }
  }
  function resolveConflict(key, useServer) {
    const conflict = noteConflicts[key];
    if (!conflict) return false;
    if (useServer) {
      delete failedPatches[key]; delete noteConflicts[key];
      Object.assign(noteFor(key), conflict.current);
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
    const ticket = ++syncTicket;
    syncInFlight = true;
    return api("/api/notes")
      .then(function (data) {
        if (ticket !== syncTicket) return;
        if (!Array.isArray(data.notes)) throw new Error("Invalid Notes list");
        if (window.GBNotesLegacy && typeof window.GBNotesLegacy.migrate === "function") {
          return window.GBNotesLegacy.migrate(api).then(function (migrated) {
            return migrated ? api("/api/notes") : data;
          });
        }
        return data;
      })
      .then(function (data) {
        if (ticket !== syncTicket) return;
        if (!Array.isArray(data.notes)) throw new Error("Invalid Notes list");
        denied = false;
        serverMode = true;
        window.GBNotesPreferences?.notice(null);
        applyServerData(data);
        if (window.GBNotesPending) window.GBNotesPending.merge(serverNotes);
        render(); updateStatus(); syncInFlight = false;
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
        if (window.GBNotesPending) {
          window.GBNotesPending.flush(api, function (created, note, slot) {
            const temp = indexOfKey(serverNotes, "pending-" + note.ts);
            if (temp !== -1) serverNotes.splice(temp, 1);
            if (noteFor(created.id)) { render(); return; }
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
        if (ticket !== syncTicket) return;
        if (err.status === 401 || err.status === 403) denyAccess(err);
        // Transient failures retain the current board and its access mode.
        syncInFlight = false;
        if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-sync-failed");
        window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: server sync failed: " + err) : null;
        render();
        if (window.GBNotesStatus && window.GBNotesStatus.settleCount) window.GBNotesStatus.settleCount();
      });
  }
  function denyAccess(err) {
    denied = serverMode = true;
    session++;
    syncTicket++;
    syncInFlight = false;
    for (const note of serverNotes) forgetDraft(entryKey(note));
    serverNotes = [];
    localKeys.clear();
    cache.clear();
    window.GBNotesRecover?.reset?.();
    window.GBNotesFind?.close?.();
    window.GBNotesPreferences?.disconnect?.(new Error("HTTP " + err.status));
    clearAddStatus();
    render();
    updateStatus();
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
    localKeys.add(ts);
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
    if (noteConflicts[key]) {
      noteConflicts[key].local = value;
      return true;
    }
    delete failedPatches[key];
    patchTimers[key] = setTimeout(function () { save(key, { text: value }); }, 600);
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
    if (denied || noteConflicts[key] || typeof text !== "string") return false;
    clearTimeout(patchTimers[key]);
    clearTimeout(textTimers[key]);
    delete textTimers[key];
    delete textBases[key];
    clearTimeout(patchTimers[key]);
    if (serverMode) {
      const at = indexOfKey(serverNotes, key);
      if (at === -1 || !canEdit(serverNotes[at])) return false;
      serverNotes[at].text = text;
      save(key, { text });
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
  function change(key, fields) {
    const items = list();
    const note = items[indexOfKey(items, key)];
    if (!note || !canEdit(note) || noteConflicts[key]) return false;
    Object.assign(note, fields);
    if (!serverMode) {
      const local = readLocal();
      local[indexOfKey(local, key)] = note;
      writeLocal(local);
    }
    const result = serverMode ? save(key, fields) : true;
    render();
    return result;
  }
  function recolor(key) {
    const note = list().find(item => entryKey(item) === String(key));
    if (!note || note.pending || !canEdit(note)) return false;
    return change(key, { color: COLORS[(COLORS.indexOf(note.color) + 1) % COLORS.length] });
  }
  function move(key, x, y) {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
    return !!change(key, { x: Math.max(0, Math.round(x)), y: Math.max(0, Math.round(y)) });
  }
  function restore(note) {
    if (denied || !note) return false;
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
    localKeys.add(copy.ts);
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
          forgetDraft(key);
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
    localKeys.delete(snapshot.ts);
    writeLocal(readLocal().filter(n => entryKey(n) !== String(key)));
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
    denied: () => denied,
    cache: { getItem: key => cache.get(key) ?? null, setItem: (key, value) => cache.set(key, value) },
    isServer: function () { return serverMode; },
    replaceNote: replaceNote,
    note: noteFor,
    conflicts: function () { return noteConflicts; },
  };
  window.GBNotes = {
    add: add, patch: patch, remove: remove, render: render, sync: syncFromServer,
    recolor: recolor, move: move, restore: restore, textChanged: textChanged, flushText: flushText,
    recordUndo: recordUndo, list: list, keyOf: entryKey, canEdit: canEdit,
    attach: attach, canDelete: canDelete, resolveConflict: resolveConflict,
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else boot();
})();
