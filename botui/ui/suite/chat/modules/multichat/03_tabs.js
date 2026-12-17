"use strict";


(function () {
  var MC = window.GBMultiChat;

  function ensureTab(id, title, sessionId) {
    var t = MC.tabs[id];
    if (t) return t;
    t = MC.tabs[id] = {
      id: id,
      title: title || "Chat",
      sessionId: sessionId || null,
      pane: null,
      ws: null,
      scrollback: [],
      streamingEl: null,
      streamingContent: "",
      unread: 0,
      needsHistoryReplay: false,
      switchers: new Set(),
      switcherDefinitions: [],
    };
    return t;
  }

  function ensurePane(t) {
    if (t.pane && t.pane.isConnected !== false && t.pane.parentElement) return t.pane;
    t.pane = MC.makePane();
    return t.pane;
  }

  function mountActive(t) {
    var wrap = MC.wrapper();
    if (!wrap) return;
    var mountedEl = MC.q("messages");
    var mountedPane = mountedEl ? mountedEl.closest(".chat-pane") : null;
    var mountedIsPane = !!(mountedPane && mountedPane.__mcPane);
    if (t.usesStockDom) {
      if (mountedIsPane) {
        var paneMsgs = mountedPane.querySelector(".chat-pane-messages");
        if (paneMsgs) paneMsgs.removeAttribute("id");
        var paneSugg = mountedPane.querySelector(".suggestions-container");
        if (paneSugg) paneSugg.removeAttribute("id");
        var paneSwitchers = mountedPane.querySelector(".switchers-container");
        if (paneSwitchers) paneSwitchers.removeAttribute("id");
        var paneSwitcherChips = mountedPane.querySelector(".switchers-chips");
        if (paneSwitcherChips) paneSwitcherChips.removeAttribute("id");
        mountedPane.parentElement && mountedPane.parentElement.removeChild(mountedPane);
        var owner = MC.tabs[mountedPane.__mcTabId];
        if (owner) owner.pane = mountedPane;
      }
      var duplicateMsgs = wrap.querySelectorAll("#messages");
      for (var dup = duplicateMsgs.length - 1; dup > 0; dup--) {
        duplicateMsgs[dup].remove();
      }
      var stockMsgs = wrap.querySelector("#messages") ||
        wrap.querySelector("[data-mc-stock][data-chat-messages]");
      var leftovers = wrap.querySelectorAll("[data-chat-messages]");
      for (var li = 0; li < leftovers.length; li++) {
        if (leftovers[li] !== stockMsgs &&
            !leftovers[li].classList.contains("chat-pane-messages") &&
            leftovers[li].id !== "messages") {
          leftovers[li].remove();
        }
      }
      if (!stockMsgs) {
        stockMsgs = document.createElement("section");
        stockMsgs.setAttribute("data-chat-messages", "stock");
        var footerHost = wrap.querySelector("footer");
        if (footerHost) wrap.insertBefore(stockMsgs, footerHost);
        else wrap.appendChild(stockMsgs);
      }
      stockMsgs.id = "messages";
      stockMsgs.setAttribute("role", "log");
      stockMsgs.setAttribute("aria-live", "polite");
      stockMsgs.setAttribute("data-chat-messages", "stock");
      stockMsgs.removeAttribute("data-mc-stock");
      stockMsgs.style.display = "";  
      if (!stockMsgs.childElementCount &&
          window.ChatState && ChatState.currentSessionId &&
          stockMsgs.dataset.loadedSession !== ChatState.currentSessionId &&
          typeof loadSessionHistory === "function") {
        stockMsgs.dataset.loadedSession = ChatState.currentSessionId;
        loadSessionHistory(ChatState.currentSessionId);
      }
      var stockSugg = wrap.querySelector("footer .suggestions-container[data-mc-stock]") ||
        wrap.querySelector("footer .suggestions-container:not([id])");
      if (stockSugg) {
        stockSugg.id = "suggestions";
        stockSugg.removeAttribute("data-mc-stock");
        stockSugg.style.display = "";
      }
      var stockSwitchers = wrap.querySelector("footer .switchers-container[data-mc-stock]") ||
        wrap.querySelector("footer .switchers-container");
      if (stockSwitchers) {
        stockSwitchers.id = "switchers";
        stockSwitchers.removeAttribute("data-mc-stock");
        var stockSwitcherChips = stockSwitchers.querySelector(".switchers-chips");
        if (stockSwitcherChips) stockSwitcherChips.id = "switcherChips";
        stockSwitchers.style.display =
          stockSwitcherChips && stockSwitcherChips.childElementCount ? "" : "none";
      }
      MC.activeId = t.id;
      return;
    }
    var oldPane = mountedPane;
    if (!oldPane && mountedEl) {
      mountedEl.removeAttribute("id");
      mountedEl.setAttribute("data-mc-stock", "1");
      mountedEl.style.display = "none";
      var oldFooterSugg = wrap.querySelector("footer .suggestions-container");
      if (oldFooterSugg) {
        oldFooterSugg.removeAttribute("id");
        oldFooterSugg.setAttribute("data-mc-stock", "1");
        oldFooterSugg.style.display = "none";
      }
      var oldFooterSwitchers = wrap.querySelector("footer .switchers-container");
      if (oldFooterSwitchers) {
        var oldFooterChips = oldFooterSwitchers.querySelector(".switchers-chips");
        if (oldFooterChips) oldFooterChips.removeAttribute("id");
        oldFooterSwitchers.removeAttribute("id");
        oldFooterSwitchers.setAttribute("data-mc-stock", "1");
        oldFooterSwitchers.style.display = "none";
      }
    } else if (oldPane && oldPane.__mcTabId !== t.id) {
      var prev = MC.tabs[oldPane.__mcTabId];
      var prevMsgs = oldPane.querySelector(".chat-pane-messages");
      if (prevMsgs) prevMsgs.removeAttribute("id");
      var prevSugg = oldPane.querySelector(".suggestions-container");
      if (prevSugg) prevSugg.removeAttribute("id");
      var prevSwitchers = oldPane.querySelector(".switchers-container");
      if (prevSwitchers) prevSwitchers.removeAttribute("id");
      var prevSwitcherChips = oldPane.querySelector(".switchers-chips");
      if (prevSwitcherChips) prevSwitcherChips.removeAttribute("id");
      oldPane.parentElement && oldPane.parentElement.removeChild(oldPane);
      if (prev) prev.pane = oldPane;
    }
    var pane = ensurePane(t);
    pane.__mcTabId = t.id;
    pane.__mcPane = true;
    pane.id = "mc-pane-holder";
    var msgs = pane.querySelector(".chat-pane-messages");
    if (msgs) msgs.id = "messages";
    var sugg = pane.querySelector(".suggestions-container");
    if (sugg) sugg.id = "suggestions";
    var paneSwitchers = pane.querySelector(".switchers-container");
    if (paneSwitchers) paneSwitchers.id = "switchers";
    var paneSwitcherChips = pane.querySelector(".switchers-chips");
    if (paneSwitcherChips) paneSwitcherChips.id = "switcherChips";
    var footer = wrap.querySelector("footer");
    if (footer) wrap.insertBefore(pane, footer);
    else wrap.appendChild(pane);
    pane.id = "";
    if (t.scrollback && t.scrollback.length) {
      var paneMsgsEl = pane.querySelector(".chat-pane-messages");
      if (paneMsgsEl && !paneMsgsEl.childElementCount) {
        t.scrollback.forEach(function (m) {
          MC.appendToContainer(pane, m.sender === "user" ? "user" : "bot", m.content);
        });
      }
    }
    if (t.switcherDefinitions && t.switcherDefinitions.length &&
        typeof renderSwitcherChips === "function") {
      renderSwitcherChips(t.id);
      if (paneSwitchers) paneSwitchers.style.display = "";
    }
    if (t.streamingContent && msgs) {
      if (!t.streamingEl || !t.streamingEl.nodeType || !t.streamingEl.parentNode) {
        var streamDiv = document.createElement("div");
        streamDiv.className = "message bot";
        streamDiv.innerHTML = '<div class="message-content bot-message"></div>';
        msgs.appendChild(streamDiv);
        t.streamingEl = streamDiv;
      }
      var streamBody = t.streamingEl.querySelector(".message-content");
      if (streamBody) streamBody.textContent = t.streamingContent;
      msgs.scrollTop = msgs.scrollHeight;
    }
    MC.activeId = t.id;
  }

  function defaultTabSession() {
    if (!window.GBTabs || !GBTabs.state || !Array.isArray(GBTabs.state.tabs)) return "";
    for (var i = 0; i < GBTabs.state.tabs.length; i++) {
      if (GBTabs.state.tabs[i].id === "tab-default") {
        return GBTabs.state.tabs[i].sessionId || "";
      }
    }
    return "";
  }

  function syncActiveSession(t) {
    if (!t || !window.ChatState) return;
    if (t.usesStockDom || t.id === "tab-default") {
      t.sessionId = t.sessionId || defaultTabSession() || ChatState.currentSessionId;
    }
    var prev = ChatState.currentSessionId || "";
    var sid = t.sessionId || "";
    ChatState.currentSessionId = sid;
    if (String(prev) !== String(sid)) {
      window.dispatchEvent(new CustomEvent("gb-chat-session-changed", {
        detail: { session_id: sid, tab_id: t.id, source: "tab" },
      }));
    }
  }

  function switchTo(id) {
    var t = MC.tabs[id];
    if (!t) return;
    mountActive(t);
    if (t.usesStockDom) {
    } else if (t.ws && t.ws.readyState === WebSocket.OPEN) {
    } else if (!t.ws || t.ws.readyState >= WebSocket.CLOSING) {
      MC.connectTab(t);
    }
    syncActiveSession(t);
    GBTabs.state.tabs.forEach(function (st) { if (st.id === t.id) st.sessionId = t.sessionId; });
    GBTabs.focusTab(id);
    MC.installSendRouter();
    MC.schedulePersist();
  }

  MC.ensureTab = ensureTab;
  MC.mountActive = mountActive;
  MC.switchTo = switchTo;
  MC.syncActiveSession = syncActiveSession;
})();
