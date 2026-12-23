"use strict";

/*
 * Mail view wiring (#3466): the current-mailbox title and count, the list's
 * scroll and focus memory, offline guidance and the error surface.
 *
 * The 09 archive module owns triage; this module owns what the reader sees
 * around the list — it never changes a message. Loaded after 12_mail_ui, and
 * the shell calls its hooks after each swap.
 */
(function (window, document) {
  if (window.GBMailView) return;

  var state = { scrollAt: 0, saveTimer: null };

  function ui() {
    return window.GBMailUI || null;
  }

  function t(key, fallback, params) {
    if (window.GBMailTriage) return window.GBMailTriage.t(key, fallback, params);
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    return text;
  }

  function setStatus(message, kind) {
    if (window.GBMailTriage) window.GBMailTriage.announce(message, kind);
  }

  function updateFolderTitle() {
    var active = document.querySelector("#mail-folders .nav-item.active");
    var title = document.getElementById("folder-title");
    if (active && title) {
      var label = active.querySelector(".nav-label");
      var key = label ? label.getAttribute("data-i18n") : "";
      if (label && label.textContent.trim()) title.textContent = label.textContent.trim();
      if (key) title.setAttribute("data-i18n", key);
    }
    var count = document.getElementById("folder-count");
    if (!count || !window.GBMailTriage) return;
    var rows = window.GBMailTriage.rows();
    var total = rows.length;
    var unread = rows.filter(function (row) {
      return row.classList.contains("unread");
    }).length;
    var label = total === 1
      ? t("mail-count-one", "1 conversation")
      : t("mail-count-messages", "{count} conversations", { count: total });
    if (unread > 0) {
      // The current mailbox shows its unread count even when the rail is
      // collapsed.
      label += " \u00b7 " + t("mail-thread-unread-count", "{count} unread", { count: unread });
    }
    count.textContent = label;
  }

  function bindScroll() {
    var list = document.getElementById("mail-list");
    if (!list || list.dataset.mailScrollState) return;
    list.dataset.mailScrollState = "1";
    list.addEventListener("scroll", function () {
      state.scrollAt = list.scrollTop;
      if (state.saveTimer) window.clearTimeout(state.saveTimer);
      state.saveTimer = window.setTimeout(function () {
        if (ui()) ui().writePrefs({ scroll: state.scrollAt });
      }, 250);
    });
  }

  function restoreScroll() {
    var list = document.getElementById("mail-list");
    if (!list || !ui()) return;
    var prefs = ui().readPrefs();
    if (typeof prefs.scroll === "number") list.scrollTop = prefs.scroll;
  }

  function trackSelection() {
    var view = document.querySelector("#mail-content .thread-view");
    if (view && ui()) ui().writePrefs({ thread: view.getAttribute("data-thread-id") || "" });
  }

  function resetReaderScroll() {
    var content = document.getElementById("mail-content");
    if (content) content.scrollTop = 0;
  }

  function offline() {
    setStatus(t("mail-offline-desc", "Showing the messages already downloaded. Sending and filing need a connection."), "warning");
  }

  function online() {
    setStatus(t("mail-online-resumed", "Back online."), "success");
    if (ui()) ui().refreshView();
  }

  function bindReaderReveal() {
    var list = document.getElementById("mail-list");
    if (!list || list.dataset.mailReaderBound || !ui()) return;
    list.dataset.mailReaderBound = "1";
    // Choosing a conversation while the reading pane is hidden brings the
    // pane back instead of loading into an invisible column.
    list.addEventListener("click", function (event) {
      if (!event.target.closest || !event.target.closest(".mail-item")) return;
      var prefs = ui().readPrefs();
      if (prefs.reader === false) {
        ui().writePrefs({ reader: true });
        ui().applyReader(true);
      }
    });
  }

  function init() {
    bindScroll();
    bindReaderReveal();
    restoreScroll();
    updateFolderTitle();
    /* A reopened Mail window calls init again with a fresh list; the window
     * listeners belong to the desktop page, not to one window body. */
    if (state.eventsBound) return;
    state.eventsBound = true;
    window.addEventListener("offline", offline);
    window.addEventListener("online", online);
  }

  function afterListSwap() {
    // Folder, mailbox and search replacements can leave invisible selections.
    // Keep checked rows on an append without moving focus out of the search.
    var selected = window.selectedEmails;
    if (selected && selected.size) {
      var checked = new Set();
      document.querySelectorAll("#mail-list .mail-item-checkbox:checked").forEach(function (box) {
        checked.add(box.dataset.id);
      });
      selected.forEach(function (id) {
        if (!checked.has(id)) selected.delete(id);
      });
      if (typeof window.updateBulkActions === "function") window.updateBulkActions();
    }
    bindScroll();
    updateFolderTitle();
    restoreScroll();
  }

  function afterRailSwap() {
    updateFolderTitle();
    if (!document.querySelector("#mail-folders .nav-item.active")) {
      var inbox = document.querySelector('#mail-folders [data-folder="inbox"]');
      if (inbox) inbox.classList.add("active");
    }
  }

  function afterContentSwap() {
    trackSelection();
    resetReaderScroll();
  }

  document.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event.detail || {};
    var target = detail.target;
    if (!target || target.id !== "mail-list" || !detail.xhr) return;
    if (detail.xhr.status === 401 || detail.xhr.status === 403) {
      setStatus(t("mail-archive-denied", "Your session expired. Sign in again to archive mail."), "error");
    } else if (detail.xhr.status >= 400) {
      setStatus(t("mail-list-error-desc", "There was an error. Please try again later."), "error");
    }
  });
  document.addEventListener("htmx:afterRequest", function (event) {
    var target = event.detail && event.detail.target;
    if (target && target.id === "mail-content") {
      trackSelection();
      resetReaderScroll();
    }
  });

  window.GBMailView = {
    init: init,
    updateFolderTitle: updateFolderTitle,
    afterListSwap: afterListSwap,
    afterRailSwap: afterRailSwap,
    afterContentSwap: afterContentSwap,
  };
})(window, document);
