"use strict";


(function initFileButton() {
  var fileBtn = document.getElementById("fileBtn");
  var fileInput = document.getElementById("messageFile");
  var chip = document.getElementById("fileChip");
  if (!fileBtn || !fileInput || !chip) return;

  var MAX_FILE_SIZE = 50 * 1024 * 1024;
  fileInput.multiple = true;

  function showFileChip(files) {
    window.GBChatStagedFiles?.dismiss?.();
    var list = Array.prototype.slice.call(files || []);
    if (!list.length) {
      chip.style.display = "none";
      chip.textContent = "";
      chip.title = "";
      return;
    }
    var tooBig = list.find(function (file) { return file.size > MAX_FILE_SIZE; });
    if (tooBig) {
      notify(gbT("chat-notify-attachment-too-large-50-mb-per-file-limit", "Attachment too large (50 MB per file limit): ") + tooBig.name, "warning");
      fileInput.value = "";
      showFileChip([]);
      return;
    }
    var total = list.reduce(function (sum, file) { return sum + file.size; }, 0);
    chip.textContent = "📎 " + list.map(function (f) { return f.name; }).join(", ") +
      " (" + list.length + (list.length === 1 ? " file, " : " files, ") + formatAttachSize(total) + ")";
    chip.style.display = "inline-flex";
    chip.title = list.map(function (f) { return f.name; }).join("\n");
  }

  fileBtn.addEventListener("click", function (e) {
    if (e.target === fileInput) return;
    e.preventDefault();
    fileInput.click();
  });
  fileInput.addEventListener("change", function () {
    showFileChip(fileInput.files);
  });

  function clearFiles() {
    fileInput.value = "";
    showFileChip([]);
  }
  chip.addEventListener("click", clearFiles);
  ["gb:auth:login", "gb:auth:logout", "gb:session:cleared", "gb-chat-session-changed",
    "gb-bot-changed", "gb-tab-focused", "pagehide"].forEach(function (name) {
    window.addEventListener(name, clearFiles);
  });
  document.addEventListener("gb-window-close", function (event) {
    if (event.detail?.id === "chat") clearFiles();
  });

  var chatArea = document.getElementById("chatContentWrapper") || document.getElementById("chat-app");
  if (chatArea) {
    ["dragenter", "dragover", "dragleave", "drop"].forEach(function (ev) {
      chatArea.addEventListener(ev, function (e) { e.preventDefault(); e.stopPropagation(); });
    });
    chatArea.addEventListener("dragover", function () { chatArea.classList.add("gb-chat-drag"); });
    chatArea.addEventListener("dragleave", function (e) {
      if (!chatArea.contains(e.relatedTarget)) chatArea.classList.remove("gb-chat-drag");
    });
    chatArea.addEventListener("drop", function (e) {
      chatArea.classList.remove("gb-chat-drag");
      var dropped = e.dataTransfer && e.dataTransfer.files;
      if (dropped && dropped.length) {
        var dt = new DataTransfer();
        for (var d = 0; d < dropped.length; d++) dt.items.add(dropped[d]);
        fileInput.files = dt.files;
        showFileChip(dropped);
      }
    });
  }

  var composer = fileInput.closest("#chatForm");
  if (!composer) return;
  composer.addEventListener("paste", function (e) {
    if (e.defaultPrevented || e.target !== composer.querySelector("#messageInput")) return;
    var items = e.clipboardData && e.clipboardData.items;
    if (!items) return;
    var pasted = [];
    for (var i = 0; i < items.length; i++) {
      if (items[i].kind === "file") {
        var f = items[i].getAsFile();
        if (f) pasted.push(f);
      }
    }
    if (pasted.length) {
      e.preventDefault();
      var dt = new DataTransfer();
      for (var j = 0; j < pasted.length; j++) dt.items.add(pasted[j]);
      fileInput.files = dt.files;
      showFileChip(pasted);
    }
  });
})();

window.getChatSessionInfo = function () {
  return {
    ws: ChatState.ws,
    currentBotId: ChatState.currentBotId,
    currentUserId: ChatState.currentUserId,
    currentSessionId: ChatState.currentSessionId,
    currentBotName: ChatState.currentBotName,
  };
};

