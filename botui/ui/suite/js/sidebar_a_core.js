"use strict";

// GB Sidebar (v17) — Claude/zo.computer style navigation rail.
// Top: brand, bot selector combo (all bots of the current branch), principal
// app links (Chat, Browser, Terminal, Drive). Below: conversation history for
// the selected bot. Bottom: user profile menu (moved from the taskbar).

(function () {
  // Path segments that are suite routes/apps — never treated as bot names
  // when deriving the active bot from location.pathname.
  // #2095 — user-visible strings come from the catalogue; the authored English
  // text is the fallback when the active locale has no entry yet.
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }
  var ROUTE_SEGMENTS = ["suite", "cloud", "login", "signup", "chat", "app", "ws", "ui", "api", "auth", "desktop", "sources", "integrations", "settings", "admin", "wizard", "browser", "terminal", "drive", "docs", "sheet", "slides", "paper", "notepad", "notes", "minutes", "tasks", "mail", "calendar", "meet", "research", "learn", "analytics", "dashboards", "monitoring", "governance", "people", "crm", "tickets", "billing", "products", "video", "player", "canvas", "social", "project", "goals", "workspace", "designer", "vibe", "erp", "fraud", "attendant", "banking", "biometry", "brazil", "campaigns", "compliance", "database", "email", "handoff", "hr", "itsm", "kyc", "lists", "o365", "plan", "plugins", "pos", "retail", "sales", "tax", "templates", "templates-app", "timeclock", "tools", "vision", "about", "assistant", "audit", "automations", "calculator", "clock", "concierge", "editor", "jukebox", "memory", "photos", "recycle", "snapshot", "store", "timer", "weather", "widgets"];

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

  // ── Auth helpers (same slots as chat-init.js) ──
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

  // Kept local: uses the sidebar module's authToken() helper.
  function authHeaders() {
    var h = {};
    var token = authToken();
    if (token) h["Authorization"] = "Bearer " + token;
    return h;
  }

  // ── Active bot resolution ────────────────────────────────────────
  // Priority: explicit deep-link param > URL path /{bot} > stored
  // selection > server-injected default. The stored selection is kept in
  // sync so a reload of "/" reopens the last selected workspace bot.
  function isKnownAppRoute(seg) {
    var registry = window.APPS_REGISTRY || [];
    for (var i = 0; i < registry.length; i++) {
      if (registry[i].id === seg) return true;
    }
    // #2153 — the registry is assigned by 07_* modules on some shells; the
    // static fallback still knows the principal app ids at boot.
    return !!FALLBACK_APPS[seg];
  }

  function botFromPath() {
    try {
      var seg = window.location.pathname.split("/").filter(Boolean)[0] || "";
      if (!seg || /\.(js|css|html|json|svg|png)$/.test(seg)) return "";
      if (ROUTE_SEGMENTS.indexOf(seg) !== -1) return "";
      if (isKnownAppRoute(seg)) return "";
      // The server injects the bot it resolved for this URL (#2153). App
      // routes (/slides, /drive, /docs) inject the default bot, so a segment
      // that differs from it is an app route, not a bot name — this holds
      // even when the app registry has not finished loading.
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
      // A route segment can be persisted as a bot by an older build (for
      // example /wizard/index.html) or by a boot that resolved /slides before
      // the app registry was assigned (#2153). Never open a socket for it: the
      // server closes the upgrade and the chat stays on "Connecting…" forever.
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
    // Persist a path bot only once the app registry exists: before that an
    // app route (/slides) is indistinguishable from a bot and would be stored
    // as the selection for every other tab (#2153).
    var registryReady = !!(window.APPS_REGISTRY && window.APPS_REGISTRY.length);
    if (pathBot && registryReady && pathBot !== storedBot()) saveStoredBot(pathBot);
    window.__SELECTED_BOT_NAME__ = active;
    return active;
  }
  window.GBResolveActiveBot = GBResolveActiveBot;

  // ── Principal app links ──
  // Delegates to the unified apps panel (js/sidebar-apps.js): every
  // APPS_REGISTRY app in one grid with an ON/OFF switch and filter.
  function renderApps() {
    if (window.GBSidebarApps) {
      window.GBSidebarApps.render();
    }
  }

  // ── Conversations (delegated to js/sidebar-convos.js) ────────────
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

  // #1876 — bring the chat window to the front, restoring it when minimized.
  // The windows live in the desktop shell's WindowManager; outside it (standalone
  // chat page) the function is a no-op.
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
    // #2222 — mirror the capture-phase guard in multichat/06_events.js: do
    // not create a parallel tab until the chat surfaces are ready, otherwise
    // the stock surface is not parked and two conversations stack.
    if (window.GBMultiChat && window.GBMultiChat.blocked) return;
    // #1876 — a new conversation is a chat action: the chat window must be
    // restored when minimized and raised above the other windows first.
    focusChatWindow();
    // A new conversation is a new TAB in the same chat window. Mounting a
    // parallel tab costs no reload, keeps the strip visible, and the user can
    // switch back with one click. The reload is only the fallback for a chat
    // that is not mounted (no #messageInput — deeper app pages).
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

  // ── User profile block (moved from the taskbar tray) ─────────────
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
    // #1294 — the avatar/menu entry must open the USER settings, not the
    // org-settings page. Route through the unified Settings app (#1295):
    // RBAC hides admin sections, so non-admins get their profile page only.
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
    settingsBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>Settings';
    settingsBtn.addEventListener("click", openSettingsWindow);
    menu.appendChild(settingsBtn);

    // Billing lives here too (it used to come from the second, duplicate user
    // menu in sidebar-sections.js — see #1983). Only offered when the product
    // actually ships the app, so the item never does nothing.
    var hasBilling = (window.APPS_REGISTRY || []).some(function (a) {
      return a && a.id === "billing";
    });
    if (hasBilling) {
      var billingBtn = document.createElement("div");
      billingBtn.style.cssText = "padding:8px 14px;cursor:pointer;font-size:13px;color:var(--text);display:flex;align-items:center;gap:8px";
      billingBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="20" height="14" rx="2"/><line x1="2" y1="10" x2="22" y2="10"/></svg>Billing';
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
    logoutBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/></svg>Logout';
    logoutBtn.addEventListener("click", function () {
      sessionStorage.setItem("gb-signed-out", "true");
      fetch("/api/auth/logout", { method: "POST" }).finally(function () {
        localStorage.removeItem("gb-access-token");
        sessionStorage.removeItem("gb-access-token");
        localStorage.removeItem("management_token");
        localStorage.removeItem("management_email");
        localStorage.removeItem("management_name");
        localStorage.removeItem("management_is_admin");
        localStorage.removeItem("gb_selected_bot");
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
      })
        .catch(function (fetchError) {
          window.gbLogError ? gbLogError(fetchError, "openSidebarUserMenu")
                              : console.error("if", fetchError);
        });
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

  function renderUserSignedIn(user) {
    var host = document.getElementById("sidebarUser");
    var collapsedHost = document.getElementById("sidebarUserCollapsed");
    var displayName = (user && (user.display_name || user.first_name || user.username)) || getActiveUsername();
    var initial = displayName.charAt(0).toUpperCase();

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

  // #2968 — identity is session-scoped, but the desktop shell calls
  // updateLoginButton() after EVERY htmx:afterRequest. Without a guard this
  // re-issues GET /api/auth/me on every fragment swap (187 calls in a CRM/Mail
  // sweep) and trips IMP-07's 10 req/s auth rate limit. Single-flight per auth
  // token: the first caller in a session issues the one fetch, every later
  // caller reuses the in-flight promise and its terminal result.
  var identityCache = Object.create(null);

  function clearIdentityCache() {
    identityCache = Object.create(null);
  }

  function refreshUser() {
    var token = authToken();
    if (!token) { clearIdentityCache(); renderUserSignedOut(); return; }
    var pending = identityCache[token];
    if (!pending) {
      pending = fetch("/api/auth/me", { headers: authHeaders() })
        .then(function (resp) {
          if (!resp.ok) throw new Error("Not authenticated");
          return resp.json();
        })
        .then(renderUserSignedIn)
        .catch(renderUserSignedOut);
      identityCache[token] = pending;
    }
    return pending;
  }
  window.updateLoginButton = refreshUser;

  // Export internal hooks for split module (sidebar_b_events.js).
  window.__GBSidebarFns = {
    renderApps: renderApps,
    loadHistory: loadHistory,
    highlightActive: highlightActive,
    openConversation: openConversation,
    newConversation: newConversation,
    refreshUser: refreshUser
  };
})();
