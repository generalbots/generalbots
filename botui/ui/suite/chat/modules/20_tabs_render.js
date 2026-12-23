"use strict";

(function () {
  function disposeChatRecord(id) {
    var MC = window.GBMultiChat;
    var rec = MC && MC.tabs ? MC.tabs[id] : null;
    if (!rec) return;
    if (rec.ws) {
      try { rec.ws.close(); } catch (e) {   }
    }
    try { delete MC.tabs[id]; } catch (e) {   }
  }

  GBTabs.closeTab = function (id) {
    var tabs = GBTabs.state.tabs;
    if (tabs.length <= 1) return;
    var idx = -1;
    for (var i = 0; i < tabs.length; i++) {
      if (tabs[i].id === id) { idx = i; break; }
    }
    if (idx === -1) return;
    var sessionId = tabs[idx].sessionId;
    tabs.splice(idx, 1);
    if (sessionId && !tabs.some(function (tab) { return tab.sessionId === sessionId; })) {
      window.GBSidebarConvos?.forgetGrant?.(sessionId);
    }
    disposeChatRecord(id);
    delete GBTabs.unread[id];
    if (GBTabs.state.activeTabId === id) {
      var next = tabs[Math.min(idx, tabs.length - 1)];
      GBTabs.state.activeTabId = next.id;
      window.dispatchEvent(new CustomEvent("gb-tab-focused", { detail: { tab: next } }));
    }
    GBTabs.renderStrip();
    GBTabs.writeLocal(GBTabs.state.tabs);
    GBTabs.schedulePersist();
  };

  GBTabs.focusTab = function (id) {
    var tab = null;
    for (var i = 0; i < GBTabs.state.tabs.length; i++) {
      if (GBTabs.state.tabs[i].id === id) { tab = GBTabs.state.tabs[i]; break; }
    }
    if (!tab) return;
    GBTabs.state.activeTabId = id;
    delete GBTabs.unread[id];
    GBTabs.renderStrip();
    window.dispatchEvent(new CustomEvent("gb-tab-focused", { detail: { tab: tab } }));
  };

  GBTabs.renameTab = function (id, title) {
    var clean = String(title || "").trim();
    if (!clean) return;
    for (var i = 0; i < GBTabs.state.tabs.length; i++) {
      if (GBTabs.state.tabs[i].id === id) {
        GBTabs.state.tabs[i].title = clean.substring(0, 60);
        break;
      }
    }
    GBTabs.renderStrip();
    GBTabs.writeLocal(GBTabs.state.tabs);
    GBTabs.schedulePersist();
  };

  GBTabs.togglePin = function (id) {
    for (var i = 0; i < GBTabs.state.tabs.length; i++) {
      if (GBTabs.state.tabs[i].id === id) {
        GBTabs.state.tabs[i].pinned = !GBTabs.state.tabs[i].pinned;
        break;
      }
    }
    GBTabs.renderStrip();
    GBTabs.writeLocal(GBTabs.state.tabs);
    GBTabs.schedulePersist();
  };

  GBTabs.moveTab = function (fromIdx, toIdx) {
    var tabs = GBTabs.state.tabs;
    if (fromIdx === toIdx) return;
    if (fromIdx < 0 || fromIdx >= tabs.length) return;
    if (toIdx < 0 || toIdx >= tabs.length) return;
    var moved = tabs.splice(fromIdx, 1)[0];
    tabs.splice(toIdx, 0, moved);
    GBTabs.writeLocal(GBTabs.state.tabs);
    GBTabs.schedulePersist();
  };

  GBTabs.markUnread = function (id) {
    if (!id || id === GBTabs.state.activeTabId) return;
    GBTabs.unread[id] = true;
    GBTabs.renderStrip();
  };


  GBTabs.showOverflowMenu = function (button) {
    var existing = document.getElementById("gbTabOverflowMenu");
    if (existing) { existing.remove(); return; }
    var visible = GBTabs.visibleTabs();
    var hidden = GBTabs.state.tabs.filter(function (tab) {
      return visible.indexOf(tab) === -1;
    });
    if (!hidden.length) return;
    var menu = document.createElement("div");
    menu.id = "gbTabOverflowMenu";
    menu.className = "gb-tab-overflow-menu";
    menu.setAttribute("role", "menu");
    hidden.forEach(function (tab) {
      var item = document.createElement("button");
      item.type = "button";
      item.className = "gb-tab-overflow-item" +
        (tab.id === GBTabs.state.activeTabId ? " active" : "") +
        (GBTabs.unread[tab.id] ? " unread" : "");
      item.setAttribute("role", "menuitem");
      var glyph = tab.faviconGlyph ||
        (tab.title ? tab.title.charAt(0).toUpperCase() : "\u{1F4AC}");
      item.innerHTML = '<span class="gb-tab-overflow-glyph">' + escapeHtml(glyph) + "</span>" +
        '<span class="gb-tab-overflow-title">' + escapeHtml(tab.title) + "</span>";
      item.addEventListener("click", function () {
        menu.remove();
        GBTabs.focusTab(tab.id);
      });
      menu.appendChild(item);
    });
    document.body.appendChild(menu);
    var rect = button.getBoundingClientRect();
    var width = menu.offsetWidth || 240;
    menu.style.left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8)) + "px";
    menu.style.top = Math.min(rect.bottom + 6, window.innerHeight - menu.offsetHeight - 8) + "px";
    setTimeout(function () {
      document.addEventListener("click", function close(event) {
        if (!menu.contains(event.target)) {
          menu.remove();
          document.removeEventListener("click", close);
        }
      });
    }, 0);
  };

  var revision = 0;
  function owner() {
    return JSON.stringify([revision, GBTabs.currentScope(), window.GBSession?.credentialVersion?.(),
      window.GBSession?.auth?.user_id, window.__GB_SESSION__?.user_id]);
  }

  function signedIn() {
    return !!(window.GBSession?.isAuthenticated?.() || window.__GB_COOKIE_SESSION__ || GBTabs.token());
  }

  function requestTabs(options) {
    var url = "/api/user/workspace/tabs";
    var init = Object.assign({ credentials: "same-origin", mode: "same-origin",
      cache: "no-store", redirect: "error" }, options);
    return window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init);
  }

  function clearWorkspace() {
    revision++;
    clearTimeout(GBTabs._persistTimer);
    GBTabs._persistTimer = null;
    GBTabs.state.tabs = [];
    GBTabs.state.activeTabId = null;
    GBTabs.state.enabled = false;
    GBTabs.unread = {};
    window.__gbTabsChatRetried = false;
    document.getElementById("gbTabOverflowMenu")?.remove();
    GBTabs.renderStrip();
  }
  window.addEventListener("gb:auth:logout", clearWorkspace);
  window.addEventListener("gb:session:cleared", clearWorkspace);

  GBTabs.schedulePersist = function () {
    var active = owner();
    if (GBTabs._persistTimer) clearTimeout(GBTabs._persistTimer);
    GBTabs._persistTimer = setTimeout(function () {
      GBTabs._persistTimer = null;
      if (active === owner()) persistToServer(GBTabs.state.tabs);
    }, 800);
  };

  function persistToServer(tabs) {
    if (!signedIn()) return;
    requestTabs({
      method: "PUT",
      headers: GBTabs.authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ tabs: tabs }),
    }).catch(function () {   });
  }

  function recordUpdatedAt(rec) {
    return (rec && (rec.updated_at || rec.updatedAt)) || "";
  }

  var MAX_TABS = 10;

  function capTabs(tabs) {
    if (!Array.isArray(tabs) || tabs.length <= MAX_TABS) return tabs || [];
    var pinnedFirst = tabs.slice().sort(function (a, b) {
      return (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0);
    });
    var kept = pinnedFirst.slice(0, MAX_TABS);
    return tabs.filter(function (t) { return kept.indexOf(t) !== -1; });
  }

  GBTabs.restore = function () {
    var active = owner();
    var local = GBTabs.readLocal();
    if (local && Array.isArray(local.tabs)) {
      GBTabs.state.tabs = capTabs(local.tabs);
      if (GBTabs.state.tabs.length !== local.tabs.length) GBTabs.writeLocal(GBTabs.state.tabs);
    }
    if (!signedIn()) {
      maybeActivateFrom(local ? recordUpdatedAt(local) : "");
      return;
    }
    requestTabs({ headers: GBTabs.authHeaders() })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (server) {
        if (active !== owner()) return;
        var serverTabs = server && (server.tabs || server.items);
        if (!Array.isArray(serverTabs) || !serverTabs.length) {
          GBTabs.writeLocal(GBTabs.state.tabs);
          maybeActivateFrom(local ? recordUpdatedAt(local) : new Date().toISOString());
          return;
        }
        var localStamp = local ? recordUpdatedAt(local) : "";
        var serverStamp = recordUpdatedAt(server);
        var fresh = GBTabs.state.tabs.filter(function (tab) {
          return tab.fresh && Date.now() - tab.fresh < 300000;
        });
        if (localStamp && serverStamp && localStamp >= serverStamp) {
          GBTabs.state.tabs = capTabs(local.tabs);
          persistToServer(GBTabs.state.tabs);
        } else {
          GBTabs.state.tabs = capTabs(serverTabs);
        }
        fresh.forEach(function (tab) {
          if (!GBTabs.state.tabs.some(function (known) { return known.id === tab.id; })) {
            GBTabs.state.tabs.push(tab);
          }
        });
        if (GBTabs.state.activeTabId &&
            !GBTabs.state.tabs.some(function (tab) { return tab.id === GBTabs.state.activeTabId; })) {
          GBTabs.state.activeTabId = GBTabs.state.tabs[0] ? GBTabs.state.tabs[0].id : null;
        }
        GBTabs.renderStrip();
        GBTabs.writeLocal(GBTabs.state.tabs);
        maybeActivateFrom(serverStamp || localStamp);
      })
      .catch(function () {
        if (active !== owner()) return;
        maybeActivateFrom(local ? recordUpdatedAt(local) : "");
      });
  };

  function maybeActivateFrom(stamp) {
    var qs = new URLSearchParams(window.location.search);
    if (qs.get("tabs") === "1") {
      GBTabs.activate();
      return;
    }
    GBTabs.activate();
    if (stamp) GBTabs.writeLocal(GBTabs.state.tabs);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", GBTabs.restore);
  } else {
    GBTabs.restore();
  }
  document.addEventListener("gb-window-changed", function (e) {
    var d = (e && e.detail) || {};
    if (d.id !== "chat" || d.action !== "open") return;
    if (!document.getElementById("chatContentWrapper")) return;
    if (GBTabs.state.enabled) {
      GBTabs.renderStrip();
    } else if (!window.__gbTabsChatRetried) {
      window.__gbTabsChatRetried = true;
      GBTabs.restore();
    }
  });
})();
