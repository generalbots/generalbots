"use strict";


window.GBSidebarConvos = window.GBSidebarConvos || {};

(function (mod) {
  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var historyLoading = false;
  var historyPending = false;

  function authHeaders() {
    var token = window.getGBAccessToken ? window.getGBAccessToken() : "";
    if (!token) {
      try {
        token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") ||
          localStorage.getItem("management_token") || "";
      } catch (e) {
        token = "";
      }
    }
    return token ? { Authorization: "Bearer " + token } : {};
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
    if (min < 1440) return Math.floor(min / 60) + "h";
    var days = Math.floor(min / 1440);
    return days < 7 ? days + "d" : gbFormatDate(new Date(iso));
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
      if (!open) return;
      if (match) open.setAttribute("aria-current", "true");
      else open.removeAttribute("aria-current");
    });
  }

  mod.highlightActive = highlightActive;
  mod.authHeaders = authHeaders;
  mod.resolveBot = resolveBot;
  mod.currentActiveSession = currentActiveSession;

  // The row builder lives with the rest of the list markup (sidebar-history.js,
  // which already owns the shared action row) so both modules stay inside the
  // 450-line budget; it calls back into this module through the click actions.
  function historyItem(session) {
    var host = window.GBSidebarHistory;
    if (!host || !host.item) return null;
    return host.item(session);
  }

  mod.deleteConversation = async function (sessionId, item) {
    if (!sessionId) return;
    if (!await (window.GBModal||{confirm:confirm}).confirm("Delete this conversation and its workspace files?")) {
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

  mod.renameConversation = async function (sessionId, item) {
    if (!sessionId) return;
    var nameEl = item && item.querySelector(".chat-sidebar-conv-name");
    var next = await (window.GBModal||{prompt:prompt}).prompt("Rename conversation:",
      nameEl ? nameEl.textContent || "" : "");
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

  // The locked-conversations row is list markup too (sidebar-history.js owns
  // the list chrome); it calls back into this module for `showLocked()`.
  function lockedToggleButton() {
    var host = window.GBSidebarHistory;
    if (!host || !host.lockedToggle) return null;
    return host.lockedToggle();
  }

  // Server evidence: chat_history/sessions.rs:36-48 reads only `limit` (1..200,
  // default 50), `bot_name` and `locked=1`, then sorts the whole list
  // (line 100) and returns the first `limit` rows — no text filter, no cursor.
  // Null is the contract here, and the harness asserts it against the handler.
  // Fill either name in when the server learns it; the wiring below sends it.
  var ROUTE = { limit: "limit", bot: "bot_name", search: null, offset: null };
  mod.ROUTE = ROUTE;

  var PAGE = 30, CAP = 200;
  var rows = [], shown = 0, listed = 0, matched = 0;
  var exhausted = false, widenTried = false, widening = false;
  var moreFailed = false, moreBusy = false;
  var phase = "idle", retryWant = 0, retryMore = false, debounce = 0;

  function listEl() { return document.getElementById("chatConversations"); }
  function query() {
    var input = document.getElementById("gbConvSearch");
    return input && input.value ? String(input.value).trim() : "";
  }
  function needle() { return query().toLowerCase(); }
  // The one place a list state is written: the live region below the list.
  // `key` is the catalog key behind the text, kept on the element so a test
  // (and a translator) can tell which state is showing.
  function setStatus(text, key) {
    var el = document.getElementById("gbConvStatus");
    if (!el) return;
    el.textContent = text || "";
    // An empty state line must not leave its padded box behind.
    el.hidden = !text;
    if (key) el.setAttribute("data-gb-conv-state", key);
    else el.removeAttribute("data-gb-conv-state");
  }
  // Held rows can always be revealed; a request is bounded by the cap and by
  // what the server last returned — a short window is the end of the list.
  function hasMore() {
    return phase === "ready" && (shown < rows.length || (!exhausted && listed < CAP));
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

  var LOADING = { key: "sidebar-conv-loading", fallback: "Loading conversations…" };

  function stateSpec() {
    if (phase === "loading" && !rows.length) return LOADING;
    if (phase === "error") {
      return { key: "sidebar-history-unavailable", fallback: "History unavailable", retry: true };
    }
    // A search owns the line: it reports the match count, and the end of the
    // unfiltered list is not news while the user is looking for something.
    if (needle()) {
      if (widening) return LOADING;
      if (!matched) {
        return { key: "sidebar-conv-no-matches",
          fallback: "No conversation matches “{query}”", params: { query: query() } };
      }
      return matched === 1
        ? { key: "sidebar-conv-status-match",
          fallback: "{count} conversation matches your search", params: { count: matched } }
        : { key: "sidebar-conv-status-matches",
          fallback: "{count} conversations match your search", params: { count: matched } };
    }
    if (phase === "ready" && !rows.length) {
      return { key: "sidebar-no-conversations", fallback: "No conversations yet" };
    }
    if (rows.length && !hasMore() && !moreFailed) {
      return { key: "sidebar-conv-end", fallback: "End of conversation list" };
    }
    return null;
  }

  function actionRow(list, id, text, label, run, disabled) {
    var host = window.GBSidebarHistory;
    if (!host || !host.actionRow) return null;   // history script not loaded yet
    return host.actionRow(list, id, text, label, run || retryFailed, disabled);
  }

  function retryFailed() {
    if (retryWant) loadPage(retryWant, retryMore);   // the exact request that failed
    else mod.loadHistory();
  }

  function renderFooter(list) {
    var old = document.getElementById("gbConvMore");
    if (old && old.parentNode) old.parentNode.removeChild(old);
    if (needle() || !(hasMore() || moreFailed || moreBusy)) return;
    var label = moreBusy ? t("sidebar-conv-loading", "Loading conversations…")
      : moreFailed ? t("action-retry", "Retry")
        : t("sidebar-conv-show-more", "Show more conversations");
    actionRow(list, "gbConvMore", moreFailed
      ? t("sidebar-conv-load-failed", "Could not load more conversations") : "", label,
    function () { if (moreFailed) retryFailed(); else mod.loadMore(); }, moreBusy);
  }

  function applyFilter() {
    var list = listEl(), q = needle();
    matched = 0;
    if (!list) return;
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
    for (var i = 0; i < count; i++) {
      var row = historyItem(rows[i]);
      if (row) list.appendChild(row);
    }
    var toggler = lockedToggleButton();
    if (toggler) list.appendChild(toggler);
    renderFooter(list);
    applyFilter();
    var spec = stateSpec();
    // The sentence goes in the status line below the list; an action row would
    // print it a second time (and, inside the scroller, half of it is clipped).
    // Only the error state needs something inside the list: its retry button.
    if (spec && spec.retry) actionRow(list, "gbConvState", "", t("action-retry", "Retry"));
    setStatus(spec ? t(spec.key, spec.fallback, spec.params) : "", spec ? spec.key : "");
    list.setAttribute("aria-busy", phase === "loading" || moreBusy ? "true" : "false");
    highlightActive(active);
    list.scrollTop = top;
    if (top > 0) setTimeout(function () { if (list.isConnected) list.scrollTop = top; }, 120);
    // Repainting replaces the list's children, which drops the date headings
    // the history module decorates the rows with; ask it to group again.
    if (window.GBSidebarHistory && window.GBSidebarHistory.resetForBot) {
      window.GBSidebarHistory.resetForBot();
    }
  }

  // The live status region the paging module writes its one-line state into.
  // It is a sibling of the list, not a child: `paint()` replaces the list's
  // innerHTML on every page, which would delete a child region mid-update.
  function ensureStatus() {
    if (document.getElementById("gbConvStatus")) return;
    var list = listEl();
    if (!list || !list.parentNode) return;
    var status = document.createElement("div");
    status.id = "gbConvStatus";
    status.className = "chat-sidebar-history-empty chat-sidebar-conv-status";
    status.hidden = true;
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    list.parentNode.insertBefore(status, list.nextSibling);
  }

  function ensureChrome() {
    var list = listEl(), input = document.getElementById("gbConvSearch");
    ensureStatus();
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

  window.addEventListener("gb-sidebar-search-ready", ensureChrome);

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

  function loadPage(want, more) {
    moreBusy = true;
    moreFailed = false;
    if (more) paint();
    function settle() {
      moreBusy = false;
      historyLoading = false;
      if (historyPending) { historyPending = false; mod.loadHistory(); }
    }
    fetchSessions(want, more)
      .then(function (fresh) {
        absorb(fresh);
        listed = more && ROUTE.offset ? listed + fresh.length : want;
        exhausted = fresh.length < want || (!ROUTE.offset && want >= CAP);
        shown = more
          ? Math.min(rows.length, shown + (ROUTE.offset ? fresh.length : PAGE))
          : Math.min(rows.length, Math.max(PAGE, shown));
        phase = "ready";
        settle();
        paint();
      })
      .catch(function (err) {
        retryWant = want;
        retryMore = more;
        settle();
        if (err && err.status === 401) { signedOut(); return; }
        if (more) moreFailed = true;          // every row stays; footer offers retry
        else phase = "error";
        paint();
      });
  }

  mod.loadMore = function () {
    if (moreBusy || !hasMore()) return;
    if (shown < rows.length) {                // rows already held: no request
      shown = Math.min(rows.length, shown + PAGE);
      paint();
      return;
    }
    // No cursor to send: the next window is the one the server just filled,
    // plus a page, capped at the documented limit maximum.
    loadPage(ROUTE.offset ? PAGE : Math.min(CAP, listed + PAGE), true);
  };

  // 401: nothing is loading any more and there is nothing to page — the list
  // keeps one actionable sign-in row (markup lives with the other list rows)
  // and the status region announces it instead of a stale "loading".
  function signedOut() {
    rows = [];
    shown = 0;
    listed = 0;
    exhausted = true;
    moreFailed = false;
    moreBusy = false;
    phase = "ready";
    var list = listEl(), host = window.GBSidebarHistory;
    if (!list || !host || !host.signIn) return;
    host.signIn(list);
    list.setAttribute("aria-busy", "false");
    setStatus(t("sidebar-sign-in-conversations", "Sign in to see your conversations"),
      "sidebar-sign-in-conversations");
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
