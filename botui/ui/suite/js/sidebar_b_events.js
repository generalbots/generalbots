"use strict";
(function () {
  var fns = window.__GBSidebarFns || {};
  var loadHistory = fns.loadHistory || function () {};
  var highlightActive = fns.highlightActive || function () {};
  var openConversation = fns.openConversation || function () {};
  var newConversation = fns.newConversation || function () {};
  var refreshUser = fns.refreshUser || function () {};
  window.updateLoginButton = refreshUser;

  window.addEventListener("gb-chat-session-changed", function (e) {
    var sid = e && e.detail && e.detail.session_id ? String(e.detail.session_id) : "";
    if (sid) highlightActive(sid);
    loadHistory();
  });

  window.addEventListener("gb-chat-message-sent", function () {
    clearTimeout(window.__gbSidebarRefreshTimer);
    window.__gbSidebarRefreshTimer = setTimeout(loadHistory, 1500);
  });

  var toggleBtn = document.querySelector(".chat-sidebar-toggle");
  if (toggleBtn) {
    toggleBtn.addEventListener("click", loadHistory);
  }

  document.addEventListener("click", function (e) {
    if (e.target && e.target.closest && e.target.closest("#sidebarNewChatBtn")) {
      newConversation();
    }
  });

  window.GBSidebar = {
    loadHistory: loadHistory,
    openConversation: openConversation,
    newConversation: newConversation,
    refreshUser: refreshUser,
  };


  function deferIdle(fn) {
    if (typeof window.requestIdleCallback === "function") return window.requestIdleCallback(fn, { timeout: 800 });
    return window.setTimeout(fn, 1);
  }

  function init() {
    deferIdle(fns.renderApps || window.renderApps || function () {});
    refreshUser();
    loadHistory();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
