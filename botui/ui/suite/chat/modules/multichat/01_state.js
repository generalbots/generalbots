"use strict";


(function () {
  var MC = (window.GBMultiChat = {
    tabs: Object.create(null),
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
      var scope = currentScope();
      if (!scope) return;
      var rec = { tabs: Object.create(null), activeId: MC.activeId, scope: scope };
      Object.keys(MC.tabs).forEach(function (id) {
        var t = MC.tabs[id];
        rec.tabs[id] = {
          title: t.title,
          sessionId: t.sessionId,
          // History is fetched through the server's lock and membership checks.
          unread: t.unread || 0,
        };
      });
      localStorage.setItem(STORAGE_KEY, JSON.stringify(rec));
    } catch (e) {   }
  }

  var persistTimer = null;
  function schedulePersist() {
    if (persistTimer) return;
    var scope = currentScope();
    persistTimer = setTimeout(function () {
      persistTimer = null;
      if (scope && scope === currentScope()) persist();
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
    if (!scope) return false;
    if (rec.scope !== scope) {
      try { localStorage.removeItem(STORAGE_KEY); } catch (e) {   }
      return false;
    }
    var ids = Object.keys(rec.tabs);
    if (!ids.length) return false;
    ids.forEach(function (id) {
      var saved = rec.tabs[id];
      if (!saved || typeof saved !== "object" || !/^tab-[\w-]+$/.test(id)) return;
      var tab = MC.ensureTab(id, saved.title || "Chat", saved.sessionId || null);
      tab.scrollback = [];
      tab.needsHistoryReplay = !!tab.sessionId && !tab.usesStockDom;
    });
    var target = rec.activeId && MC.tabs[rec.activeId] ? rec.activeId : null;
    if (!target) {
      var ids2 = Object.keys(MC.tabs);
      target = ids2.length ? ids2[ids2.length - 1] : null;
    }
    if (target) MC.switchTo(target);
    return true;
  }

  function resetTabs() {
    if (persistTimer) clearTimeout(persistTimer);
    persistTimer = null;
    var tabs = MC.tabs;
    MC.tabs = Object.create(null);
    MC.activeId = null;
    Object.keys(tabs).forEach(function (id) {
      var tab = tabs[id];
      tab.wsGeneration = (tab.wsGeneration || 0) + 1;
      MC.clearTabAck?.(tab);
      tab.pending = [];
      tab.scrollback = [];
      if (tab.ws) {
        tab.ws.onopen = tab.ws.onmessage = tab.ws.onclose = tab.ws.onerror = null;
        try { tab.ws.close(1000); } catch (e) { /* already closed */ }
      }
      if (!tab.usesStockDom) tab.pane?.remove();
    });
  }
  window.addEventListener("gb:auth:logout", resetTabs);
  window.addEventListener("gb:session:cleared", resetTabs);
  MC.q = q;
  MC.wrapper = wrapper;
  MC.token = token;
  MC.esc = esc;
  MC.schedulePersist = schedulePersist;
  MC.restore = restore;
})();
