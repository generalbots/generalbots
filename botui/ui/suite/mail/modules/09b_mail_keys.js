"use strict";

/*
 * Mail triage keyboard (#3481 / #3502).
 *
 * List-first shortcuts: j/k or arrows to move, Enter to open, e to archive,
 * u to undo, r/a/f to answer the open message, c to compose, / to search and
 * ? for the guide. Nothing fires while the focus is in a field or a dialog is
 * open, so typing a reply never moves or archives mail.
 */
(function (window, document) {
  if (window.GBMailKeys) return;

  function triage() {
    return window.GBMailTriage || null;
  }

  function clickAction(selector) {
    var button = document.querySelector("#mail-content " + selector);
    if (!button) return false;
    button.click();
    return true;
  }

  function openGuide() {
    var modal = document.getElementById("mail-shortcuts-modal");
    if (!modal || !modal.showModal || modal.open) return;
    modal.__mailGuideOpener = document.activeElement;
    modal.showModal();
    var close = modal.querySelector("[data-mail-shortcuts-close]");
    if (close && typeof close.focus === "function") close.focus();
  }

  function bindGuideFocusRestore() {
    var modal = document.getElementById("mail-shortcuts-modal");
    if (!modal || modal.__mailGuideFocusBound) return;
    modal.__mailGuideFocusBound = true;
    modal.addEventListener("close", function () {
      var opener = modal.__mailGuideOpener;
      modal.__mailGuideOpener = null;
      if (!opener || opener === document.body || !opener.isConnected || typeof opener.focus !== "function") {
        opener = document.getElementById("mail-shortcuts-button");
      }
      if (opener && typeof opener.focus === "function") opener.focus();
    });
  }

  function handleKey(event) {
    var api = triage();
    if (!api) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (api.isTyping(event.target) || api.dialogOpen()) return;
    var key = event.key;
    if (key === "j" || key === "ArrowDown") {
      event.preventDefault();
      api.moveFocus(1);
      return;
    }
    if (key === "k" || key === "ArrowUp") {
      event.preventDefault();
      api.moveFocus(-1);
      return;
    }
    if (key === "Enter") {
      if (api.focusedRow()) {
        event.preventDefault();
        api.openFocused();
      }
      return;
    }
    if (key === "e") {
      event.preventDefault();
      api.archiveFocused();
      return;
    }
    if (key === "u") {
      event.preventDefault();
      api.undoArchive();
      return;
    }
    if (key === "r") {
      if (clickAction(".thread-message.is-active-message .thread-msg-action[data-reply-from], .thread-reply-primary")) {
        event.preventDefault();
      }
      return;
    }
    if (key === "a") {
      if (clickAction('.thread-message.is-active-message .thread-msg-action[data-reply-to], .thread-reply [data-reply-to]')) {
        event.preventDefault();
      }
      return;
    }
    if (key === "f") {
      if (clickAction(".thread-message.is-active-message .thread-msg-action[data-forward-from]")) {
        event.preventDefault();
      }
      return;
    }
    if (key === "c") {
      event.preventDefault();
      if (typeof window.openCompose === "function") window.openCompose();
      return;
    }
    if (key === "/") {
      event.preventDefault();
      var search = document.getElementById("email-search");
      if (search) search.focus();
      return;
    }
    if (key === "?") {
      event.preventDefault();
      openGuide();
    }
  }

  document.addEventListener("keydown", handleKey);
  bindGuideFocusRestore();

  window.GBMailKeys = { openGuide: openGuide };
})(window, document);
