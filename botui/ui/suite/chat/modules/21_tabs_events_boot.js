"use strict";

(function () {
  var E = window.GBTabs.events;
  var tabIdFromEvent = E.tabIdFromEvent;
  var closeTabGuarded = E.closeTabGuarded;
  var closeMenus = E.closeMenus;
  var onPointerDown = E.onPointerDown;
  var onClick = E.onClick;
  var onDblClick = E.onDblClick;
  var openPicker = E.openPicker;
  var openTabMenu = E.openTabMenu;
  var bindHistoryContextMenu = E.bindHistoryContextMenu;


  var gbChatReinitMap = Object.create(null);
  function reinitializeAfterDelete(sid) {
    if (typeof window.initChat !== "function") return;
    var key = String(sid || "__current__");
    var state = gbChatReinitMap[key];
    if (state && state.busy) {
      state.queued = true;
      return;
    }
    if (!state) {
      state = gbChatReinitMap[key] = { busy: false, queued: false, timer: null };
    }
    state.busy = true;
    state.queued = false;
    var release = function () {
      if (!state.busy) return;
      state.busy = false;
      if (state.timer) {
        clearTimeout(state.timer);
        state.timer = null;
      }
      if (state.queued) {
        state.queued = false;
        setTimeout(function () { reinitializeAfterDelete(sid); }, 0);
      }
    };
    window.addEventListener("gb-chat-session-changed", release, { once: true });
    state.timer = setTimeout(release, 15000);
    try {
      window.initChat();
    } catch (err) {
      release();
    }
  }

  function init() {
    window.addEventListener("gb-conversation-deleted", function (e) {
      var sid = e.detail && e.detail.sessionId;
      if (!sid) return;
      try {
        localStorage.removeItem("gb_chat_history_" + sid);
        var iso = window.GBSessionIsolation;
        Object.keys(localStorage).forEach(function (key) {
          if (key.indexOf("gb.chat.session.") !== 0) return;
          var raw = localStorage.getItem(key);
          var value = iso && typeof iso.chatSessionIdOf === "function"
            ? iso.chatSessionIdOf(raw)
            : raw;
          if (value === String(sid)) localStorage.removeItem(key);
        });
      } catch (err) {   }
      if (!window.GBTabs || !GBTabs.state || !Array.isArray(GBTabs.state.tabs)) return;
      GBTabs.state.tabs.slice().forEach(function (t) {
        if (String(t.sessionId || "") !== String(sid)) return;
        if (GBTabs.state.tabs.length <= 1) {
          t.sessionId = null;
          t.title = gbT("chat-chat", "Chat");
          t.kind = "chat";
          t.fresh = Date.now();
          try { delete GBTabs.unread[t.id]; } catch (err) {   }
          var rec = window.GBMultiChat && GBMultiChat.tabs && GBMultiChat.tabs[t.id];
          if (rec) {
            rec.sessionId = null;
            rec.title = gbT("chat-chat", "Chat");
            rec.scrollback = [];
            rec.needsHistoryReplay = false;
            var recMsgs = rec.pane && rec.pane.querySelector(".chat-pane-messages");
            if (recMsgs) recMsgs.innerHTML = "";
          }
          try { GBTabs.renderStrip(); } catch (err) {   }
          if (typeof GBTabs.schedulePersist === "function") GBTabs.schedulePersist();
        } else {
          try { GBTabs.closeTab(t.id); } catch (err) {   }
        }
      });
      if (window.ChatState && String(ChatState.currentSessionId || "") === String(sid)) {
        var box = document.getElementById("messages");
        if (box) box.innerHTML = "";
        ChatState.currentSessionId = "";
        try {
          window.dispatchEvent(new CustomEvent("gb-chat-session-deleted", { detail: { sessionId: sid } }));
        } catch (err) {   }
        reinitializeAfterDelete(sid);
      }
    });

    document.addEventListener("pointerdown", function (e) {
      if (!e.target.closest || !e.target.closest("#gbTabStrip")) return;
      onPointerDown(e);
    }, true);
    document.addEventListener("click", function (e) {
      if (!e.target.closest || !e.target.closest("#gbTabStrip")) return;
      onClick(e);
    });
    document.addEventListener("dblclick", function (e) {
      if (!e.target.closest || !e.target.closest("#gbTabStrip")) return;
      onDblClick(e);
    });
    document.addEventListener("contextmenu", function (e) {
      if (!e.target.closest || !e.target.closest("#gbTabStrip")) return;
      if (e.target.closest("#gbTabNew")) {
        e.preventDefault();
        openPicker(e);
        return;
      }
      var id = tabIdFromEvent(e);
      if (!id || e.target.closest(".gb-tab-close")) return;
      e.preventDefault();
      openTabMenu(e.clientX, e.clientY, id);
    });
    document.addEventListener("auxclick", function (e) {
      if (e.button !== 1) return;
      if (!e.target.closest || !e.target.closest("#gbTabStrip")) return;
      var id = tabIdFromEvent(e);
      if (id) { e.preventDefault(); closeTabGuarded(id); }
    });
    document.addEventListener("click", function (e) {
      if (e.target.closest && e.target.closest("#gbTabNew")) return;
      if (!e.target.closest(".gb-context-menu")) closeMenus();
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape") closeMenus();
    });
    bindHistoryContextMenu();
    bindKeyboardCycle();
    if (window.GBMultiChat) GBMultiChat.start();
  }

  function bindKeyboardCycle() {
    document.addEventListener("keydown", function (e) {
      if (!GBTabs.state.enabled || GBTabs.state.tabs.length < 2) return;
      if (e.ctrlKey && !e.altKey && !e.metaKey && e.key === "Tab") {
        e.preventDefault();
        var tabs = GBTabs.state.tabs;
        var idx = tabs.findIndex(function (t) { return t.id === GBTabs.state.activeTabId; });
        var next = e.shiftKey
          ? tabs[(idx - 1 + tabs.length) % tabs.length]
          : tabs[(idx + 1) % tabs.length];
        if (window.GBMultiChat && GBMultiChat.tabs[next.id]) GBMultiChat.switchTo(next.id);
        else GBTabs.focusTab(next.id);
      } else if (e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && (e.key === "w" || e.key === "W")) {
        var active = GBTabs.activeTab();
        if (active && !active.pinned && GBTabs.state.tabs.length > 1) {
          e.preventDefault();
          closeTabGuarded(active.id);
        }
      }
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
