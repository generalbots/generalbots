"use strict";

// Private board metadata (#4758). Legacy keys are only read on first use.
// Serialize saves so two quick changes cannot overwrite one another.
(function () {
  if (window.GBNotesPreferences) return;
  const path = "/api/notes/preferences";
  const fields = {
    "gb-notes-pinned": "pins",
    "gb-sticky-notes-groups": "groups",
    "gb-sticky-notes-reminders": "reminders",
    "gb-sticky-notes-list": "list",
    "gb-sticky-notes-hidden": "hidden",
  };
  let session = null;
  let generation = 0;
  let unavailable = false;

  function notice(err) {
    const node = document.getElementById("notesPreferencesStatus");
    if (!node) return;
    node.hidden = !err;
    if (!err) { node.textContent = ""; return; }
    const t = window.gbT || ((key, fallback) => fallback);
    if (/HTTP (401|403)/.test(err.message)) {
      node.textContent = t("notes-access-denied", "Access denied. Check your account and permissions.");
    } else if (err.message === "HTTP 409") {
      node.textContent = t("notes-board-conflict", "Board settings changed elsewhere. Reload before trying again.");
    } else {
      node.textContent = t("notes-sync-error", "Could not sync Sticky Notes. Check your connection and reload.");
    }
  }

  function decode(key, value) {
    return ["list", "hidden"].includes(fields[key]) ? value === "1" : JSON.parse(value);
  }

  function legacy(notes) {
    const ids = new Set(notes.filter(n => !n.pending).map(n => String(n.id)));
    const board = {};
    for (const key of Object.keys(fields)) {
      try {
        const value = localStorage.getItem(key);
        if (value !== null) board[fields[key]] = decode(key, value);
      } catch (err) { /* Ignore corrupt or disabled browser storage. */ }
    }
    // Never import a different account's private group names on a shared device.
    const visible = entries => Object.fromEntries(Object.entries(entries || {}).filter(([id]) => ids.has(id)));
    if (board.pins) board.pins = Array.isArray(board.pins) ? board.pins.filter(id => ids.has(id)) : [];
    if (board.reminders) board.reminders = visible(board.reminders);
    if (board.groups) {
      const members = visible(board.groups.members);
      const assigned = new Set(Object.values(members));
      const groups = Array.isArray(board.groups.groups) ? board.groups.groups.filter(g => g && assigned.has(g.id)) : [];
      const selected = board.groups.selected;
      board.groups = { groups, members, selected: assigned.has(selected) || selected === "ungrouped" ? selected : "all" };
    }
    return board;
  }

  async function save(current) {
    if (current.saving || current.blocked) return;
    current.saving = true;
    try {
      while (session === current && current.dirty) {
        current.dirty = false;
        const { scope, revision, board } = current;
        const body = JSON.stringify({ scope, revision, board });
        const result = await current.api(path, {
          method: "POST", body, keepalive: body.length < 16384,
        });
        current.revision = result.revision;
        if (session === current) notice(null);
      }
    } catch (err) {
      current.dirty = true;
      current.blocked = err.message === "HTTP 409";
      if (session === current) notice(err);
    } finally {
      current.saving = false;
    }
  }

  async function load(api, notes) {
    const ticket = ++generation;
    try {
      const response = await api(path);
      if (ticket !== generation) return;
      if (!response.scope || !Number.isSafeInteger(response.revision)) throw new Error("invalid preferences");
      unavailable = false;
      if (session && session.scope === response.scope) {
        if (session.saving || session.blocked || session.revision > response.revision) return;
        if (session.dirty) return save(session);
      }
      const { scope, revision } = response;
      const board = revision ? response.board : legacy(notes);
      session = { scope, revision, board, api, dirty: !revision && Object.keys(board).length > 0 };
      notice(null);
      if (session.dirty) return save(session);
    } catch (err) {
      if (ticket !== generation) return;
      session = null;
      unavailable = true;
      notice(err);
    }
  }

  function disconnect(err) {
    generation += 1;
    session = null;
    unavailable = /HTTP (401|403)/.test(err.message);
    notice(err);
    return unavailable;
  }

  function getItem(key) {
    if (!session) return unavailable ? null : localStorage.getItem(key);
    const value = session.board[fields[key]];
    if (value === undefined) return null;
    return typeof value === "boolean" ? (value ? "1" : "0") : JSON.stringify(value);
  }

  function setItem(key, value) {
    if (unavailable || session?.blocked) throw new Error("board unavailable");
    if (!session) return localStorage.setItem(key, value);
    session.board[fields[key]] = decode(key, value);
    session.dirty = true;
    save(session);
  }

  function forget(key) {
    if (!session || session.blocked) return;
    const { board } = session;
    if (board.pins) board.pins = board.pins.filter(id => id !== key);
    if (board.groups) delete board.groups.members[key];
    if (board.reminders) delete board.reminders[key];
    session.dirty = true;
    save(session);
  }

  window.GBNotesPreferences = { load, getItem, setItem, notice, forget, disconnect };
})();
