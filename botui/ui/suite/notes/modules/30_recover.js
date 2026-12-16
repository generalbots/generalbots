"use strict";

/*
 * Sticky Notes recovery (#3543).
 * Keeps a short stack of the last move, edit and delete actions so the user can
 * undo an accidental change with the toolbar button or Ctrl/Cmd+Z.
 */
(function () {
  if (!window.GBNotes) return;

  var LIMIT = 20;
  var stack = [];
  var applying = false;
  var button = null;
  var status = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function announce(key, fallback) {
    if (!status) return;
    status.textContent = t(key, fallback);
    status.hidden = false;
  }

  function refresh() {
    if (!button) return;
    button.hidden = stack.length === 0;
    button.disabled = stack.length === 0;
    button.textContent = t("action-undo", "Undo") + (stack.length ? " (" + stack.length + ")" : "");
    button.title = t("action-undo", "Undo");
    button.setAttribute("aria-label", t("action-undo", "Undo"));
  }

  function record(entry) {
    if (applying || !entry || !entry.kind) return false;
    stack.push(entry);
    if (stack.length > LIMIT) stack.shift();
    announce("notes-undo-ready", "Change applied. Undo is available.");
    refresh();
    return true;
  }

  function apply(entry) {
    var notes = window.GBNotes;
    if (entry.kind === "move") return notes.move(entry.key, entry.before.x, entry.before.y);
    if (entry.kind === "text") return notes.patch(entry.key, entry.before);
    if (entry.kind === "delete") return notes.restore(entry.note);
    if (entry.kind === "layout") {
      (entry.before || []).forEach(function (position) {
        notes.move(position.key, position.x, position.y);
      });
      return true;
    }
    if (entry.kind === "groups") {
      return !!(window.GBNotesGroups && window.GBNotesGroups.restore(entry.before));
    }
    return false;
  }

  function undo() {
    var entry = stack.pop();
    if (!entry) {
      announce("notes-undo-empty", "Nothing to undo.");
      return false;
    }
    applying = true;
    var done = false;
    try {
      done = apply(entry);
    } finally {
      applying = false;
    }
    if (!done) {
      stack.push(entry);
      refresh();
      return false;
    }
    announce("notes-undo-done", "Change undone.");
    refresh();
    return true;
  }

  function reset() {
    stack.length = 0;
    refresh();
  }

  function init() {
    button = document.getElementById("notesUndo");
    status = document.getElementById("notesUndoStatus");
    if (button) button.addEventListener("click", undo);
    refresh();
  }

  document.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey) return;
    if (String(event.key).toLowerCase() !== "z") return;
    var target = event.target;
    var tag = target && target.tagName ? String(target.tagName).toLowerCase() : "";
    if (tag === "input" || tag === "textarea" || tag === "select" || (target && target.isContentEditable)) return;
    if (undo() && event.preventDefault) event.preventDefault();
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }

  window.GBNotesRecover = {
    record: record,
    undo: undo,
    reset: reset,
    refresh: refresh,
    size: function () { return stack.length; },
  };
})();
