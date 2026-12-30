"use strict";

/*
 * Sticky Notes board views (#3543, #4660).
 * The board can be shown as free sticky notes or as a plain list, and hidden
 * without losing the notes. When the API is reachable the preference lives in
 * PostgreSQL; the session caches the current view.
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
    try { return (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).getItem(key) === "1"; } catch (err) { return false; }
  }

  function store(key, value) {
    try { (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).setItem(key, value ? "1" : "0"); } catch (err) {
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

  function serverMode() {
    return !!(window.GBNotesCore && typeof window.GBNotesCore.isServer === "function" && window.GBNotesCore.isServer());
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

  function applyLocal(listOn, hiddenOn, persist) {
    var node = root();
    if (node && node.classList) node.classList.toggle("notes-list-mode", !!listOn);
    var boardNode = board();
    if (boardNode) boardNode.hidden = !!hiddenOn;
    if (persist) {
      store(LIST_KEY, listOn);
      store(HIDDEN_KEY, hiddenOn);
    }
    refresh();
    if (window.GBNotes && typeof window.GBNotes.render === "function") window.GBNotes.render();
    var find = window.GBNotesFind;
    if (find && find.isOpen()) find.search(find.query());
  }

  function saveServer(patch, previousList, previousHidden) {
    var core = window.GBNotesCore;
    if (!core || typeof core.api !== "function") return;
    core.api("/api/notes/preferences", {
      method: "PATCH",
      body: JSON.stringify(patch),
    }).then(function (data) {
      if (data && data.preferences) applyServer(data.preferences);
    }).catch(function (err) {
      applyLocal(previousList, previousHidden, true);
      if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-prefs-failed");
    });
  }

  function setList(on, save) {
    var node = root();
    if (!node || !node.classList) return false;
    var previousList = isList();
    var previousHidden = isHidden();
    applyLocal(on, previousHidden, save !== false);
    if (save !== false && serverMode()) {
      saveServer({ view_mode: on ? "list" : "board" }, previousList, previousHidden);
    }
    return true;
  }

  function setHidden(on, save) {
    if (!board()) return false;
    var previousList = isList();
    var previousHidden = isHidden();
    applyLocal(previousList, on, save !== false);
    if (save !== false && serverMode()) {
      saveServer({ hidden: !!on }, previousList, previousHidden);
    }
    return true;
  }

  // Server preferences are authoritative when /api/notes answers.
  function applyServer(preferences) {
    if (!preferences || typeof preferences !== "object") return false;
    if (window.GBNotesLegacy && typeof window.GBNotesLegacy.hasPending === "function" &&
        window.GBNotesLegacy.hasPending()) return false;
    var listOn = preferences.view_mode === "list";
    var hiddenOn = !!preferences.hidden;
    applyLocal(listOn, hiddenOn, true);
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
      var preference = (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).getItem(LIST_KEY);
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
    applyServer: applyServer,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
