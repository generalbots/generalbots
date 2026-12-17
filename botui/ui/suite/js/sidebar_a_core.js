"use strict";


(function () {
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }
  var ROUTE_SEGMENTS = ["suite", "cloud", "login", "signup", "chat", "app", "ws", "ui", "api", "auth", "desktop", "sources", "integrations", "vault", "settings", "admin", "wizard", "browser", "terminal", "drive", "docs", "sheet", "slides", "paper", "notepad", "notes", "minutes", "tasks", "mail", "calendar", "meet", "research", "learn", "analytics", "dashboards", "monitoring", "governance", "people", "xrm", "tickets", "billing", "products", "video", "player", "canvas", "social", "project", "goals", "workspace", "designer", "vibe", "erp", "fraud", "attendant", "banking", "biometry", "brazil", "campaigns", "database", "email", "handoff", "hr", "itsm", "kyc", "lists", "o365", "plan", "plugins", "pos", "retail", "tax", "timeclock", "tools", "vision", "about", "assistant", "audit", "automations", "calculator", "clock", "editor", "jukebox", "memory", "photos", "recycle", "snapshot", "store", "timer", "weather", "widgets"];

  var FALLBACK_APPS = {
    chat: {
      id: "chat", title: "Chat", hxGet: "/suite/partials/chat.html",
      icon: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
    },
    browser: {
      id: "browser", title: "Browser", hxGet: "/suite/browser/browser.html?v=2",
      icon: '<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>',
    },
    terminal: {
      id: "terminal", title: "Terminal", hxGet: "/suite/terminal/terminal.html",
      icon: '<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>',
    },
    drive: {
      id: "drive", title: "Drive", hxGet: "/suite/drive/drive.html",
      icon: '<path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>',
    },
  };

  function findApp(id) {
    var registry = window.APPS_REGISTRY || [];
    for (var i = 0; i < registry.length; i++) {
      if (registry[i].id === id && registry[i].hxGet) return registry[i];
    }
    return FALLBACK_APPS[id];
  }

  function appIcon(app) {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' +
      (app.icon || "") + "</svg>";
  }

  function authToken() {
    if (window.getGBAccessToken) {
      var t = window.getGBAccessToken();
      if (t) return t;
    }
    try {
      return localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        localStorage.getItem("management_token") || "";
    } catch (e) {
      return "";
    }
  }

  function authHeaders() {
    var h = {};
    var token = authToken();
    if (token && token !== COOKIE_SESSION_TOKEN) h["Authorization"] = "Bearer " + token;
    return h;
  }

  function isKnownAppRoute(seg) {
    var registry = window.APPS_REGISTRY || [];
    for (var i = 0; i < registry.length; i++) {
      if (registry[i].id === seg) return true;
    }
    return !!FALLBACK_APPS[seg];
  }

  function botFromPath() {
    try {
      var seg = window.location.pathname.split("/").filter(Boolean)[0] || "";
      if (!seg || /\.(js|css|html|json|svg|png)$/.test(seg)) return "";
      if (ROUTE_SEGMENTS.indexOf(seg) !== -1) return "";
      if (isKnownAppRoute(seg)) return "";
      var serverBot = window.__INITIAL_BOT_NAME__ || "";
      if (serverBot && seg !== serverBot) return "";
      return seg;
    } catch (e) {
      return "";
    }
  }

  function storedBot() {
    try {
      var name = localStorage.getItem("gb_selected_bot") || "";
      if (name && (ROUTE_SEGMENTS.indexOf(name) !== -1 || isKnownAppRoute(name))) {
        localStorage.removeItem("gb_selected_bot");
        return "";
      }
      return name;
    } catch (e) {
      return "";
    }
  }

  function saveStoredBot(name) {
    try {
      if (name) localStorage.setItem("gb_selected_bot", name);
      else localStorage.removeItem("gb_selected_bot");
    } catch (e) { window.gbLogError ? gbLogError(e, "saveStoredBot") : console.error("saveStoredBot", e); }
  }

  function GBResolveActiveBot() {
    var pathBot = botFromPath();
    var active = pathBot || storedBot() || window.__INITIAL_BOT_NAME__ || "default";
    var registryReady = !!(window.APPS_REGISTRY && window.APPS_REGISTRY.length);
    if (pathBot && registryReady && pathBot !== storedBot()) saveStoredBot(pathBot);
    window.__SELECTED_BOT_NAME__ = active;
    return active;
  }
  window.GBResolveActiveBot = GBResolveActiveBot;

  function renderApps() {
    if (window.GBSidebarApps) {
      window.GBSidebarApps.render();
    }
  }

  function loadHistory() {
    if (window.GBSidebarConvos) window.GBSidebarConvos.loadHistory();
  }

  function highlightActive(sessionId) {
    if (window.GBSidebarConvos) {
      window.GBSidebarConvos.highlightActive(sessionId);
    }
  }

  function openConversation(sessionId) {
    if (window.GBSidebarConvos) {
      window.GBSidebarConvos.openConversation(sessionId);
    }
  }

  function focusChatWindow() {
    var wm = window.WindowManager;
    if (!wm || typeof wm.getWindow !== "function") return false;
    var win = wm.getWindow("chat");
    if (!win) return false;
    try {
      if (win.isMinimized && typeof wm.restoreWindow === "function") {
        wm.restoreWindow("chat");
      } else if (typeof wm.focus === "function") {
        wm.focus("chat");
      } else if (typeof wm.focusWindow === "function") {
        wm.focusWindow("chat");
      }
    } catch (e) {
      return false;
    }
    return true;
  }
  window.GBFocusChatWindow = focusChatWindow;

  function newConversation() {
    if (window.GBMultiChat && window.GBMultiChat.blocked) return;
    focusChatWindow();
    var chatMounted = !!document.getElementById("messageInput");
    if (chatMounted && window.GBMultiChat && typeof window.GBMultiChat.newChatTab === "function") {
      if (window.GBMultiChat.newChatTab()) {
        highlightActive("");
        return;
      }
    }
    try {
      sessionStorage.setItem("gb:new-conversation", "1");
    } catch (e) { window.gbLogError ? gbLogError(e, "newConversation") : console.error("newConversation", e); }
    window.location.reload();
  }

  function getActiveUsername() {
    try {
      var token = authToken();
      if (token) {
        var parts = token.split(".");
        if (parts.length === 3) {
          var payload = JSON.parse(atob(parts[1]));
          if (payload.username) return payload.username;
          if (payload.name) return payload.name;
          if (payload.sub) return payload.sub;
        }
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "getActiveUsername") : console.error("getActiveUsername", e); }
    return "User";
  }

  function openSettingsWindow() {
    var m2 = document.getElementById("user-menu");
    if (m2) m2.remove();
    if (window.openDeepLink) {
      window.openDeepLink("settings", {});
      return;
    }
    if (window.WindowManager) {
      window.WindowManager.open("settings", "Settings", "");
      fetch("/suite/settings/index.html")
        .then(function (r) { return r.text(); })
        .then(function (html) {
          if (window.WindowManager._injectBodyContent) {
            window.WindowManager._injectBodyContent("settings", html);
          }
        })
        .catch(function (fetchError) {
          window.gbLogError ? gbLogError(fetchError, "openSettingsWindow")
                              : console.error("if", fetchError);
        });
    }
  }

  function openSidebarUserMenu(displayName, email) {
    var m = document.getElementById("user-menu");
    if (m) { m.remove(); return; }

    var menu = document.createElement("div");
    menu.id = "user-menu";
    menu.style.cssText = "position:fixed;left:12px;bottom:52px;background:var(--surface,#1a1a24);border:1px solid var(--border,#333);border-radius:10px;padding:4px 0;min-width:190px;z-index:var(--z-blocker);box-shadow:0 4px 20px rgba(0,0,0,0.5)";

    var header = document.createElement("div");
    header.style.cssText = "padding:10px 14px;font-size:12px;color:var(--text-secondary,#888);border-bottom:1px solid var(--border,#333)";
    header.innerHTML = displayName + '<br><span style="font-size:11px;color:var(--id-muted,#666)">' + (email || "") + "</span>";
    menu.appendChild(header);

    var settingsBtn = document.createElement("div");
    settingsBtn.style.cssText = "padding:8px 14px;cursor:pointer;font-size:13px;color:var(--text);display:flex;align-items:center;gap:8px";
    settingsBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>' + t("sidebar-settings", "Settings");
    settingsBtn.addEventListener("click", openSettingsWindow);
    menu.appendChild(settingsBtn);

    var hasBilling = (window.APPS_REGISTRY || []).some(function (a) {
      return a && a.id === "billing";
    });
    if (hasBilling) {
      var billingBtn = document.createElement("div");
      billingBtn.style.cssText = "padding:8px 14px;cursor:pointer;font-size:13px;color:var(--text);display:flex;align-items:center;gap:8px";
      billingBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="20" height="14" rx="2"/><line x1="2" y1="10" x2="22" y2="10"/></svg>' + t("sidebar-billing", "Billing");
      billingBtn.addEventListener("click", function () {
        if (window.openDeepLink) window.openDeepLink("billing", {});
      });
      menu.appendChild(billingBtn);
    }

    var sep = document.createElement("div");
    sep.style.cssText = "border-top:1px solid var(--border,#333)";
    menu.appendChild(sep);

    var logoutBtn = document.createElement("div");
    logoutBtn.style.cssText = "padding:8px 14px;cursor:pointer;font-size:13px;color:#ef4444;display:flex;align-items:center;gap:8px";
    logoutBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/></svg>' + t("sidebar-logout", "Logout");
    logoutBtn.addEventListener("click", function () {
      var token = "";
      try {
        token = localStorage.getItem("gb-access-token") ||
          sessionStorage.getItem("gb-access-token") || "";
      } catch (e) { token = ""; }
      try { sessionStorage.setItem("gb-signed-out", "true"); } catch (e) { /* private mode */ }
      var options = { method: "POST", credentials: "same-origin" };
      if (token) options.headers = { Authorization: "Bearer " + token };

      function finish() {
        localStorage.removeItem("gb-access-token");
        sessionStorage.removeItem("gb-access-token");
        localStorage.removeItem("management_token");
        localStorage.removeItem("management_email");
        localStorage.removeItem("management_name");
        localStorage.removeItem("management_is_admin");
        localStorage.removeItem("gb_selected_bot");
        window.__GB_SESSION__ = null;
        window.__GB_COOKIE_SESSION__ = false;
        var keys = [];
        for (var i = 0; i < localStorage.length; i++) {
          var k = localStorage.key(i);
          if (k && k.indexOf("gb_chat_") === 0) keys.push(k);
        }
        keys.forEach(function (k) { localStorage.removeItem(k); });
        if (window.GBSecurity && window.GBSecurity.broadcastLogout) {
          window.GBSecurity.broadcastLogout();
        }
        var m3 = document.getElementById("user-menu");
        if (m3) m3.remove();
        window.location.href = window.GB_LOGIN_URL || "/login";
      }

      try {
        // The logout `Set-Cookie` is the only way to expire the HttpOnly
        // credential, so redirect only after the response (or a network error).
        fetch("/api/auth/logout", options)
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "openSidebarUserMenu")
                              : console.error("if", fetchError);
          })
          .then(finish);
      } catch (fetchError) {
        window.gbLogError ? gbLogError(fetchError, "openSidebarUserMenu")
                          : console.error("if", fetchError);
        finish();
      }
    });
    menu.appendChild(logoutBtn);

    document.body.appendChild(menu);
    setTimeout(function () {
      document.addEventListener("click", function closeMenu(ev) {
        if (ev.target.closest && ev.target.closest("#user-menu")) return;
        document.removeEventListener("click", closeMenu);
        var m2 = document.getElementById("user-menu");
        if (m2) m2.remove();
      }, { once: true });
    }, 10);
  }

  function avatarHtml(initial) {
    return '<span class="sidebar-user-avatar">' + initial + "</span>";
  }

  function publishUserProfile(user) {
    // #4126 — one identity snapshot for every chrome surface. The launcher
    // footer reads this instead of rendering a literal initial/label.
    window.GBUserProfile = user || null;
    try {
      window.dispatchEvent(new CustomEvent("gb:user-profile", { detail: { user: user || null } }));
    } catch (e) {
      window.gbLogError ? gbLogError(e, "publishUserProfile") : console.error("publishUserProfile", e);
    }
  }

  function renderUserSignedIn(user) {
    var host = document.getElementById("sidebarUser");
    var collapsedHost = document.getElementById("sidebarUserCollapsed");
    var displayName = (user && (user.display_name || user.first_name || user.username)) || getActiveUsername();
    var initial = displayName.charAt(0).toUpperCase();
    publishUserProfile(user);

    if (host) {
      host.innerHTML =
        avatarHtml(initial) +
        '<span class="sidebar-user-name"></span>' +
        '<span class="sidebar-user-chevron" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("chevronDown", 14) : "") + '</span>';
      host.querySelector(".sidebar-user-name").textContent = displayName;
      host.onclick = function (e) {
        e.stopPropagation();
        openSidebarUserMenu(displayName, user && user.email);
      };
    }
    if (collapsedHost) {
      collapsedHost.innerHTML = avatarHtml(initial);
      collapsedHost.title = displayName;
      collapsedHost.onclick = function (e) {
        e.stopPropagation();
        openSidebarUserMenu(displayName, user && user.email);
      };
    }
  }

  function renderUserSignedOut() {
    var host = document.getElementById("sidebarUser");
    var collapsedHost = document.getElementById("sidebarUserCollapsed");
    publishUserProfile(null);
    var goLogin = function () {
      window.location.href = (window.GB_LOGIN_URL || "/login") +
        "?redirect=" + encodeURIComponent(window.location.href);
    };
    if (host) {
      host.innerHTML =
        '<span class="sidebar-user-avatar sidebar-user-avatar-anon"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="14" height="14"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg></span>' +
        '<span class="sidebar-user-name">' + t("sidebar-sign-in", "Sign in") + '</span>';
      host.onclick = goLogin;
    }
    if (collapsedHost) {
      collapsedHost.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="18" height="18"><path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></svg>';
      collapsedHost.title = t("sidebar-sign-in", "Sign in");
      collapsedHost.onclick = goLogin;
    }
  }

  var identityCache = Object.create(null);

  /* #SSO — a cookie-only session (login domain, no localStorage token) has no
   * bearer string to key the cache by. The boot probe sets this sentinel so
   * `/api/auth/me` is fetched once with the HttpOnly cookie and the sidebar
   * shows the real identity instead of a stale "Sign in". */
  var COOKIE_SESSION_TOKEN = "__cookie-session__";

  function clearIdentityCache() {
    identityCache = Object.create(null);
  }

  function refreshUser() {
    var token = authToken();
    if (!token && window.__GB_COOKIE_SESSION__) token = COOKIE_SESSION_TOKEN;
    if (!token) { clearIdentityCache(); renderUserSignedOut(); return; }
    var pending = identityCache[token];
    if (!pending) {
      pending = fetch("/api/auth/me", { headers: authHeaders() })
        .then(function (resp) {
          if (!resp.ok) throw new Error("Not authenticated");
          return resp.json();
        })
        .then(function (user) {
          // #3572 — the desktop shell never loaded auth-service/02_users.js,
          // so no boot path called applyIdentity and an account switch on the
          // same profile kept the previous chat/draft/notification state.
          if (window.GBSessionIsolation &&
              typeof window.GBSessionIsolation.applyIdentity === "function") {
            window.GBSessionIsolation.applyIdentity(user);
          }
          return user;
        })
        .then(renderUserSignedIn)
        .catch(renderUserSignedOut);
      identityCache[token] = pending;
    }
    return pending;
  }
  window.updateLoginButton = refreshUser;

  /* The boot probe resolves after the first paint, so the first refreshUser()
   * may still see no cookie flag and render "Sign in". Re-render once the
   * authoritative `/api/auth` answer arrives (or after a logout clears it). */
  window.addEventListener("gb:session:ready", function () {
    clearIdentityCache();
    refreshUser();
  });

  window.__GBSidebarFns = {
    renderApps: renderApps,
    loadHistory: loadHistory,
    highlightActive: highlightActive,
    openConversation: openConversation,
    newConversation: newConversation,
    refreshUser: refreshUser
  };
})();
