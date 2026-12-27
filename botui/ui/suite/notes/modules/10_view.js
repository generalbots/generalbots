"use strict";

/*
 * Sticky Notes board views (#3543).
 * The board can be shown as free sticky notes or as a plain list, and hidden
 * without losing the notes.
 */
(function () {
  if (!window.GBNotes) return;

  var LIST_KEY = "gb-sticky-notes-list";
  var HIDDEN_KEY = "gb-sticky-notes-hidden";

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function root() {
    return document.getElementById("gb-notes");
  }

  function board() {
    return document.getElementById("notesBoard");
  }

  function stored(key) {
    try { return (window.GBNotesPreferences || localStorage).getItem(key) === "1"; } catch (err) { return false; }
  }

  function store(key, value) {
    try { (window.GBNotesPreferences || localStorage).setItem(key, value ? "1" : "0"); } catch (err) {
      window.gbLog && window.gbLog.warn ? window.gbLog.warn("notes: view preference not saved: " + err) : null;
    }
  }

  function isList() {
    var node = root();
    return !!(node && node.classList && node.classList.contains("notes-list-mode"));
  }

  function isHidden() {
    var node = board();
    return !!(node && node.hidden);
  }

  function refresh() {
    var listButton = document.getElementById("notesListView");
    if (listButton) {
      var listOn = isList();
      listButton.textContent = listOn ? t("notes-board-view", "Board view") : t("notes-list-view", "List view");
      listButton.setAttribute("aria-pressed", listOn ? "true" : "false");
    }
    var hideButton = document.getElementById("notesHideBoard");
    var hidden = isHidden();
    if (hideButton) {
      hideButton.textContent = hidden ? t("notes-show-board", "Show board") : t("notes-hide-board", "Hide board");
      hideButton.setAttribute("aria-pressed", hidden ? "true" : "false");
    }
    var message = document.getElementById("notesHiddenNote");
    if (message) {
      message.hidden = !hidden;
      message.textContent = hidden ? t("notes-board-hidden", "Board hidden. Use Show board to bring it back.") : "";
    }
  }

  function setList(on, save) {
    var node = root();
    if (!node || !node.classList) return false;
    node.classList.toggle("notes-list-mode", !!on);
    if (save !== false) store(LIST_KEY, on);
    refresh();
    window.GBNotes.render();
    return true;
  }

  function setHidden(on, save) {
    var node = board();
    if (!node) return false;
    node.hidden = !!on;
    if (save !== false) store(HIDDEN_KEY, on);
    refresh();
    var find = window.GBNotesFind;
    if (find && find.isOpen()) find.search(find.query());
    return true;
  }

  function init() {
    var listButton = document.getElementById("notesListView");
    if (listButton) listButton.addEventListener("click", function () { setList(!isList()); });
    var hideButton = document.getElementById("notesHideBoard");
    if (hideButton) hideButton.addEventListener("click", function () { setHidden(!isHidden()); });
    restore();
  }

  function restore() {
    var width = root() && root().clientWidth;
    var list = width > 0 && width <= 550;
    try {
      var preference = (window.GBNotesPreferences || localStorage).getItem(LIST_KEY);
      if (preference !== null) list = preference === "1";
    } catch (err) {
      // Keep the width-based default if storage is unavailable.
    }
    setList(list, false);
    setHidden(stored(HIDDEN_KEY), false);
    refresh();
  }

  window.GBNotesView = {
    isList: isList,
    isHidden: isHidden,
    setList: setList,
    setHidden: setHidden,
    refresh: refresh,
    restore: restore,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
