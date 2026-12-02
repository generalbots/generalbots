"use strict";

// GB Sidebar Conversations (#1188): rendering and loading of the chat
// history list in the left bar. Extracted from sidebar.js to respect the
// file size budget; sidebar.js keeps thin delegators.

window.GBSidebarConvos = window.GBSidebarConvos || {};

(function (mod) {
  // #2095 — user-visible strings come from the catalogue; the authored English
  // text is the fallback when the active locale has no entry yet.
  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  var historyLoading = false;
  var historyPending = false;

  function authToken() {
    if (window.getGBAccessToken) {
      var t = window.getGBAccessToken();
      if (t) return t;
    }
    try {
      return (
        localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        localStorage.getItem("management_token") ||
        ""
      );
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

  function resolveBot() {
    if (window.GBResolveActiveBot) return window.GBResolveActiveBot();
    return "";
  }

  mod.timeAgo = function (iso) {
    var then = new Date(iso).getTime();
    if (!then) return "";
    var diff = Math.max(0, Date.now() - then);
    var min = Math.floor(diff / 60000);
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
      // #3007 — announce the current conversation to assistive tech as well.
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

  function historyItem(session) {
    var item = document.createElement("div");
    item.className = "chat-sidebar-conv-item";
    item.setAttribute("data-session-id", session.session_id);
    // Carry the real ISO timestamp so the history grouping/search module
    // can bucket by updated_at even after this node is re-rendered.
    if (session.updated_at) item.setAttribute("data-ts", session.updated_at);
    // #3007 — the row's primary action is a real <button> (keyboard reachable
    // and Enter/Space activatable). The lock/rename/delete buttons stay
    // siblings instead of nesting inside it (axe nested-interactive).
    item.innerHTML =
      '<button type="button" class="chat-sidebar-conv-info chat-sidebar-conv-open">' +
      '<span class="chat-sidebar-conv-name"></span>' +
      "</button>" +
      '<span class="chat-sidebar-conv-time"></span>' +
       '<button type="button" class="chat-sidebar-conv-lock" ' +
       'aria-label="' + t("sidebar-conv-lock", "Lock conversation") + '" ' +
       'title="' + t("sidebar-conv-lock", "Lock conversation") + '">' +
       '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" ' +
       'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
       '<rect x="4" y="10" width="16" height="10" rx="2"></rect>' +
       '<path d="M8 10V7a4 4 0 0 1 8 0v3"></path></svg></button>' +
       '<button type="button" class="chat-sidebar-conv-rename" ' +
       'aria-label="' + t("sidebar-conv-rename", "Rename conversation") + '" ' +
       'title="' + t("sidebar-conv-rename", "Rename conversation") + '">' +
       '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" ' +
       'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
       '<path d="M12 20h9"></path><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"></path>' +
       '</svg></button>' +
      '<button type="button" class="chat-sidebar-conv-delete" ' +
      'aria-label="' + t("sidebar-conv-delete", "Delete conversation") + '" ' +
      'title="' + t("sidebar-conv-delete", "Delete conversation") + '">' +
       '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" ' +
       'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
       '<polyline points="3 6 5 6 21 6"></polyline>' +
       '<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"></path>' +
       '<path d="M10 11v6"></path><path d="M14 11v6"></path>' +
       '<path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"></path>' +
       '</svg></button>';
    item.querySelector(".chat-sidebar-conv-name").textContent =
      session.title || "Conversation";
    item.querySelector(".chat-sidebar-conv-time").textContent = mod.timeAgo(
      session.updated_at
    );
    item.addEventListener("click", function () {
      mod.openConversation(session.session_id);
    });
    var lockBtn = item.querySelector(".chat-sidebar-conv-lock");
    if (lockBtn) {
      lockBtn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        mod.lockConversation(session.session_id, item);
      });
    }
    var renameBtn = item.querySelector(".chat-sidebar-conv-rename");
    if (renameBtn) {
      renameBtn.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        mod.renameConversation(session.session_id, item);
      });
    }
    var remove = item.querySelector(".chat-sidebar-conv-delete");
    if (remove) {
      remove.addEventListener("click", function (e) {
        e.preventDefault();
        e.stopPropagation();
        mod.deleteConversation(session.session_id, item);
      });
    }
    return item;
  }

  /// Deletes the conversation, its messages and its container folder, then
  /// refreshes the rail. Used by the hover button and the context menu.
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
        window.dispatchEvent(
          new CustomEvent("gb-conversation-deleted", {
            detail: { sessionId: sessionId },
          })
        );
      })
      .catch(function (err) {
        (window.GBModal||{alert:alert}).alert("Could not delete conversation: " + err.message);
      });
  };

  mod.renameConversation = function (sessionId, item) {
    if (!sessionId) return;
    var currentName = "";
    if (item) {
      var nameEl = item.querySelector(".chat-sidebar-conv-name");
      if (nameEl) currentName = nameEl.textContent || "";
    }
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
        if (item) {
          var nameEl = item.querySelector(".chat-sidebar-conv-name");
          if (nameEl) nameEl.textContent = next;
        }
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
    // #1982 — a themed SVG instead of the padlock emoji, which ignored the
    // palette and rendered differently on every platform.
    lockedToggle.innerHTML =
      '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" ' +
      'stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
      '<rect x="4" y="10" width="16" height="10" rx="2"></rect>' +
      '<path d="M8 10V7a4 4 0 0 1 8 0v3"></path></svg>' +
      '<span>' + t("sidebar-locked-conversations", "Locked conversations") + '</span>';
    lockedToggle.addEventListener("click", function (e) {
      e.preventDefault();
      mod.showLocked();
    });
    return lockedToggle;
  }

  mod.renderHistory = function (sessions) {
    var list = document.getElementById("chatConversations");
    if (!list) return;
    list.innerHTML = "";
    if (!sessions || !sessions.length) {
      var empty = document.createElement("div");
      empty.className = "chat-sidebar-history-empty";
      empty.textContent = t("sidebar-no-conversations", "No conversations yet");
      list.appendChild(empty);
      // #1682 — the locked entry must stay reachable when every conversation
      // is locked (otherwise the user can never unlock one).
      list.appendChild(lockedToggleButton());
      return;
    }
    sessions.forEach(function (s) {
      list.appendChild(historyItem(s));
    });
    list.appendChild(lockedToggleButton());
    highlightActive(currentActiveSession());
  };

  function renderSignInHint() {
    var list = document.getElementById("chatConversations");
    if (!list) return;
    list.innerHTML = "";
    var hint = document.createElement("div");
    hint.className = "chat-sidebar-signin-hint";
    hint.textContent = t("sidebar-sign-in-conversations", "Sign in to see your conversations");
    hint.addEventListener("click", function () {
      window.location.href =
        (window.GB_LOGIN_URL || "/login") +
        "?redirect=" +
        encodeURIComponent(window.location.href);
    });
    list.appendChild(hint);
  }

  mod.loadHistory = function () {
    // A refresh requested while another is in flight must not be dropped:
    // queue it so lock/rename/delete actions always re-render afterwards.
    if (historyLoading) { historyPending = true; return; }
    var list = document.getElementById("chatConversations");
    if (!list) return;
    historyLoading = true;
    fetch(
      "/api/chat/history/sessions?limit=30&bot_name=" +
        encodeURIComponent(resolveBot()),
      { headers: authHeaders() }
    )
      .then(function (r) {
        if (r.status === 401) {
          renderSignInHint();
          return null;
        }
        if (!r.ok) throw new Error("HTTP " + r.status);
        return r.json();
      })
      .then(function (data) {
        if (data) mod.renderHistory(data.sessions || []);
      })
      .catch(function () {
        if (!list.children.length) {
          var empty = document.createElement("div");
          empty.className = "chat-sidebar-history-empty";
          empty.textContent = t("sidebar-history-unavailable", "History unavailable");
          list.appendChild(empty);
        }
      })
      .finally(function () {
        historyLoading = false;
        if (historyPending) {
          historyPending = false;
          mod.loadHistory();
        }
      });
  };

  mod.openConversation = function (sessionId) {
    if (!sessionId) return;
    // Reuse the open chat window: this opens the conversation as a TAB in the
    // existing window instead of spawning a second window (#1439 regression).
    var hasChatWindow = !!(
      window.WindowManager &&
      typeof WindowManager.getWindow === "function" &&
      WindowManager.getWindow("chat")
    );
    if (hasChatWindow) {
      // The tab label must say WHICH conversation this is: a hard-coded
      // "Conversation" left every history tab indistinguishable (#2219-family
      // chat navigation review).
      var nameEl = document.querySelector(
        '.chat-sidebar-conv-item[data-session-id="' + sessionId + '"] .chat-sidebar-conv-name'
      );
      var label = nameEl && nameEl.textContent ? nameEl.textContent.trim() : "";
      window.dispatchEvent(
        new CustomEvent("gb-open-history-tab", {
          detail: { sessionId: sessionId, title: label || "Conversation" },
        })
      );
    } else if (window.openDeepLink) {
      window.openDeepLink("chat", { session: sessionId });
    }
    highlightActive(sessionId);
  };
})(window.GBSidebarConvos);
