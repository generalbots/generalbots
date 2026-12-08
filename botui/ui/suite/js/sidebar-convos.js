"use strict";


window.GBSidebarConvos = window.GBSidebarConvos || {};

(function (mod) {
  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var historyLoading = false;
  var historyPending = false;

  function authToken() {
    if (window.getGBAccessToken) {
      var tok = window.getGBAccessToken();
      if (tok) return tok;
    }
    try {
      return localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") ||
        localStorage.getItem("management_token") || "";
    } catch (e) {
      return "";
    }
  }

  function authHeaders() {
    var h = {};
    var token = authToken();
    if (token) h["Authorization"] = "Bearer " + token;
    return h;
  }

  function resolveBot() {
    if (window.GBResolveActiveBot) return window.GBResolveActiveBot();
    return "";
  }

  mod.timeAgo = function (iso) {
    var then = new Date(iso).getTime();
    if (!then) return "";
    var min = Math.floor(Math.max(0, Date.now() - then) / 60000);
    if (min < 1) return "now";
    if (min < 60) return min + "m";
    var hours = Math.floor(min / 60);
    if (hours < 24) return hours + "h";
    var days = Math.floor(hours / 24);
    if (days < 7) return days + "d";
    return gbFormatDate(new Date(iso));
  };

  function currentActiveSession() {
    if (window.ChatState && window.ChatState.currentSessionId) {
      return String(window.ChatState.currentSessionId);
    }
    return "";
  }

  function highlightActive(sessionId) {
    var list = document.getElementById("chatConversations");
    if (!list) return;
    list.querySelectorAll(".chat-sidebar-conv-item").forEach(function (el) {
      var match = el.getAttribute("data-session-id") === sessionId;
      el.classList.toggle("active", match);
      var open = el.querySelector(".chat-sidebar-conv-open");
      if (open) {
        if (match) open.setAttribute("aria-current", "true");
        else open.removeAttribute("aria-current");
      }
    });
  }

  mod.highlightActive = highlightActive;
  mod.authHeaders = authHeaders;
  mod.resolveBot = resolveBot;
  mod.currentActiveSession = currentActiveSession;

  var SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
    'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';
  var ICON_LOCK = SVG + ' width="13" height="13"><rect x="4" y="10" width="16" height="10" rx="2">' +
    '</rect><path d="M8 10V7a4 4 0 0 1 8 0v3"></path></svg>';
  var ICON_RENAME = SVG + ' width="14" height="14"><path d="M12 20h9"></path>' +
    '<path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"></path></svg>';
  var ICON_DELETE = SVG + ' width="14" height="14"><polyline points="3 6 5 6 21 6"></polyline>' +
    '<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"></path><path d="M10 11v6"></path>' +
    '<path d="M14 11v6"></path><path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"></path></svg>';

  function iconButton(cls, icon, label) {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = cls;
    btn.innerHTML = icon;
    btn.setAttribute("aria-label", label);
    btn.setAttribute("title", label);
    return btn;
  }

  function historyItem(session) {
    var item = document.createElement("div");
    item.className = "chat-sidebar-conv-item";
    item.setAttribute("data-session-id", session.session_id);
    if (session.updated_at) item.setAttribute("data-ts", session.updated_at);
    var info = document.createElement("button");
    info.type = "button";
    info.className = "chat-sidebar-conv-info chat-sidebar-conv-open";
    var name = document.createElement("span");
    name.className = "chat-sidebar-conv-name";
    name.textContent = session.title || "Conversation";
    info.appendChild(name);
    var time = document.createElement("span");
    time.className = "chat-sidebar-conv-time";
    time.textContent = mod.timeAgo(session.updated_at);
    item.appendChild(info);
    item.appendChild(time);
    item.appendChild(iconButton("chat-sidebar-conv-lock", ICON_LOCK,
      t("sidebar-conv-lock", "Lock conversation")));
    item.appendChild(iconButton("chat-sidebar-conv-rename", ICON_RENAME,
      t("sidebar-conv-rename", "Rename conversation")));
    item.appendChild(iconButton("chat-sidebar-conv-delete", ICON_DELETE,
      t("sidebar-conv-delete", "Delete conversation")));
    item.addEventListener("click", function () { mod.openConversation(session.session_id); });
    ["lock", "rename", "delete"].forEach(function (action) {
      item.querySelector(".chat-sidebar-conv-" + action).addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        if (action === "lock") mod.lockConversation(session.session_id, item);
        else if (action === "rename") mod.renameConversation(session.session_id, item);
        else mod.deleteConversation(session.session_id, item);
      });
    });
    return item;
  }

  mod.deleteConversation = function (sessionId, item) {
    if (!sessionId) return;
    if (!(window.GBModal||{confirm:confirm}).confirm("Delete this conversation and its workspace files?")) {
      return;
    }
    fetch("/api/chat/history/sessions/" + encodeURIComponent(sessionId), {
      method: "DELETE",
      headers: authHeaders(),
    })
      .then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        if (item && item.parentNode) item.parentNode.removeChild(item);
        // Drop it from the held window too, or the refresh below re-adds it.
        rows = rows.filter(function (s) { return s.session_id !== sessionId; });
        mod.loadHistory();
        window.dispatchEvent(new CustomEvent("gb-conversation-deleted",
          { detail: { sessionId: sessionId } }));
      })
      .catch(function (err) {
        (window.GBModal||{alert:alert}).alert("Could not delete conversation: " + err.message);
      });
  };

  mod.renameConversation = function (sessionId, item) {
    if (!sessionId) return;
    var nameEl = item && item.querySelector(".chat-sidebar-conv-name");
    var currentName = nameEl ? nameEl.textContent || "" : "";
    var next = (window.GBModal||{prompt:prompt}).prompt("Rename conversation:", currentName);
    if (next === null) return;
    next = String(next).trim();
    if (!next) return;
    fetch("/api/chat/history/sessions/" + encodeURIComponent(sessionId), {
      method: "PUT",
      headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
      body: JSON.stringify({ title: next }),
    })
      .then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        if (nameEl) nameEl.textContent = next;
        rows.forEach(function (s) { if (s.session_id === sessionId) s.title = next; });
        mod.loadHistory();
      })
      .catch(function (err) {
        (window.GBModal||{alert:alert}).alert("Could not rename conversation: " + err.message);
      });
  };

  function lockedToggleButton() {
    var lockedToggle = document.createElement("button");
    lockedToggle.type = "button";
    lockedToggle.className = "chat-sidebar-conv-locked-toggle";
    lockedToggle.innerHTML = ICON_LOCK +
      '<span>' + t("sidebar-locked-conversations", "Locked conversations") + '</span>';
    lockedToggle.addEventListener("click", function (e) {
      e.preventDefault();
      mod.showLocked();
    });
    return lockedToggle;
  }

  // #3295 — search and paging for the conversation list.
  //
  // GET /api/chat/history/sessions (`chat_history/sessions.rs:36-48`) reads
  // `limit` (clamped 1..200), `bot_name` and `locked` and nothing else: the
  // route has no title filter and no offset/cursor, and its answer carries no
  // `total`/`has_more`. It cannot filter or page for us, so the client half is
  // explicit instead of inventing parameters: a typed query filters the rows in
  // hand and widens the window once, to the documented 200 cap; "show more"
  // reveals the next 30 held rows and asks for a larger `limit` only when it
  // must, sized from the rows the server actually returned — never from a page
  // counter; the list stops at the cap and says so.
  // ROUTE names the two parameters the route would need. Set `search`/`offset`
  // to the names it gains and this same code filters and pages on the server.
  var ROUTE = { limit: "limit", bot: "bot_name", search: null, offset: null };
  mod.ROUTE = ROUTE;

  var PAGE = 30, CAP = 200;
  var rows = [], shown = 0, listed = 0, matched = 0;
  var exhausted = false, widenTried = false, widening = false;
  var moreFailed = false, moreBusy = false;
  var phase = "idle";                    // idle | loading | ready | error
  var retryWant = 0, retryMore = false, debounce = 0;

  function listEl() { return document.getElementById("chatConversations"); }
  function searchEl() { return document.getElementById("gbConvSearch"); }
  function query() {
    var input = searchEl();
    return input && input.value ? String(input.value).trim() : "";
  }
  function needle() { return query().toLowerCase(); }

  // Held rows can always be revealed; a request is bounded by the cap and by
  // what the server last returned — a short window is the end of the list.
  function hasMore() {
    if (phase !== "ready") return false;
    return shown < rows.length || (!exhausted && listed < CAP);
  }
  function nextLimit() {
    return ROUTE.offset ? PAGE : Math.min(CAP, listed + PAGE);
  }
  function emptyState(key, fallback, params) {
    var el = document.createElement("div");
    el.className = "chat-sidebar-history-empty";
    el.textContent = t(key, fallback, params);
    return el;
  }
  function setStatus(text) {
    var el = document.getElementById("gbConvStatus");
    if (!el) {
      var list = listEl();
      if (!list || !list.parentNode) return;
      el = document.createElement("div");
      el.id = "gbConvStatus";
      el.setAttribute("role", "status");
      el.setAttribute("aria-live", "polite");
      el.style.cssText = "position:absolute;width:1px;height:1px;overflow:hidden;" +
        "clip-path:inset(50%);white-space:nowrap";
      list.parentNode.insertBefore(el, list);
    }
    el.textContent = text || "";
  }

  function fetchSessions(limit, more) {
    var url = "/api/chat/history/sessions?" + ROUTE.limit + "=" + limit +
      "&" + ROUTE.bot + "=" + encodeURIComponent(resolveBot());
    if (ROUTE.offset && more && listed) url += "&" + ROUTE.offset + "=" + listed;
    if (ROUTE.search && needle()) url += "&" + ROUTE.search + "=" + encodeURIComponent(query());
    return fetch(url, { headers: authHeaders() })
      .then(function (r) {
        if (!r.ok) throw Object.assign(new Error("HTTP " + r.status), { status: r.status });
        return r.json();
      })
      .then(function (data) { return (data && data.sessions) || []; });
  }

  // Fresh window first (newest first), then the older rows already held: a
  // refresh never shrinks the list and never duplicates a session.
  function absorb(fresh) {
    var seen = {};
    fresh.forEach(function (s) { seen[s.session_id] = true; });
    rows = fresh.concat(rows.filter(function (s) { return !seen[s.session_id]; }));
  }

  function stateSpec() {
    if (phase === "loading" && !rows.length) {
      return { key: "sidebar-conv-loading", fallback: "Loading conversations…" };
    }
    if (phase === "error") {
      return { key: "sidebar-history-unavailable", fallback: "History unavailable", retry: true };
    }
    if (needle() && !matched) {
      if (widening) return { key: "sidebar-conv-loading", fallback: "Loading conversations…" };
      return { key: "sidebar-conv-no-matches", fallback: "No conversation matches “{query}”",
        params: { query: query() } };
    }
    if (phase === "ready" && !rows.length) {
      return { key: "sidebar-no-conversations", fallback: "No conversations yet" };
    }
    if (!needle() && rows.length && !hasMore() && !moreFailed && !widening) {
      return { key: "sidebar-conv-end", fallback: "End of conversation list" };
    }
    return null;
  }

  function renderState(list, spec) {
    var old = document.getElementById("gbConvState");
    if (old && old.parentNode) old.parentNode.removeChild(old);
    if (!spec) {
      setStatus(needle() ? t("sidebar-conv-status-matches",
        "{count} conversations match your search", { count: matched }) : "");
      return;
    }
    var row = emptyState(spec.key, spec.fallback, spec.params);
    row.id = "gbConvState";
    row.setAttribute("data-gb-conv-state", spec.key);
    if (spec.retry) {
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "chat-sidebar-conv-back";
      btn.textContent = t("action-retry", "Retry");
      btn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        retryFailed();
      });
      row.appendChild(btn);
    }
    list.appendChild(row);
    setStatus(t(spec.key, spec.fallback, spec.params));
  }

  function renderFooter(list) {
    var old = document.getElementById("gbConvMore");
    if (old && old.parentNode) old.parentNode.removeChild(old);
    if (needle() || !(hasMore() || moreFailed || moreBusy)) return;
    var row = document.createElement("div");
    row.id = "gbConvMore";
    if (moreFailed) {
      var line = emptyState("sidebar-conv-load-failed", "Could not load more conversations");
      line.id = "gbConvMoreError";
      row.appendChild(line);
    }
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chat-sidebar-conv-back";
    btn.textContent = moreBusy ? t("sidebar-conv-loading", "Loading conversations…")
      : moreFailed ? t("action-retry", "Retry")
        : t("sidebar-conv-show-more", "Show more conversations");
    if (moreBusy) btn.disabled = true;
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (moreFailed || moreBusy) retryFailed();
      else mod.loadMore();
    });
    row.appendChild(btn);
    list.appendChild(row);
  }

  function applyFilter() {
    var list = listEl();
    if (!list) return;
    var q = needle();
    matched = 0;
    list.querySelectorAll(".chat-sidebar-conv-item").forEach(function (item) {
      var name = item.querySelector(".chat-sidebar-conv-name");
      var hit = !q || ((name && name.textContent) || "").toLowerCase().indexOf(q) !== -1;
      item.style.display = hit ? "" : "none";
      if (hit) matched++;
    });
  }

  function paint() {
    var list = listEl();
    if (!list) return;
    var top = list.scrollTop;
    var sel = list.querySelector(".chat-sidebar-conv-item.active");
    // Keep the selected row when the chat has not published a session id yet.
    var active = currentActiveSession() || (sel && sel.getAttribute("data-session-id")) || "";
    var count = needle() ? rows.length : Math.min(shown, rows.length);
    list.innerHTML = "";
    for (var i = 0; i < count; i++) list.appendChild(historyItem(rows[i]));
    list.appendChild(lockedToggleButton());
    renderFooter(list);
    applyFilter();
    renderState(list, stateSpec());
    list.setAttribute("aria-busy", phase === "loading" || moreBusy ? "true" : "false");
    highlightActive(active);
    list.scrollTop = top;
    // `sidebar-history.js` empties and regroups the list a tick after a mutation.
    if (top > 0) setTimeout(function () { if (list.isConnected) list.scrollTop = top; }, 120);
  }

  function ensureChrome() {
    var list = listEl(), input = searchEl();
    if (input && !input.dataset.gbSearch) {
      input.dataset.gbSearch = "1";
      input.addEventListener("input", function () {
        clearTimeout(debounce);              // one search per pause, not per keystroke
        debounce = setTimeout(onSearch, 220);
      });
    }
    if (!list || list.dataset.gbPaging) return;
    list.dataset.gbPaging = "1";
    list.addEventListener("scroll", function () {
      var first = list.firstElementChild;     // the locked view starts with a back row
      if (first && first.classList.contains("chat-sidebar-conv-back")) return;
      if (list.scrollTop + list.clientHeight >= list.scrollHeight - 24) mod.loadMore();
    });
  }

  function onSearch() {
    if (ROUTE.search) {                       // the route learned to filter: ask it
      rows = []; shown = 0; listed = 0; exhausted = false; widenTried = false;
      mod.loadHistory();
      return;
    }
    if (!needle()) { widenTried = false; paint(); return; }
    paint();
    if (widenTried || widening || phase !== "ready" || exhausted || listed >= CAP) return;
    // No server-side filter: widen the window once so the filter can reach
    // conversations that sat past the first page.
    widenTried = true;
    widening = true;
    fetchSessions(CAP, false)
      .then(function (fresh) {
        widening = false;
        absorb(fresh);
        listed = CAP;
        exhausted = fresh.length < CAP;
        paint();
      })
      .catch(function () { widening = false; widenTried = false; paint(); });
  }

  function settleLoad() {
    moreBusy = false;
    historyLoading = false;
    if (historyPending) { historyPending = false; mod.loadHistory(); }
  }

  function loadPage(want, more) {
    moreBusy = true;
    moreFailed = false;
    if (more) paint();
    fetchSessions(want, more)
      .then(function (fresh) {
        absorb(fresh);
        listed = more && ROUTE.offset ? listed + fresh.length : want;
        exhausted = fresh.length < want || (!ROUTE.offset && want >= CAP);
        shown = more
          ? Math.min(rows.length, shown + (ROUTE.offset ? fresh.length : PAGE))
          : Math.min(rows.length, Math.max(PAGE, shown));
        phase = "ready";
        settleLoad();
        paint();
      })
      .catch(function (err) {
        retryWant = want;
        retryMore = more;
        settleLoad();
        if (err && err.status === 401) { renderSignInHint(); return; }
        if (more) moreFailed = true;          // every row stays; footer offers retry
        else phase = "error";
        paint();
      });
  }

  function retryFailed() {
    if (!retryWant) { mod.loadHistory(); return; }
    loadPage(retryWant, retryMore);           // the exact request that failed
  }

  mod.loadMore = function () {
    if (moreBusy || !hasMore()) return;
    if (shown < rows.length) {                // rows already held: no request
      shown = Math.min(rows.length, shown + PAGE);
      paint();
      return;
    }
    loadPage(nextLimit(), true);
  };

  function renderSignInHint() {
    var list = listEl();
    if (!list) return;
    list.innerHTML = "";
    var hint = document.createElement("div");
    hint.className = "chat-sidebar-signin-hint";
    hint.textContent = t("sidebar-sign-in-conversations", "Sign in to see your conversations");
    hint.addEventListener("click", function () {
      window.location.href = (window.GB_LOGIN_URL || "/login") +
        "?redirect=" + encodeURIComponent(window.location.href);
    });
    list.appendChild(hint);
  }

  mod.loadHistory = function () {
    if (historyLoading) { historyPending = true; return; }
    var list = listEl();
    if (!list) return;
    historyLoading = true;
    ensureChrome();
    // A refresh keeps the window the user paged to: rows stay, no jump to page 1.
    if (!rows.length) { phase = "loading"; paint(); }
    loadPage(Math.min(CAP, Math.max(PAGE, rows.length)), false);
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { setTimeout(ensureChrome, 0); });
  } else {
    setTimeout(ensureChrome, 0);
  }

  mod.openConversation = function (sessionId) {
    if (!sessionId) return;
    var wm = window.WindowManager;
    var hasChatWindow = !!(wm && typeof wm.getWindow === "function" && wm.getWindow("chat"));
    if (hasChatWindow) {
      var nameEl = document.querySelector(
        '.chat-sidebar-conv-item[data-session-id="' + sessionId + '"] .chat-sidebar-conv-name'
      );
      var label = nameEl && nameEl.textContent ? nameEl.textContent.trim() : "";
      window.dispatchEvent(new CustomEvent("gb-open-history-tab",
        { detail: { sessionId: sessionId, title: label || "Conversation" } }));
    } else if (window.openDeepLink) {
      window.openDeepLink("chat", { session: sessionId });
    }
    highlightActive(sessionId);
  };
})(window.GBSidebarConvos);
