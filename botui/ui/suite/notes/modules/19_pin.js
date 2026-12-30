"use strict";

/*
 * Sticky Notes pinning (#3684, #4660).
 * A pin is a personal view preference, like the reminder and group mapping:
 * it is keyed by the note's stable key. When signed in it is persisted in
 * PostgreSQL through /api/notes/:id/pin; the session provides the offline
 * cache. Pinned cards sort first in both the board and the compact list.
 */
(function () {
  if (!window.GBNotes) return;
  var KEY = "gb-notes-pinned";

  function read() {
    try {
      var list = JSON.parse((window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).getItem(KEY) || "[]");
      return Array.isArray(list) ? list.map(String) : [];
    } catch (error) {
      return [];
    }
  }

  function write(list) {
    try { (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).setItem(KEY, JSON.stringify(list)); } catch (error) { /* private mode */ }
  }

  function has(key) {
    return read().indexOf(String(key)) !== -1;
  }

  function redraw() {
    if (window.GBNotesRender) window.GBNotesRender.draw();
  }

  function serverApi() {
    var core = window.GBNotesCore;
    if (!core || typeof core.api !== "function" || typeof core.isServer !== "function") return null;
    return core.isServer() ? core : null;
  }

  function setLocal(key, pinned) {
    var id = String(key);
    var list = read().filter(function (item) { return item !== id; });
    if (pinned) list.push(id);
    write(list);
  }
  function legacyPending() {
    return !!(window.GBNotesLegacy && typeof window.GBNotesLegacy.hasPending === "function" &&
      window.GBNotesLegacy.hasPending());
  }

  function toggle(key) {
    var id = String(key);
    var list = read();
    var index = list.indexOf(id);
    var next = index === -1;
    if (next) list.push(id);
    else list.splice(index, 1);
    write(list);
    var core = serverApi();
    if (core && core.note && core.note(id)) {
      core.api("/api/notes/" + encodeURIComponent(id) + "/pin", {
        method: "POST",
        body: JSON.stringify({ pinned: next }),
      }).then(function (data) {
        if (data && data.note) core.replaceNote(id, data.note);
      }).catch(function (err) {
        setLocal(id, !next);
        if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-pin-failed");
        redraw();
      });
    }
    redraw();
    return next;
  }

  // Server note rows carry the caller's pinned flag; refresh the cache.
  function applyServer(notes) {
    if (legacyPending()) return read();
    var pinned = [];
    (notes || []).forEach(function (note) {
      if (!note || !note.pinned) return;
      pinned.push(String(window.GBNotes.keyOf(note)));
    });
    write(pinned);
    return pinned;
  }

  function remapKey(oldKey, newKey) {
    var oldId = String(oldKey);
    var bare = oldId.indexOf("pending-") === 0 ? oldId.slice("pending-".length) : oldId;
    var aliases = [oldId, bare, "pending-" + bare];
    var list = read();
    var found = list.some(function (item) { return aliases.indexOf(item) !== -1; });
    if (!found) return false;
    var next = list.filter(function (item) { return aliases.indexOf(item) === -1; });
    next.push(String(newKey));
    write(next);
    return true;
  }

  window.GBNotesPin = {
    has: has,
    toggle: toggle,
    list: read,
    applyServer: applyServer,
    remapKey: remapKey,
  };
})();
