"use strict";


(function () {
  var MC = window.GBMultiChat;

  function installStockRenderGuard() {
    if (window.addMessage && !window.addMessage.__mcGuarded) {
      var origAdd = window.addMessage;
      var guarded = function (sender, content, msgId, reasoning) {
        var stockMain = document.querySelector("[data-mc-stock][data-chat-messages]");
        var parallelActive = MC.activeId && MC.tabs[MC.activeId] &&
          !MC.tabs[MC.activeId].usesStockDom;
        if (!parallelActive || !stockMain) return origAdd.apply(this, arguments);
        var paneMsgs = document.getElementById("messages");
        if (paneMsgs) paneMsgs.removeAttribute("id");
        stockMain.id = "messages";
        try {
          return origAdd.apply(this, arguments);
        } finally {
          stockMain.removeAttribute("id");
          if (paneMsgs) paneMsgs.id = "messages";
        }
      };
      guarded.__mcGuarded = true;
      window.addMessage = guarded;
    }
  }


  window.addEventListener("gb-tab-focused", function (e) {
    var tab = e && e.detail && e.detail.tab;
    if (!tab || !window.GBTabs) return;
    if (tab.id === "tab-default") {
      var def = MC.tabs["tab-default"];
      if (def) MC.mountActive(def);
      if (MC.activeId !== tab.id) MC.switchTo(tab.id);
      return;
    }
    var t = MC.tabs[tab.id];
    if (!t) {
      t = MC.ensureTab(tab.id, tab.title, tab.sessionId || null);
      t.kind = tab.kind || "chat";
      MC.mountActive(t);
      MC.connectTab(t);
      if (tab.sessionId) MC.replayHistory(t);
      MC.installSendRouter();
      if (typeof MC.syncActiveSession === "function") MC.syncActiveSession(t);
      return;
    }
    if (MC.activeId !== tab.id) MC.switchTo(tab.id);
    else MC.mountActive(t);
  });

  window.addEventListener("gb-chat-session-changed", function (e) {
    var d = (e && e.detail) || {};
    var sid = d.session_id;
    if (!sid || !window.GBTabs) return;
    if (d.source === "tab" && d.tab_id && d.tab_id !== "tab-default") return;
    var def = MC.tabs["tab-default"];
    if (def) def.sessionId = sid;
    GBTabs.state.tabs.forEach(function (st) {
      if (st.id === "tab-default") st.sessionId = sid;
    });
    var stock = MC.ensureStockSurface();
    if (stock && !stock.childElementCount && typeof loadSessionHistory === "function" &&
        stock.dataset.loadedSession !== sid) {
      stock.dataset.loadedSession = sid;
      loadSessionHistory(sid);
    }
    if (typeof GBTabs.schedulePersist === "function") GBTabs.schedulePersist();
  });

  function defaultSessionId() {
    if (window.GBTabs && GBTabs.state && Array.isArray(GBTabs.state.tabs)) {
      var st = GBTabs.state.tabs.find(function (tab) { return tab.id === "tab-default"; });
      if (st && st.sessionId) return String(st.sessionId);
    }
    var def = MC.tabs["tab-default"];
    if (def && def.sessionId) return String(def.sessionId);
    return "";
  }

  function stockSurface() {
    var wrap = MC.wrapper();
    if (!wrap || !wrap.querySelector) return null;
    return wrap.querySelector("[data-mc-stock][data-chat-messages]") ||
      wrap.querySelector('[data-chat-messages="stock"]');
  }

  MC.routeToDefaultTab = function (fn, sidOverride) {
    var stock = stockSurface();
    if (!stock) return fn();
    if (document.getElementById("messages") === stock) return fn();
    var wrap = MC.wrapper();
    var stockSugg = wrap && wrap.querySelector
      ? (wrap.querySelector("footer .suggestions-container[data-mc-stock]") ||
         wrap.querySelector("footer .suggestions-container:not([id])"))
      : null;
    var active = document.getElementById("messages");
    var activeSugg = document.getElementById("suggestions");
    var prevSession = window.ChatState ? ChatState.currentSessionId : null;
    var sid = sidOverride || defaultSessionId();
    if (active && active !== stock) active.removeAttribute("id");
    if (stockSugg && activeSugg !== stockSugg) {
      if (activeSugg) activeSugg.removeAttribute("id");
      stockSugg.id = "suggestions";
    }
    stock.id = "messages";
    if (window.ChatState && sid) ChatState.currentSessionId = sid;
    try {
      return fn();
    } finally {
      if (stock.id === "messages") stock.removeAttribute("id");
      if (active && active !== stock) active.id = "messages";
      if (stockSugg && stockSugg.id === "suggestions") stockSugg.removeAttribute("id");
      if (activeSugg && activeSugg !== stockSugg) activeSugg.id = "suggestions";
      if (window.ChatState) ChatState.currentSessionId = prevSession;
    }
  };

  MC.onDefaultTabFrame = function (data) {
    if (!data) return;
    var frameSession = String(data.session_id || "");
    var sid = defaultSessionId();
    if (frameSession && sid && frameSession !== sid) return;
    MC.routeToDefaultTab(function () {
      if (data.message_type === 1) {
        if (data.sender_client_id && data.sender_client_id === ChatState.clientId) return;
        if (!data.sender_client_id && data.sender_id && data.sender_id === ChatState.currentUserId) return;
        if (data.content && typeof data.content === "string" && data.content.trim() !== "") {
          if (typeof addMessage === "function") {
            addMessage("user", data.content, data.message_id || data.id || null, null, data.timestamp);
          }
        }
        return;
      }
      if (data.message_type === 2 && typeof processMessage === "function") {
        processMessage(data);
      }
    }, frameSession);
  };

  var lastNewChatAt = 0;
  MC.newChatTab = function () {
    if (MC.blocked) return false;
    if (!window.GBTabs) return false;
    var now = Date.now();
    if (now - lastNewChatAt < 400) return false;
    lastNewChatAt = now;
    var tab = GBTabs.createTab({
      kind: "chat",
      title: "Chat " + ++MC.seq,
      faviconGlyph: "\u{1F4AC}",
    });
    var t = MC.ensureTab(tab.id, tab.title, null);
    t.freshSession = true;
    MC.mountActive(t);
    MC.connectTab(t);
    MC.installSendRouter();
    var input = MC.q("messageInput");
    if (input) input.focus({ preventScroll: true });
    return true;
  };

  document.addEventListener("click", function (e) {
    if (!e.target.closest || !e.target.closest("#gbTabNew")) return;
    if (MC.blocked) return;  
    e.stopPropagation();
    e.preventDefault();
    MC.newChatTab();
  }, true);

  function pruneTabs() {
    if (!window.GBTabs || !GBTabs.state) return;
    var seen = {};
    var activeId = GBTabs.state.activeTabId || null;
    var activeTab = null;
    for (var ai = 0; ai < GBTabs.state.tabs.length; ai++) {
      if (GBTabs.state.tabs[ai].id === activeId) { activeTab = GBTabs.state.tabs[ai]; break; }
    }
    if (activeTab && activeTab.sessionId) seen[activeTab.sessionId] = true;
    var kept = [];
    GBTabs.state.tabs.forEach(function (st) {
      if (st.id === "tab-default") {
        if (st.sessionId) seen[st.sessionId] = true;
        kept.unshift(st);
        return;
      }
      if (st.id === activeId) {
        kept.push(st);
        return;
      }
      if (!st.sessionId && st.fresh && Date.now() - st.fresh < 120000) {
        kept.push(st);
        return;
      }
      if (!st.sessionId || seen[st.sessionId]) return;
      seen[st.sessionId] = true;
      kept.push(st);
    });
    while (kept.length > 10) kept.splice(kept.length - 1, 1);
    if (kept.length !== GBTabs.state.tabs.length) {
      var dropped = GBTabs.state.tabs.filter(function (st) {
        return !kept.some(function (k) { return k.id === st.id; });
      });
      GBTabs.state.tabs = kept;
      dropped.forEach(function (st) {
        if (MC.tabs[st.id]) {
          if (MC.tabs[st.id].pane && MC.tabs[st.id].pane.parentNode) {
            MC.tabs[st.id].pane.parentNode.removeChild(MC.tabs[st.id].pane);
          }
          delete MC.tabs[st.id];
        }
      });
      if (!kept.some(function (k) { return k.id === GBTabs.state.activeTabId; })) {
        var fallback = kept[0] || null;
        if (fallback) {
          GBTabs.state.activeTabId = fallback.id;
          setTimeout(function () {
            window.dispatchEvent(new CustomEvent("gb-tab-focused", { detail: { tab: fallback } }));
          }, 0);
        }
      }
      if (typeof GBTabs.schedulePersist === "function") GBTabs.schedulePersist();
    }
  }

  var titlesSynced = false;
  function syncTabTitles(force) {
    if (titlesSynced && !force) return;
    if (!window.GBTabs || !GBTabs.state) return;
    var pending = GBTabs.state.tabs.filter(function (st) {
      return st.sessionId && st.id !== "tab-default";
    });
    if (!pending.length) return;
    if (!force) titlesSynced = true;
    fetch("/api/chat/history/sessions?limit=50", {
      headers: { Authorization: "Bearer " + MC.token() },
    })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (!data || !Array.isArray(data.sessions)) return;
        var byId = {};
        data.sessions.forEach(function (s) { byId[s.session_id] = s.title; });
        var changed = false;
        var now = Date.now();
        GBTabs.state.tabs = GBTabs.state.tabs.filter(function (st) {
          if (st.id === "tab-default") return true;
          if (st.id === GBTabs.state.activeTabId) return true;
          if (!byId[st.sessionId]) {
            if (st.fresh && now - st.fresh < 120000) return true;
            if (/^(Chat \d+|Conversation)$/.test(st.title)) {
              changed = true;
              return false;
            }
          }
          if (byId[st.sessionId]) {
            if (st.title !== byId[st.sessionId]) {
              st.title = byId[st.sessionId];
              changed = true;
            }
            return true;
          }
          return true;
        });
        if (changed) {
          if (!GBTabs.state.tabs.some(function (st) {
            return st.id === GBTabs.state.activeTabId;
          })) {
            GBTabs.state.activeTabId = GBTabs.state.tabs.length
              ? GBTabs.state.tabs[0].id
              : null;
          }
          if (typeof GBTabs.writeLocal === "function") {
            GBTabs.writeLocal(GBTabs.state.tabs);
          }
          if (typeof GBTabs.schedulePersist === "function") GBTabs.schedulePersist();
          GBTabs.renderStrip();
          if (window.GBSidebarConvos && typeof GBSidebarConvos.loadHistory === "function") {
            GBSidebarConvos.loadHistory();
          }
        }
      })
      .catch(function () {   });
  }

  (function hookStripRender() {
    if (!window.GBTabs || !GBTabs.renderStrip || GBTabs.renderStrip.__mcPruned) return;
    var orig = GBTabs.renderStrip;
    var wrapped = function () {
      pruneTabs();
      return orig.apply(this, arguments);
    };
    wrapped.__mcPruned = true;
    GBTabs.renderStrip = wrapped;
  })();

  (function hookBotMessagesForTitles() {
    if (!window.addMessage || window.addMessage.__mcTitleHook) return;
    var orig = window.addMessage;
    var refreshed = false;
    var hooked = function (sender) {
      var out = orig.apply(this, arguments);
      if (sender === "bot" && !refreshed) {
        refreshed = true;
        setTimeout(function () { MC.syncTabTitles(true); }, 2500);
      }
      return out;
    };
    hooked.__mcTitleHook = true;
    window.addMessage = hooked;
  })();

  MC.installStockRenderGuard = installStockRenderGuard;
  MC.pruneTabs = pruneTabs;
  MC.syncTabTitles = syncTabTitles;
})();
