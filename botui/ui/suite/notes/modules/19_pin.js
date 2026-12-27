"use strict";

/*
 * Sticky Notes pinning (#3684).
 * A pin is a personal view preference, like the reminder and group mapping:
 * it is keyed by the note's stable key and stored privately, so pinning a shared
 * note never rewrites the owner's text. Pinned cards sort first in both the
 * board and the compact list.
 */
(function () {
  if (!window.GBNotes) return;
  var KEY = "gb-notes-pinned";

  function read() {
    try {
      var list = JSON.parse((window.GBNotesPreferences || localStorage).getItem(KEY) || "[]");
      return Array.isArray(list) ? list.map(String) : [];
    } catch (error) {
      return [];
    }
  }

  function write(list) {
    try { (window.GBNotesPreferences || localStorage).setItem(KEY, JSON.stringify(list)); } catch (error) { /* private mode */ }
  }

  function has(key) {
    return read().indexOf(String(key)) !== -1;
  }

  function toggle(key) {
    var id = String(key);
    var list = read();
    var index = list.indexOf(id);
    if (index === -1) list.push(id);
    else list.splice(index, 1);
    write(list);
    if (window.GBNotesRender) window.GBNotesRender.draw();
    return index === -1;
  }

  window.GBNotesPin = { has: has, toggle: toggle, list: read };
})();
