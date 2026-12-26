"use strict";

/* #4758 — use the existing note palette and color-only persistence contract.
 * A rejected/unconfirmed server write never becomes an offline write.
 */
(function () {
  if (window.GBNotesColor || !window.GBNotesCore) return;
  var pending = new Set();
  var colors = Object.freeze(window.GBNotesCore.colors.slice());
  var labels = [
    ["notes-color-yellow", "Yellow"], ["notes-color-amber", "Amber"],
    ["notes-color-green", "Green"], ["notes-color-cyan", "Cyan"],
    ["notes-color-blue", "Blue"], ["notes-color-pink", "Pink"]
  ];

  function palette() { return colors; }
  function escape(value) { return window.GBNotesCore.escape(value); }

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (typeof text !== "string") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function announce(key, fallback) {
    var status = document.getElementById("notesColorStatus");
    if (status) status.textContent = t(key, fallback);
  }

  function selected(note) { return palette().includes(note.color) ? note.color : ""; }

  function markup(note, key, editable) {
    if (!editable) return "";
    var current = selected(note);
    var options = current ? "" : '<option value="" selected disabled>' +
      escape(t("notes-color-current", "Current color")) + '</option>';
    palette().forEach(function (color, index) {
      var name = labels[index];
      options += '<option value="' + escape(color) + '"' + (current === color ? " selected" : "") +
        '>' + escape(t(name[0], name[1])) + '</option>';
    });
    var title = String(note.text || "").trim().slice(0, 30) || t("notes-reminder-untitled", "Untitled note");
    var label = t("notes-color-label", "Note color: {title}", { title: title });
    var busy = pending.has(String(key)) || (window.GBNotesCore.isServer() && note.pending);
    return '<label class="note-color-control"><span>' + escape(t("label-color", "Color")) +
      '</span><select class="note-color-select" data-color-key="' + escape(key) +
      '" aria-label="' + escape(label) + '" title="' + escape(label) + '"' +
      (busy ? " disabled" : "") + '>' + options + '</select></label>';
  }

  // The core supplies only the existing list, permissions, local writer and
  // color-only PATCH. State changes only after persistence is confirmed.
  async function change(key, color, access) {
    key = String(key);
    if (!palette().includes(color) || pending.has(key)) return false;
    var items = access.list();
    var index = items.findIndex(function (note) { return access.keyOf(note) === key; });
    if (index < 0 || !access.canEdit(items[index])) return false;
    var note = items[index], server = access.isServer();
    if (server && note.pending) return false;
    if (note.color === color) return true;
    if (!server) {
      var updated = items.slice();
      updated[index] = Object.assign({}, note, { color: color });
      return access.writeLocal(updated) === true;
    }
    pending.add(key);
    try {
      var result = await access.send(key, color);
      if (!result || result.ok !== true || !access.isServer()) return false;
      var current = access.list().find(function (item) { return access.keyOf(item) === key; });
      if (!current || current.pending || !access.canEdit(current)) return false;
      current.color = color;
      return true;
    } catch (error) {
      return false;
    } finally {
      pending.delete(key);
    }
  }

  function refresh(board, key, saved) {
    var note = window.GBNotes.list().find(function (item) { return window.GBNotes.keyOf(item) === key; });
    if (!note) return;
    // A concurrent render may have replaced the original select. Update the
    // current card only, without replacing the text editor or moving it.
    board = window.GBNotesCore.board() || board;
    Array.from(board.querySelectorAll("[data-color-key]")).forEach(function (select) {
      if (select.dataset.colorKey !== key) return;
      select.value = selected(note);
      select.disabled = !window.GBNotes.canEdit(note) || pending.has(key) ||
        !!(window.GBNotesCore.isServer() && note.pending);
      var card = select.closest(".note-card");
      if (saved && card && palette().includes(note.color)) card.style.backgroundColor = note.color;
    });
  }

  function bind(board) {
    Array.from(board.querySelectorAll("[data-color-key]")).forEach(function (select) {
      var control = select.closest(".note-color-control");
      if (control && typeof control.addEventListener === "function") {
        control.addEventListener("pointerdown", function (event) { event.stopPropagation(); });
      }
      select.addEventListener("change", async function () {
        var key = select.dataset.colorKey;
        if (pending.has(key)) return;
        select.disabled = true;
        announce("notes-color-saving", "Saving color…");
        var saved = false;
        try { saved = await window.GBNotes.setColor(key, select.value); }
        catch (error) { saved = false; }
        refresh(board, key, saved);
        announce(saved ? "notes-color-saved" : "notes-color-save-failed",
          saved ? "Color saved." : "Color change could not be confirmed. Check the note and try again.");
      });
    });
  }

  window.GBNotesColor = { markup: markup, bind: bind, change: change };
})();
