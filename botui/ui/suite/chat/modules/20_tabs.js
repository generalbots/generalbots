"use strict";


window.GBTabs = {
  STORAGE_KEY: "gb.tabs.v1",
  state: { enabled: false, tabs: [], activeTabId: null },
  unread: {},
  _persistTimer: null,
};

function tabText(key, fallback) {
  if (window.i18n && typeof window.i18n.t === "function") {
    var value = window.i18n.t(key);
    return value === key ? fallback : value;
  }
  return fallback;
}

(function () {
  function token() {
    try {
      if (typeof window.getChatAccessToken === "function") {
        var ct = window.getChatAccessToken();
        if (ct) return ct;
      }
      if (window.GBSecurity && window.GBSecurity.getToken) {
        var st = window.GBSecurity.getToken();
        if (st) return st;
      }
      return "";
    } catch (e) {
      return "";
    }
  }

  function authHeaders(extra) {
    var h = extra || {};
    var t = token();
    if (t) h["Authorization"] = "Bearer " + t;
    return h;
  }

  GBTabs.token = token;
  GBTabs.authHeaders = authHeaders;

  GBTabs.newId = function () {
    return "tab-" + Date.now().toString(36) + "-" + Math.floor(Math.random() * 1e6).toString(36);
  };

  GBTabs.defaultTab = function () {
    var name =
      (window.ChatState && window.ChatState.currentBotName) ||
      window.__INITIAL_BOT_NAME__ || "Chat";
    return {
      id: "tab-default",
      kind: "chat",
      title: name.charAt(0).toUpperCase() + name.slice(1),
      pinned: true,
      faviconGlyph: "\u{1F4AC}",
    };
  };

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

  function readLocal() {
    try {
      var raw = localStorage.getItem(GBTabs.STORAGE_KEY);
      if (!raw) return null;
      var rec = JSON.parse(raw);
      if (!rec || !Array.isArray(rec.tabs) || !rec.tabs.length) return null;
      // Tabs carry conversation session ids and preserved panes: a record
      // written for another identity must not be restored there (#3572).
      var scope = currentScope();
      if (!scope) return null;
      if (rec.scope !== scope) {
        localStorage.removeItem(GBTabs.STORAGE_KEY);
        return null;
      }
      return rec;
    } catch (e) {
      return null;
    }
  }

  function writeLocal(tabs) {
    var scope = currentScope();
    if (!scope) return;
    try {
      localStorage.setItem(
        GBTabs.STORAGE_KEY,
        JSON.stringify({
          tabs: tabs,
          scope: scope,
          updated_at: new Date().toISOString(),
        })
      );
    } catch (e) {   }
  }

  GBTabs.currentScope = currentScope;
  GBTabs.readLocal = readLocal;
  GBTabs.writeLocal = writeLocal;

  GBTabs.isActive = function () {
    return GBTabs.state.enabled;
  };

  GBTabs.activeTab = function () {
    var tabs = GBTabs.state.tabs;
    for (var i = 0; i < tabs.length; i++) {
      if (tabs[i].id === GBTabs.state.activeTabId) return tabs[i];
    }
    return tabs.length ? tabs[0] : null;
  };

  GBTabs.activate = function () {
    if (GBTabs.state.enabled) return;
    GBTabs.state.enabled = true;
    if (!GBTabs.state.tabs.length) {
      GBTabs.state.tabs.push(GBTabs.defaultTab());
    }
    if (!GBTabs.activeTab()) {
      GBTabs.state.activeTabId = GBTabs.state.tabs[0].id;
    }
    GBTabs.renderStrip();
  };

  GBTabs.createTab = function (opts) {
    GBTabs.activate();
    var tab = {
      id: GBTabs.newId(),
      kind: opts.kind || "chat",
      title: opts.title || tabText("tab-new", "New tab"),
      pinned: !!opts.pinned,
    };
    if (opts.sessionId) tab.sessionId = opts.sessionId;
    if (opts.botId) tab.botId = opts.botId;
    if (opts.faviconGlyph) tab.faviconGlyph = opts.faviconGlyph;
    tab.fresh = Date.now();
    if (GBTabs.state.tabs.length >= 10) {
      var dropIdx = -1;
      for (var i = 0; i < GBTabs.state.tabs.length; i++) {
        if (!GBTabs.state.tabs[i].pinned) { dropIdx = i; break; }
      }
      if (dropIdx === -1) dropIdx = 1;  
      var dropped = GBTabs.state.tabs.splice(dropIdx, 1)[0];
      delete GBTabs.unread[dropped.id];
    }
    GBTabs.state.tabs.push(tab);
    GBTabs.focusTab(tab.id);
    writeLocal(GBTabs.state.tabs);
    GBTabs.schedulePersist();
    return tab;
  };

  function visibleTabs() {
    var tabs = GBTabs.state.tabs;
    var limit = window.innerWidth < 760 ? 3 : 5;
    if (tabs.length <= limit) return tabs.slice();
    var visible = tabs.slice(0, limit);
    var activeId = GBTabs.state.activeTabId;
    if (activeId && !visible.some(function (tab) { return tab.id === activeId; })) {
      var active = null;
      for (var i = 0; i < tabs.length; i++) {
        if (tabs[i].id === activeId) { active = tabs[i]; break; }
      }
      if (active) visible[limit - 1] = active;
    }
    return visible;
  }

  GBTabs.renderStrip = function () {
    var wrapper = document.getElementById("chatContentWrapper");
    if (!wrapper) return;
    var strip = document.getElementById("gbTabStrip");
    if (!GBTabs.state.enabled) {
      if (strip) strip.remove();
      return;
    }
    if (!strip) {
      strip = document.createElement("div");
      strip.id = "gbTabStrip";
      strip.className = "gb-tab-strip";
      strip.setAttribute("aria-label", tabText("tab-strip", "Conversations"));
      strip.addEventListener("keydown", function (event) {
        var tabEl = event.target.closest(".gb-tab");
        if (!tabEl) return;
        var id = tabEl.getAttribute("data-tab-id");
        var tabs = GBTabs.state.tabs;
        var index = tabs.findIndex(function (tab) { return tab.id === id; });
        if (index < 0) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          GBTabs.focusTab(id);
          return;
        }
        if (event.key === "Delete" && !tabs[index].pinned && tabs.length > 1) {
          event.preventDefault();
          GBTabs.closeTab(id);
          return;
        }
        if (event.key === "ArrowRight" || event.key === "ArrowLeft" || event.key === "Home" || event.key === "End") {
          event.preventDefault();
          var next;
          if (event.key === "Home") next = tabs[0];
          else if (event.key === "End") next = tabs[tabs.length - 1];
          else next = tabs[(index + (event.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length];
          GBTabs.focusTab(next.id);
          var again = strip.querySelector('.gb-tab[data-tab-id="' + next.id + '"]');
          if (again) again.focus();
        }
      });
      wrapper.insertBefore(strip, wrapper.firstChild);
    }
    var visible = visibleTabs();
    var html = '<div class="gb-tab-list" role="tablist" aria-label="' +
      escapeHtml(tabText("tab-strip", "Conversations")) + '">';
    visible.forEach(function (tab) {
      var idx = GBTabs.state.tabs.indexOf(tab);
      var glyph = tab.faviconGlyph ||
        (tab.title ? tab.title.charAt(0).toUpperCase() : "\u{1F4AC}");
      var cls = "gb-tab" + (tab.id === GBTabs.state.activeTabId ? " active" : "");
      if (tab.pinned) cls += " pinned";
      if (GBTabs.unread[tab.id]) cls += " unread";
      var selected = tab.id === GBTabs.state.activeTabId;
      html += '<div class="' + cls + '" role="tab" aria-selected="' + (selected ? "true" : "false") +
        '" tabindex="' + (selected ? "0" : "-1") + '" data-tab-id="' + tab.id + '" data-tab-idx="' + idx + '">' +
        '<span class="gb-tab-glyph">' + escapeHtml(glyph) + "</span>" +
        '<span class="gb-tab-title" title="' + escapeHtml(tab.title) + '">' +
        escapeHtml(tab.title) + "</span>" +
        '<span class="gb-tab-dot"></span>' +
        '<span class="gb-tab-pin">\u{1F4CC}</span>' +
        '<button type="button" class="gb-tab-close" title="' + escapeHtml(tabText("tab-close", "Close tab")) + '">\u00D7</button>' +
        "</div>";
    });
    html += "</div>";
    var hidden = GBTabs.state.tabs.length - visible.length;
    if (hidden > 0) {
      html += '<button type="button" class="gb-tab-overflow" id="gbTabOverflow" title="' +
        escapeHtml(tabText("tab-more", "More tabs")) + '" aria-haspopup="menu">' +
        '<span>\u2026</span><span class="gb-tab-overflow-count">+' + hidden + "</span></button>";
    }
    html += '<button type="button" class="gb-tab-new" id="gbTabNew" title="' + escapeHtml(tabText("tab-new", "New tab")) + '">+</button>';
    strip.innerHTML = html;
    var more = strip.querySelector("#gbTabOverflow");
    if (more) {
      more.addEventListener("click", function (event) {
        event.stopPropagation();
        GBTabs.showOverflowMenu(more);
      });
    }
  };

  function attach(ws) {
    if (!ws || ws.__gbTabsHooked) return;
    ws.__gbTabsHooked = true;
    var origSend = ws.send.bind(ws);
    ws.send = function (data) {
      try {
        if (GBTabs.state.enabled && typeof data === "string") {
          var obj = JSON.parse(data);
          var tab = GBTabs.activeTab();
          if (obj && typeof obj === "object" && !obj.tabId && tab && tab.sessionId) {
            obj.session_id = tab.sessionId;
            obj.tabId = tab.id;
            data = JSON.stringify(obj);
          }
        }
      } catch (e) {   }
      return origSend(data);
    };
    ws.addEventListener("message", function (event) {
      var data;
      try { data = JSON.parse(event.data); } catch (e) { return; }
      try {
        document.dispatchEvent(new CustomEvent("gb-ws-frame", { detail: data }));
      } catch (e) {   }
      if (data && data.tabId && GBTabs.state.enabled &&
          data.tabId !== GBTabs.state.activeTabId) {
        GBTabs.markUnread(data.tabId);
      }
    });
  }

  (function installSocketHooks() {
    if (!window.ChatState) return;
    var current = window.ChatState.ws;
    try {
      Object.defineProperty(window.ChatState, "ws", {
        configurable: true,
        get: function () { return current; },
        set: function (v) { current = v; attach(v); },
      });
    } catch (e) {
      current = window.ChatState.ws;
    }
  })();

  GBTabs.visibleTabs = visibleTabs;
})();
