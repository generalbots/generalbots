"use strict";


(function () {
  var MC = (window.GBMultiChat = {
    tabs: {},  
    activeId: null,
    seq: 0,
  });

  var STORAGE_KEY = "gb.multichat.v1";

  function q(id) {
    return document.getElementById(id);
  }

  function wrapper() {
    return q("chatContentWrapper");
  }

  function strip() {
    return q("gbTabStrip");
  }

  function tabRecord(id) {
    return MC.tabs[id] || null;
  }

  function token() {
    return (
      (window.GBTabs && GBTabs.token && GBTabs.token()) ||
      (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
      (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
      sessionStorage.getItem("gb-access-token") ||
      ""
    );
  }

  function esc(s) {
    var d = document.createElement("div");
    d.textContent = s == null ? "" : String(s);
    return d.innerHTML;
  }


  function currentScope() {
    try {
      if (window.GBSessionIsolation && typeof window.GBSessionIsolation.currentScope === "function") {
        return window.GBSessionIsolation.currentScope();
      }
      return localStorage.getItem("gb-local-identity") || "";
    } catch (e) {
      return "";
    }
  }

  function persist() {
    try {
      var rec = { tabs: {}, activeId: MC.activeId, scope: currentScope() };
      Object.keys(MC.tabs).forEach(function (id) {
        var t = MC.tabs[id];
        rec.tabs[id] = {
          title: t.title,
          sessionId: t.sessionId,
          scrollback: t.scrollback.slice(-100),
          unread: t.unread || 0,
        };
      });
      localStorage.setItem(STORAGE_KEY, JSON.stringify(rec));
    } catch (e) {   }
  }

  var persistTimer = null;
  function schedulePersist() {
    if (persistTimer) return;
    persistTimer = setTimeout(function () {
      persistTimer = null;
      persist();
    }, 500);
  }

  function restore() {
    var rec = null;
    try {
      rec = gbStoreGet(STORAGE_KEY, null);
    } catch (e) { rec = null; }
    if (!rec || !rec.tabs) return false;
    // Session ids and scrollback are identity-scoped (#3572): never restore
    // another account's conversation into this one.
    var scope = currentScope();
    if (scope && rec.scope !== scope) {
      try { localStorage.removeItem(STORAGE_KEY); } catch (e) {   }
      return false;
    }
    var ids = Object.keys(rec.tabs);
    if (!ids.length) return false;
    ids.forEach(function (id) {
      var saved = rec.tabs[id];
      var tab = MC.ensureTab(id, saved.title || "Chat", saved.sessionId || null);
      if (tab.usesStockDom || id === "tab-default") {
        tab.scrollback = [];
      } else {
        tab.scrollback = Array.isArray(saved.scrollback) ? saved.scrollback.slice(-100) : [];
      }
      tab.needsHistoryReplay = tab.scrollback.length === 0 && !!tab.sessionId;
      tab.scrollback.forEach(function (m) {
        MC.appendToContainer(tab.pane, m.sender === "user" ? "user" : "bot", m.content);
      });
    });
    var target = rec.activeId && MC.tabs[rec.activeId] ? rec.activeId : null;
    if (!target) {
      var ids2 = Object.keys(MC.tabs);
      target = ids2.length ? ids2[ids2.length - 1] : null;
    }
    if (target) MC.switchTo(target);
    return true;
  }

  MC.q = q;
  MC.wrapper = wrapper;
  MC.token = token;
  MC.esc = esc;
  MC.schedulePersist = schedulePersist;
  MC.restore = restore;
})();
