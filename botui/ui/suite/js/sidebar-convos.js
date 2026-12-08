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
      var t = window.getGBAccessToken();
      if (t) return t;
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

  var ICON_LOCK = '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" ' +
    'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<rect x="4" y="10" width="16" height="10" rx="2"></rect><path d="M8 10V7a4 4 0 0 1 8 0v3">' +
    '</path></svg>';
  var ICON_RENAME = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" ' +
    'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<path d="M12 20h9"></path><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z">' +
    '</path></svg>';
  var ICON_DELETE = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" ' +
    'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<polyline points="3 6 5 6 21 6"></polyline>' +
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
    item.querySelector(".chat-sidebar-conv-lock").addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      mod.lockConversation(session.session_id, item);
    });
    item.querySelector(".chat-sidebar-conv-rename").addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      mod.renameConversation(session.session_id, item);
    });
    item.querySelector(".chat-sidebar-conv-delete").addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      mod.deleteConversation(session.session_id, item);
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

  // #3295 — conversation list search and paging.
  // `chat_history/sessions.rs:36-48` reads only `limit` (clamped 1..200),
  // `bot_name` and `locked`: no `offset`, no title filter. A page is the same
  // newest-first listing asked for with a bigger `limit`; rows are kept and
  // revealed PAGE at a time, and the search filters them in the browser. The
  // search field itself is built by `sidebar-history.js` (same page); we bind
  // to it and own the live status + the paging.
  var PAGE = 30, CAP = 200;
  var rows = [], shown = 0, listed = 0;
  var moreBusy = false, moreFailed = false, deepSearch = false;

  function listEl() { return document.getElementById("chatConversations"); }
  function hasMore() { return listed < CAP && rows.length >= listed; }
  function query() {
    var i = document.getElementById("gbConvSearch");
    return i && i.value ? i.value.trim().toLowerCase() : "";
  }
  function emptyState(key, fallback) {
    var el = document.createElement("div");
    el.className = "chat-sidebar-history-empty";
    el.textContent = t(key, fallback);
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

  function fetchSessions(limit) {
    var url = "/api/chat/history/sessions?limit=" + limit +
      "&bot_name=" + encodeURIComponent(resolveBot());
    return fetch(url, { headers: authHeaders() })
      .then(function (r) {
        if (!r.ok) throw Object.assign(new Error("HTTP " + r.status), { status: r.status });
        return r.json();
      })
      .then(function (data) { return (data && data.sessions) || []; });
  }

  // Fresh page first (newest first), then the older rows already held: a
  // refresh never shrinks the list and never duplicates a session.
  function absorb(fresh) {
    var seen = {};
    fresh.forEach(function (s) { seen[s.session_id] = true; });
    rows = fresh.concat(rows.filter(function (s) { return !seen[s.session_id]; }));
  }

  function ensureChrome() {
    var list = listEl();
    if (!list || !list.parentNode) return;
    var input = document.getElementById("gbConvSearch"), timer = 0;
    if (!input) return;
    if (!input.dataset.gbPaging) {
      input.dataset.gbPaging = "1";
      input.addEventListener("input", function () {
        clearTimeout(timer);                     // a deep search fetches 200 rows
        timer = setTimeout(onSearch, 220);
      });
    }
    if (list.dataset.gbPaging) return;
    list.dataset.gbPaging = "1";
    list.addEventListener("scroll", function () {
      var first = list.firstElementChild;        // the locked view starts with a back row
      if (first && first.classList.contains("chat-sidebar-conv-back")) return;
      if (list.scrollTop + list.clientHeight >= list.scrollHeight - 24) mod.loadMore();
    });
  }

  function applyFilter() {
    var list = listEl();
    if (!list) return;
    var q = query(), visible = 0;
    list.querySelectorAll(".chat-sidebar-conv-item").forEach(function (item) {
      var name = item.querySelector(".chat-sidebar-conv-name");
      var match = !q || ((name && name.textContent) || "").toLowerCase().indexOf(q) !== -1;
      item.style.display = match ? "" : "none";
      if (match) visible++;
    });
    var more = document.getElementById("gbConvMore");
    if (more) more.style.display = q ? "none" : "";
    if (!q) { setStatus(""); return; }
    setStatus(t("sidebar-conv-status-matches", "{count} conversations match your search",
      { count: visible }));
  }

  function renderFooter(list) {
    var old = document.getElementById("gbConvMore");
    if (old && old.parentNode) old.parentNode.removeChild(old);
    if (!hasMore() && !moreFailed) return;
    var row = document.createElement("div"), btn = document.createElement("button");
    row.id = "gbConvMore";
    btn.type = "button";
    btn.className = "chat-sidebar-conv-back";
    btn.textContent = moreFailed ? t("action-retry", "Retry")
      : t("sidebar-conv-show-more", "Show more conversations");
    btn.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      mod.loadMore();
    });
    if (moreFailed) row.appendChild(emptyState("sidebar-conv-load-failed", "Could not load more"));
    row.appendChild(btn);
    var lock = list.querySelector(".chat-sidebar-conv-locked-toggle");
    if (lock) list.insertBefore(row, lock); else list.appendChild(row);
  }

  function renderRows(from) {
    var list = listEl();
    if (!list) return;
    var top = list.scrollTop, lock = list.querySelector(".chat-sidebar-conv-locked-toggle");
    // Keep the selected row when the chat has not published a session id yet.
    var active = currentActiveSession();
    var sel = list.querySelector(".chat-sidebar-conv-item.active");
    if (!active && sel) active = sel.getAttribute("data-session-id") || "";
    if (!from) {
      list.innerHTML = "";
      if (!rows.length) list.appendChild(emptyState("sidebar-no-conversations", "No conversations yet"));
      lock = lockedToggleButton();
      list.appendChild(lock);
    }
    for (var i = from, end = Math.min(shown, rows.length); i < end; i++) {
      list.insertBefore(historyItem(rows[i]), lock);
    }
    renderFooter(list);
    highlightActive(active);
    list.scrollTop = top;
    // `sidebar-history.js` empties and regroups the list a tick after a mutation.
    if (top > 0) setTimeout(function () { if (list.isConnected) list.scrollTop = top; }, 120);
    applyFilter();
  }

  function onSearch() {
    if (!query() || deepSearch || !hasMore()) { applyFilter(); return; }
    // No server-side search: widen the fetched window once so the filter can
    // reach conversations that sat past the first page.
    deepSearch = true;
    fetchSessions(CAP)
      .then(function (fresh) {
        absorb(fresh); listed = CAP; moreFailed = false;
        shown = Math.min(rows.length, CAP);
        renderRows(0);
      })
      .catch(function () { deepSearch = false; applyFilter(); });
  }

  mod.loadMore = function () {
    if (moreBusy) return;
    var list = listEl();
    if (!list) return;
    var reveal = Math.min(rows.length, shown + PAGE);
    if (reveal > shown) {                        // rows already fetched: no request
      moreFailed = false;
      var cached = shown;
      shown = reveal;
      renderRows(cached);
      return;
    }
    if (!hasMore()) return;
    moreBusy = true;
    var want = Math.min(CAP, Math.max(shown + PAGE, listed + PAGE));
    fetchSessions(want)
      .then(function (fresh) {
        absorb(fresh); listed = want; moreFailed = false;
        var from = shown;
        shown = Math.min(rows.length, shown + PAGE);
        renderRows(from);
      })
      .catch(function (err) {
        if (err && err.status === 401) { renderSignInHint(); return; }
        moreFailed = true;                       // every row stays; footer offers retry
        renderFooter(list);
      })
      .finally(function () { moreBusy = false; });
  };

  function renderSignInHint() {
    var list = document.getElementById("chatConversations");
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
    var want = Math.min(CAP, Math.max(PAGE, shown));
    fetchSessions(want)
      .then(function (fresh) {
        absorb(fresh); listed = want; moreFailed = false;
        shown = Math.min(rows.length, Math.max(shown, PAGE));
        renderRows(0);
      })
      .catch(function (err) {
        if (err && err.status === 401) { renderSignInHint(); return; }
        if (!list.children.length) {
          list.appendChild(emptyState("sidebar-history-unavailable", "History unavailable"));
        }
      })
      .finally(function () {
        historyLoading = false;
        if (historyPending) { historyPending = false; mod.loadHistory(); }
      });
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
