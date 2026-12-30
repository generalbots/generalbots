"use strict";

/* #3680 — return from Chat to the exact Mail source.
   The return target is a validated, session-scoped work item; this module
   only navigates the folder/list/thread and highlights the selected message.
   It never touches the composer, the draft model or any unsent text. */
(function (window, document) {
  if (window.GBMailWorkItem) return;

  function api() {
    return window.GBEntityChat && window.GBEntityChat.workItem || null;
  }

  function currentFolder() {
    return typeof window.currentFolder === "string" && window.currentFolder
      ? window.currentFolder : "inbox";
  }

  function request(url, target) {
    if (window.htmx && typeof window.htmx.ajax === "function") {
      window.htmx.ajax("GET", url, { target: target, swap: "innerHTML" });
      return true;
    }
    if (window.fetch) {
      window.fetch(url, { credentials: "same-origin", headers: { Accept: "text/html" } })
        .then(function (response) { return response.ok ? response.text() : ""; })
        .then(function (html) {
          var el = document.querySelector(target);
          if (el && html) el.innerHTML = html;
        })
        .catch(function () { /* navigation stays best-effort */ });
      return true;
    }
    return false;
  }

  function highlightMessage(messageId) {
    if (!messageId) return false;
    var selector = '#mail-content .thread-message[data-id="' + messageId + '"]';
    var node = document.querySelector(selector);
    if (!node) return false;
    node.open = true;
    node.classList.add("gb-work-item-return-target");
    if (window.GBMailWorkItem) window.GBMailWorkItem.pendingMessageId = "";
    if (typeof node.scrollIntoView === "function") {
      node.scrollIntoView({ block: "center", behavior: "smooth" });
    }
    if (window.GBMailThreadSelection && typeof window.GBMailThreadSelection.setTarget === "function") {
      var view = document.querySelector("#mail-content .thread-view");
      if (view) window.GBMailThreadSelection.setTarget(view, node);
    }
    return true;
  }

  function selectFolder(folder) {
    window.currentFolder = folder;
    if (typeof document.querySelectorAll === "function") {
      document.querySelectorAll("#mail-folders .nav-item").forEach(function (item) {
        var active = item.getAttribute && item.getAttribute("data-folder") === folder;
        if (item.classList) item.classList.toggle("active", active);
      });
    }
  }

  function restore(item) {
    if (!item || item.kind !== "mail") return false;
    var selection = item.selection || {};
    var folder = String(selection.folder || "inbox");
    if (!/^[a-z0-9_-]{1,40}$/i.test(folder)) folder = "inbox";
    selectFolder(folder);
    var folderQuery = "&account=" + encodeURIComponent(window.__gbMailAccount || "");
    request("/api/ui/email/list?folder=" + encodeURIComponent(folder), "#mail-list");
    var threadId = selection.threadId || item.id;
    if (!threadId) return true;
    if (window.GBMailWorkItem) window.GBMailWorkItem.pendingMessageId = selection.messageId || "";
    request("/api/ui/email/thread/" + encodeURIComponent(threadId) +
      "?folder=" + encodeURIComponent(folder) + folderQuery, "#mail-content");
    var tries = 0;
    var timer = window.setInterval(function () {
      tries += 1;
      if (highlightMessage(selection.messageId) || tries > 30) {
        window.clearInterval(timer);
      }
    }, 150);
    return true;
  }

  function restoreFromReturn() {
    var work = api();
    if (!work || typeof work.consumeReturn !== "function") return false;
    var item = work.consumeReturn("mail");
    return item ? restore(item) : false;
  }

  window.addEventListener("gb:work-item-return", function (event) {
    var item = event && event.detail && event.detail.item;
    if (item && item.kind === "mail") restore(item);
  });
  document.addEventListener("DOMContentLoaded", restoreFromReturn);
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && target.id === "mail-content") {
      var pending = window.GBMailWorkItem && window.GBMailWorkItem.pendingMessageId;
      if (pending) highlightMessage(pending);
    }
  });

  window.GBMailWorkItem = {
    restore: restore,
    restoreFromReturn: restoreFromReturn,
    highlightMessage: highlightMessage,
    pendingMessageId: ""
  };
})(window, document);