window.ChatSwitchBot = function (botName) {
  if (!botName) return Promise.resolve();
  var path = "/api/auth?bot_name=" + encodeURIComponent(botName);
  var init = { credentials: "same-origin", mode: "same-origin", cache: "no-store" };
  var request = window.GBSession?.fetch
    ? window.GBSession.fetch(path, init) : fetch(path, init);
  return request
    .then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    })
    .then(function (auth) {
      detachChatSocket();

      ChatState.reconnectAttempts = 0;
      ChatState.chatAccountId = auth.is_authenticated || auth.status === "authenticated" ? auth.user_id : null;
      ChatState.currentUserId = auth.user_id;
      ChatState.currentSessionId = auth.session_id;
      ChatState.currentBotId = auth.bot_id || "default";
      ChatState.currentBotName = botName;
      try {
        var chatReadyRoot = document.getElementById("window-body-chat") || document.getElementById("chat-app");
        if (chatReadyRoot && chatReadyRoot.dataset) chatReadyRoot.dataset.gbChatSessionReady = "1";
      } catch (e) { /* marker is best-effort for stale handoff gating */ }
      try {
        localStorage.setItem("gb_chat_" + botName, JSON.stringify({ user_id: auth.user_id }));
        if (window.GBSessionIsolation &&
            typeof window.GBSessionIsolation.writeChatSession === "function") {
          window.GBSessionIsolation.writeChatSession(
            botName,
            auth.session_id,
            auth.user_id,
          );
        } else {
          localStorage.setItem("gb.chat.session." + botName, auth.session_id);
        }
      } catch (e) { window.gbLogError ? gbLogError(e, "ChatSwitchBot") : console.error("ChatSwitchBot", e); }

      hideThinkingIndicator();
      if (window.GBChatVirtual && typeof window.GBChatVirtual.clear === "function") {
        try { window.GBChatVirtual.clear(); } catch (e) { window.gbLogError ? gbLogError(e, "ChatSwitchBot") : console.error("ChatSwitchBot", e); }
      }
      var pane = document.getElementById("messages");
      if (pane) pane.innerHTML = "";
      var sugg = document.getElementById("suggestions");
      if (sugg) sugg.innerHTML = "";

      if (typeof loadBotConfig === "function") loadBotConfig();

      connectWebSocket();

      window.dispatchEvent(new CustomEvent("gb-chat-session-changed", {
        detail: { session_id: auth.session_id, bot_name: botName },
      }));
    })
    .catch(function () {
      notify(gbT("chat-notify-failed-to-switch-to-bot", "Failed to switch to bot ") + botName, "warning");
    });
};

  function readRequestedSession() {
    try {
      if (window.__gbAppParams__ && window.__gbAppParams__.session) {
        var sid = String(window.__gbAppParams__.session);
        delete window.__gbAppParams__.session;
        return sid;
      }
      return new URLSearchParams(window.location.search).get("session") || "";
    } catch (e) {
      return "";
    }
  }

  function readRequestedBot() {
    try {
      if (window.__gbAppParams__ && window.__gbAppParams__.bot) {
        var bot = String(window.__gbAppParams__.bot);
        delete window.__gbAppParams__.bot;
        return bot;
      }
      return new URLSearchParams(window.location.search).get("bot") || "";
    } catch (e) {
      return "";
    }
  }

  function restoreLocalHistory() {
    if (typeof loadLocalHistory !== "function") return;
    var local = loadLocalHistory();
    if (!local || local.length === 0) return;
    if (window.GBChatVirtual && typeof window.GBChatVirtual.clear === "function") {
      try { window.GBChatVirtual.clear(); } catch (e) { window.gbLogError ? gbLogError(e, "restoreLocalHistory") : console.error("restoreLocalHistory", e); }
    }
    var pane = document.getElementById("messages");
    if (pane) pane.innerHTML = "";
    ChatState.suppressPersist = true;
    local.forEach(function (m) {
      addMessage(m.sender, m.content, m.id || m.message_id || null, null, m.ts);
    });
    ChatState.suppressPersist = false;
    if (window.GBChatVirtual && typeof window.GBChatVirtual.afterHistoryRender === "function") {
      try { window.GBChatVirtual.afterHistoryRender(); } catch (e) { window.gbLogError ? gbLogError(e, "restoreLocalHistory") : console.error("restoreLocalHistory", e); }
    }
    scrollToBottom(false);
    if (typeof scheduleScrollbarMarkers === "function") scheduleScrollbarMarkers();
  }

  var HISTORY_PAGE_TURNS = 500;
  var historyLoadSequence = 0;

  function fetchSessionHistory(sessionId, offsetTurns) {
    var query = "?limit=" + HISTORY_PAGE_TURNS + "&offset=" + (offsetTurns || 0);
    var history = window.GBSidebarConvos;
    if (history && history.readMessages) return history.readMessages(sessionId, query);
    var path = "/api/chat/history/sessions/" + encodeURIComponent(sessionId) + "/messages" + query;
    var init = { credentials: "same-origin", mode: "same-origin", cache: "no-store" };
    return window.GBSession?.fetch ? window.GBSession.fetch(path, init) : fetch(path, init);
  }

  function renderHistoryMessages(messages, pane) {
    var previousRole = "";
    var previousContent = "";
    // #4734 — persisted user attachments live in the message metadata; the
    // history endpoint returns them as `attachments`. Rebuild the same
    // "📎 name" suffix the live composer shows so the restored attachment
    // card (and its preview) appears after a reload.
    (messages || []).forEach(function (m) {
      if (!m || m.role !== "user" || !Array.isArray(m.attachments) || !m.attachments.length) return;
      var names = m.attachments.map(function (a) {
        return a && a.name ? String(a.name) : "";
      }).filter(Boolean);
      if (!names.length) return;
      var base = typeof m.content === "string" ? m.content : "";
      var suffix = "\u{1f4ce} " + names.join(", ");
      m.content = base ? base + "\n\n" + suffix : suffix;
    });
    var targetPane = pane || document.getElementById("messages");
    var fragment = null;
    var previousTarget = ChatState.appendTarget;
    if (targetPane && typeof document.createDocumentFragment === "function") {
      fragment = document.createDocumentFragment();
      ChatState.appendTarget = fragment;
    }
    try {
      (messages || []).forEach(function (m) {
        var role = m.role === "user" ? "user" : "bot";
        if (role === "bot" && previousRole === "bot" && previousContent === m.content) {
          return;
        }
        previousRole = role;
        previousContent = m.content;
        addMessage(role, m.content, m.id || m.message_id || null, null, m.ts || m.timestamp || m.created_at || m.time);
      });
    } finally {
      ChatState.appendTarget = previousTarget;
    }
    if (fragment && targetPane) {
      targetPane.appendChild(fragment);
      setTimeout(function () {
        if (typeof hydrateVmAttachments !== "function" || !targetPane.isConnected) return;
        var bots = targetPane.querySelectorAll(".message.bot");
        for (var i = 0; i < bots.length; i++) hydrateVmAttachments(bots[i]);
      }, 300);
    }
  }

  function removeShowMoreControl() {
    var existing = document.getElementById("gbShowMoreMessages");
    if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
  }

  function insertShowMoreControl(sessionId) {
    removeShowMoreControl();
    if (!ChatState.historyHasMore) return;
    var pane = document.getElementById("messages");
    if (!pane) return;
    var btn = document.createElement("button");
    btn.id = "gbShowMoreMessages";
    btn.type = "button";
    btn.className = "gb-show-more-messages";
    btn.textContent = (typeof gbT === "function") ? gbT("chat-show-more-history", "show more…") : "show more…";
    btn.style.cssText = "display:block;margin:8px auto;padding:6px 14px;border:1px solid var(--id-line);border-radius: var(--id-radius-sm);background:var(--id-paper);color:#334155;cursor:pointer;font-size: var(--id-text-xs);";
    btn.addEventListener("click", function () {
      loadMoreHistory(sessionId);
    });
    pane.insertBefore(btn, pane.firstChild);
  }

  function loadMoreHistory(sessionId) {
    if (ChatState.historyLoadingMore) return;
    var requestedSessionId = String(sessionId == null ? "" : sessionId);
    var sequence = historyLoadSequence;
    ChatState.historyLoadingMore = true;
    var btn = document.getElementById("gbShowMoreMessages");
    if (btn) { btn.disabled = true; btn.textContent = gbT("chat-loading", "Loading…"); }
    var pane = document.getElementById("messages");
    var prevHeight = pane ? pane.scrollHeight : 0;
    var prevTop = pane ? pane.scrollTop : 0;
    fetchSessionHistory(sessionId, ChatState.historyOffsetTurns || 0)
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (sequence !== historyLoadSequence ||
            String(ChatState.historySessionId == null ? "" : ChatState.historySessionId) !== requestedSessionId) return;
        ChatState.historyLoadingMore = false;
        if (!data || !Array.isArray(data.messages) || data.messages.length === 0) {
          ChatState.historyHasMore = false;
          removeShowMoreControl();
          return;
        }
        var realPane = document.getElementById("messages");
        if (realPane) realPane.id = "gbMessagesLive";
        var tempPane = document.createElement("div");
        tempPane.id = "messages";
        tempPane.style.display = "none";
        document.body.appendChild(tempPane);
        ChatState.suppressPersist = true;
        renderHistoryMessages(data.messages, tempPane);
        ChatState.suppressPersist = false;
        if (realPane) {
          while (tempPane.firstChild) {
            realPane.insertBefore(tempPane.firstChild, realPane.firstChild);
          }
          realPane.id = "messages";
        }
        tempPane.remove();
        if (pane) {
          pane.scrollTop = pane.scrollHeight - prevHeight + prevTop;
        }
        if (window.GBChatVirtual && typeof window.GBChatVirtual.clear === "function") {
          try {
            window.GBChatVirtual.clear();
            window.GBChatVirtual.registerAll(document.getElementById("messages"));
            if (typeof window.GBChatVirtual.afterHistoryRender === "function") window.GBChatVirtual.afterHistoryRender();
          } catch (e) { window.gbLogError ? gbLogError(e, "loadMoreHistory") : console.error("loadMoreHistory", e); }
        }
        ChatState.historyOffsetTurns = (ChatState.historyOffsetTurns || 0) + HISTORY_PAGE_TURNS;
        ChatState.historyHasMore = (data.has_more === true) ||
          (data.has_more === undefined && data.messages.length >= HISTORY_PAGE_TURNS * 2);
        removeShowMoreControl();
        insertShowMoreControl(sessionId);
        if (typeof hydrateVmAttachments === "function") {
          try { hydrateVmAttachments(document.getElementById("messages")); } catch (e) { window.gbLogError ? gbLogError(e, "loadMoreHistory") : console.error("loadMoreHistory", e); }
        }
      })
      .catch(function () {
        if (sequence !== historyLoadSequence ||
            String(ChatState.historySessionId == null ? "" : ChatState.historySessionId) !== requestedSessionId) return;
        ChatState.historyLoadingMore = false;
        if (btn) { btn.disabled = false; btn.textContent = (typeof gbT === "function") ? gbT("chat-show-more-history", "show more…") : "show more…"; }
      });
  }
  window.loadMoreHistory = loadMoreHistory;

  function loadSessionHistory(sessionId, replace) {
    var sequence = ++historyLoadSequence;
    var requestedSessionId = String(sessionId == null ? "" : sessionId);
    ChatState.historySessionId = requestedSessionId;
    ChatState.historyOffsetTurns = 0;
    ChatState.historyHasMore = false;
    ChatState.historyLoadingMore = false;
    return fetchSessionHistory(sessionId, 0)
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (sequence !== historyLoadSequence ||
            String(ChatState.historySessionId == null ? "" : ChatState.historySessionId) !== requestedSessionId) return;
        if (!data || !Array.isArray(data.messages) || data.messages.length === 0) {
          restoreLocalHistory();
          return;
        }
        var pane = document.getElementById("messages");
        if (!replace && pane && pane.childElementCount > 0) return;
        if (replace && window.GBChatVirtual && typeof window.GBChatVirtual.clear === "function") {
          try { window.GBChatVirtual.clear(); } catch (e) { window.gbLogError ? gbLogError(e, "loadSessionHistory") : console.error("loadSessionHistory", e); }
        }
        if (pane) pane.innerHTML = "";
        ChatState.suppressPersist = true;
        renderHistoryMessages(data.messages, pane);
        ChatState.suppressPersist = false;
        if (window.GBChatVirtual && typeof window.GBChatVirtual.afterHistoryRender === "function") {
          try { window.GBChatVirtual.afterHistoryRender(); } catch (e) { window.gbLogError ? gbLogError(e, "loadSessionHistory") : console.error("loadSessionHistory", e); }
        }
        ChatState.historyOffsetTurns = HISTORY_PAGE_TURNS;
        ChatState.historyHasMore = (data.has_more === true) ||
          (data.has_more === undefined && data.messages.length >= HISTORY_PAGE_TURNS * 2);
        scrollToBottom(false);
        // Opening history pins once; it must not keep following layout changes
        // for seconds, which made the scrollbar climb on its own.
        setTimeout(function () {
          if (sequence === historyLoadSequence &&
              String(ChatState.historySessionId == null ? "" : ChatState.historySessionId) === requestedSessionId &&
              ChatState.isUserAtBottom !== false) snapToBottom();
        }, 250);
        if (typeof scheduleScrollbarMarkers === "function") scheduleScrollbarMarkers();
        insertShowMoreControl(sessionId);
      })
      .catch(function () {
        if (sequence === historyLoadSequence &&
            String(ChatState.historySessionId == null ? "" : ChatState.historySessionId) === requestedSessionId) {
          restoreLocalHistory();
        }
      });
  }
