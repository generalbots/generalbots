"use strict";

/*
 * Sticky Notes save status (#3543).
 * The status strip reports failed text patches and offers a retry for each one.
 */
(function () {
  if (!window.GBNotes) return;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function host() {
    var node = document.getElementById("notesSaveStatus");
    if (node) return node;
    var board = document.getElementById("notesBoard");
    if (!board || !board.parentNode) return null;
    node = document.createElement("div");
    node.id = "notesSaveStatus";
    node.className = "notes-save-status";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    node.hidden = true;
    board.parentNode.insertBefore(node, board);
    return node;
  }

  // Immediate, durable Add feedback: the toolbar region is part of the app
  // markup, so a re-injected window announces into its own visible element.
  function announceAdd(text) {
    var node = document.getElementById("notesAddStatus");
    if (!node) return;
    node.textContent = text;
  }

  function adding() {
    announceAdd(t("notes-adding", "Adding note…"));
  }

  function added(count) {
    announceAdd(t("notes-added-count", "Note added. Notes on the board: {count}.", { count: count }));
  }

  function addFailed() {
    announceAdd(t("notes-add-failed", "Could not add the note. Check your connection and try again."));
  }

  function update(failures, retry) {
    var node = host();
    if (!node) return;
    var keys = Object.keys(failures || {});
    if (!keys.length) {
      node.hidden = true;
      node.textContent = "";
      return;
    }
    var sample = failures[keys[0]];
    var preview = String(sample || "").slice(0, 40);
    node.hidden = false;
    node.textContent = preview
      ? t("notes-save-failed-note", "Could not save the note starting “{text}”.", { text: preview })
      : t("notes-save-failed", "Some note edits were not saved.");
    if (keys.length > 1) {
      node.textContent += " " + t("notes-save-failed-more", "{count} notes need attention.", { count: keys.length });
    }
    var button = document.createElement("button");
    button.type = "button";
    button.className = "note-retry";
    button.textContent = t("action-retry", "Retry");
    button.addEventListener("click", function () {
      keys.forEach(function (key) { retry(key, failures[key]); });
    });
    node.appendChild(document.createTextNode(" "));
    node.appendChild(button);
  }

  window.GBNotesStatus = {
    update: update,
    adding: adding,
    added: added,
    addFailed: addFailed,
  };
})();
