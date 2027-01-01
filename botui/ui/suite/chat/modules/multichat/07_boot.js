"use strict";


(function () {
  var MC = window.GBMultiChat;


  var _started = false;
  var _bootId = null;
  var BOOT_AT = Date.now();

  function ensureStockSurface() {
    var wrap = MC.wrapper();
    if (!wrap) return null;
    var footer = wrap.querySelector("footer");
    var stock = wrap.querySelector("#messages") ||
      wrap.querySelector("[data-mc-stock][data-chat-messages]");
    if (!stock) {
      var candidates = wrap.querySelectorAll("[data-chat-messages]");
      for (var i = 0; i < candidates.length; i++) {
        if (!candidates[i].classList.contains("chat-pane-messages")) {
          stock = candidates[i];
          break;
        }
      }
    }
    if (!stock) {
      stock = document.createElement("section");
      stock.setAttribute("data-chat-messages", "stock");
      if (footer) wrap.insertBefore(stock, footer);
      else wrap.appendChild(stock);
    }
    stock.id = "messages";
    stock.setAttribute("role", "log");
    stock.setAttribute("aria-live", "polite");
    stock.setAttribute("data-chat-messages", "stock");
    stock.style.display = "";
    var all = wrap.querySelectorAll("[data-chat-messages]");
    for (var j = 0; j < all.length; j++) {
      if (all[j] !== stock && !all[j].classList.contains("chat-pane-messages")) {
        all[j].remove();
      }
    }
    return stock;
  }

  function pruneRestoredTabs() {
    if (!window.GBTabs || !GBTabs.state || !Array.isArray(GBTabs.state.tabs)) return;
    var seen = { "tab-default": true };
    var RESTORED_LIMIT = 2;
    var currentSession = (window.ChatState && ChatState.currentSessionId) || null;
    var defaultTab = null;
    var activeTab = null;
    var rest = [];
    GBTabs.state.tabs.forEach(function (tab) {
      if (tab.id === "tab-default") { defaultTab = tab; return; }
      if (tab.id === GBTabs.state.activeTabId) { activeTab = tab; return; }
      if (tab.fresh && tab.fresh > BOOT_AT + 1500) { rest.push(tab); return; }
      if (tab.sessionId && !seen[tab.sessionId]) {
        seen[tab.sessionId] = true;
        rest.push(tab);
      }
    });
    var currentTab = rest.filter(function (tab) {
      return currentSession && tab.sessionId === currentSession;
    });
    var others = rest.filter(function (tab) {
      return !(currentSession && tab.sessionId === currentSession);
    });
    var keepRest = currentTab.concat(others.slice(Math.max(0, others.length - RESTORED_LIMIT)));
    keepRest.forEach(function (tab) { tab.restored = true; });
    var keep = [];
    if (defaultTab) keep.push(defaultTab);
    if (activeTab) keep.push(activeTab);
    keep = keep.concat(keepRest);
    if (keep.length === GBTabs.state.tabs.length &&
        keep.some(function (tab) { return tab.id === GBTabs.state.activeTabId; })) {
      GBTabs.renderStrip();
      return;
    }
    GBTabs.state.tabs = keep;
    if (!keep.some(function (tab) { return tab.id === GBTabs.state.activeTabId; })) {
      GBTabs.state.activeTabId = "tab-default";
      var def = keep.find(function (tab) { return tab.id === "tab-default"; });
      if (def) {
        setTimeout(function () {
          window.dispatchEvent(new CustomEvent("gb-tab-focused", { detail: { tab: def } }));
        }, 0);
      }
    }
    Object.keys(MC.tabs || {}).forEach(function (id) {
      if (id === "tab-default") return;
      if (!keep.some(function (tab) { return tab.id === id; })) {
        var rec = MC.tabs[id];
        if (rec && rec.ws) { try { rec.ws.close(); } catch (e) { window.gbLogError ? gbLogError(e, "setTimeout") : console.error("setTimeout", e); } }
        delete MC.tabs[id];
      }
    });
    if (typeof GBTabs.writeLocal === "function") GBTabs.writeLocal(GBTabs.state.tabs);
    if (typeof GBTabs.schedulePersist === "function") GBTabs.schedulePersist();
    GBTabs.renderStrip();
  }

  MC.start = function () {
    MC.installStockRenderGuard();
    var msgsNow = MC.q("messages");
    if (!msgsNow) {
      MC.blocked = true;
      var tries = 0;
      var iv = setInterval(function () {
        ++tries;
        if (MC.q("messages") || tries > 40) {
          clearInterval(iv);
          MC.blocked = false;
          MC.start();
        }
      }, 250);
      return;
    }
    if (_started && _bootId === msgsNow.__mcBoot) return;
    _started = true;
    _bootId = msgsNow.__mcBoot = "boot-" + Date.now();
    if (MC.wrapper()) {
      MC.wrapper().querySelectorAll(".chat-pane").forEach(function (p) { p.remove(); });
    }
    MC.tabs = Object.create(null);
    _started = true;
    var orig = GBTabs.defaultTab();
    if (!GBTabs.state.tabs.length) GBTabs.activate();
    var defaultIndex = -1;
    for (var di = 0; di < GBTabs.state.tabs.length; di++) {
      if (GBTabs.state.tabs[di].id === "tab-default") { defaultIndex = di; break; }
    }
    if (defaultIndex === -1) {
      GBTabs.state.tabs.unshift(orig);
    } else if (defaultIndex > 0) {
      GBTabs.state.tabs.splice(0, 0, GBTabs.state.tabs.splice(defaultIndex, 1)[0]);
    }
    var first = GBTabs.state.tabs[0] || GBTabs.createTab({ kind: "chat", title: orig.title, pinned: true });
    if (window.ChatState && ChatState.currentSessionId) {
      first.sessionId = ChatState.currentSessionId;
    }
    var t = MC.ensureTab(first.id, first.title, first.sessionId || null);
    t.usesStockDom = true;
    t.pane = null;
    t.usesStockDom = true;
    t.pane = null;
    MC.activeId = first.id;
    pruneRestoredTabs();
    var stockSurface = MC.ensureStockSurface();
    if (stockSurface && !stockSurface.childElementCount &&
        window.ChatState && ChatState.currentSessionId &&
        stockSurface.dataset.loadedSession !== ChatState.currentSessionId &&
        typeof loadSessionHistory === "function") {
      stockSurface.dataset.loadedSession = ChatState.currentSessionId;
      loadSessionHistory(ChatState.currentSessionId);
    }
    if (t && t.usesStockDom) MC.mountActive(t);
    var restored = MC.restore();
    MC.pruneTabs();
    MC.syncTabTitles();
    MC.installSendRouter();
    if (GBTabs.state.activeTabId !== first.id) {
      GBTabs.state.activeTabId = first.id;
      MC.activeId = first.id;
      GBTabs.renderStrip();
    }
    for (var i = GBTabs.state.tabs.length - 1; i >= 0; i--) {
      var st = GBTabs.state.tabs[i];
      if (MC.tabs[st.id]) continue;
      var isDefault = st.id === "tab-default";
      if (!isDefault && !st.sessionId) {
        GBTabs.state.tabs.splice(i, 1);
        continue;
      }
      var rec = MC.ensureTab(st.id, st.title, !isDefault && st.sessionId ? st.sessionId : null);
      if (isDefault) {
        rec.usesStockDom = true;
        rec.pane = null;
        if (MC.activeId !== rec.id && !MC.activeId) MC.activeId = rec.id;
      }
    }
    setTimeout(pruneRestoredTabs, 2000);
    setTimeout(pruneRestoredTabs, 5000);

    Object.keys(MC.tabs).forEach(function (id) {
      if (id === "tab-default") return;
      if (!GBTabs.state.tabs.some(function (st) { return st.id === id; })) {
        var rec = MC.tabs[id];
        if (rec && rec.pane && rec.pane.parentElement) rec.pane.parentElement.removeChild(rec.pane);
        if (rec && rec.ws && rec.ws.readyState < WebSocket.CLOSING) { try { rec.ws.close(); } catch (e) { window.gbLogError ? gbLogError(e, "start") : console.error("start", e); } }
        delete MC.tabs[id];
        if (MC.activeId === id) MC.activeId = "tab-default";
      }
    });
    if (!restored) GBTabs.renderStrip();
    MC.installSendRouter();
  };

  var _origRestore = null;
  function hookServerMerge() {
    if (!window.GBTabs || !GBTabs.restore || GBTabs.restore.__mcHooked) return;
    _origRestore = GBTabs.restore;
    GBTabs.restore = function () {
      var r = _origRestore.apply(this, arguments);
      setTimeout(function () { if (window.GBMultiChat) MC.start(); }, 800);
      return r;
    };
    GBTabs.restore.__mcHooked = true;
  }
  hookServerMerge();

  MC.active = function () { return MC.activeId; };

  function installSendRouter() {
    if (window.sendMessage && !window.sendMessage.__mcRouted) {
      var stockSend = window.sendMessage;
      var routed = function (messageContent, extra) {
        var t = MC.activeId && MC.tabs[MC.activeId];
        if (!t || t.usesStockDom) return stockSend.apply(this, arguments);
        var input = MC.q("messageInput");
        var fileInput = MC.q("messageFile");
        var files = fileInput && fileInput.files
          ? Array.prototype.slice.call(fileInput.files)
          : [];
        var text = messageContent || (input ? input.value : "");
        if (input && !messageContent) {
          input.value = "";
          if (input.tagName === "TEXTAREA") input.style.height = "";
          if (window.GBChatDrafts && typeof window.GBChatDrafts.clear === "function") {
            window.GBChatDrafts.clear();
          }
          input.focus();
        }
        if ((!text || !text.trim()) && !files.length) return;
        MC.sendInTab(t.id, text, files, extra);
        if (fileInput) fileInput.value = "";
        var chip = MC.q("fileChip");
        if (chip) { chip.style.display = "none"; chip.textContent = ""; }
      };
      routed.__mcRouted = true;
      window.sendMessage = routed;
    }
  }

  window.addEventListener("gb-conversation-deleted", function (e) {
    var d = (e && e.detail) || {};
    var sid = d.sessionId;
    if (!sid) return;
    var defTab = (GBTabs && GBTabs.state && Array.isArray(GBTabs.state.tabs))
      ? GBTabs.state.tabs.find(function (t) { return t.id === "tab-default"; })
      : null;
    if (!defTab || String(defTab.sessionId || "") !== String(sid)) return;
    try {
      var msgs = document.getElementById("messages");
      if (msgs) msgs.innerHTML = "";
    } catch (err) { window.gbLogError ? gbLogError(err, "routed") : console.error("routed", err); }
    try {
      defTab.sessionId = null;
      if (window.ChatState) ChatState.currentSessionId = null;
      GBTabs.state.activeTabId = "tab-default";
      GBTabs.renderStrip && GBTabs.renderStrip();
    } catch (err) { window.gbLogError ? gbLogError(err, "routed") : console.error("routed", err); }
  });

  MC.ensureStockSurface = ensureStockSurface;
  MC.installSendRouter = installSendRouter;

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { MC.start(); });
  } else {
    MC.start();
  }
})();
