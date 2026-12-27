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

  // The count the user can see on the board right now. Reading the rendered
  // cards (not the pre-sync local queue) keeps a late sync from repeating a
  // stale number in the Add announcement (#4134).
  function boardCount() {
    var board = document.getElementById("notesBoard");
    var cards = board && typeof board.querySelectorAll === "function"
      ? board.querySelectorAll(".note-card")
      : null;
    if (cards) return cards.length;
    return window.GBNotes && typeof window.GBNotes.list === "function" ? window.GBNotes.list().length : 0;
  }

  var deferredCount = false;

  function adding() {
    announceAdd(t("notes-adding", "Adding note…"));
  }

  function added() {
    deferredCount = false;
    announceAdd(t("notes-added-count", "Note added. Notes on the board: {count}.", { count: boardCount() }));
  }

  // A note added before the first sync is only placed when the server list
  // lands, so its count is announced then, from the merged board.
  function deferCount() {
    deferredCount = true;
  }

  function settleCount() {
    if (deferredCount) added();
  }

  function addFailed() {
    announceAdd(t("notes-add-failed", "Could not add the note. Check your connection and try again."));
  }

  function actionButton(label, onClick) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "note-retry";
    button.textContent = label;
    button.addEventListener("click", onClick);
    return button;
  }

  function update(failures, retry, conflicts, resolve) {
    var node = host();
    if (!node) return;
    node.textContent = "";
    var conflictKeys = Object.keys(conflicts || {});
    if (conflictKeys.length && typeof resolve === "function") {
      var key = conflictKeys[0];
      node.hidden = false;
      node.textContent = t("notes-conflict-note", "This note changed in another window. Your draft was kept.");
      node.appendChild(document.createTextNode(" "));
      node.appendChild(actionButton(t("notes-conflict-use-server", "Use server version"), function () {
        resolve(key, true);
      }));
      node.appendChild(document.createTextNode(" "));
      node.appendChild(actionButton(t("notes-conflict-keep-mine", "Retry my change"), function () {
        resolve(key, false);
      }));
      return;
    }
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
    node.appendChild(document.createTextNode(" "));
    node.appendChild(actionButton(t("action-retry", "Retry"), function () {
      keys.forEach(function (key) { retry(key, failures[key]); });
    }));
  }

  window.GBNotesStatus = {
    update: update,
    adding: adding,
    added: added,
    addFailed: addFailed,
    deferCount: deferCount,
    settleCount: settleCount,
  };
})();
