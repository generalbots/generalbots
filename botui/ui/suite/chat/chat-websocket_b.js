// #4344/#4302 — verify the welcome frame's binding. Current servers send an
// explicit account_id (the verified token subject) separate from the derived
// conversation user_id. Older deployed servers omit account_id; keep that wire
// shape working but still compare the authenticated id to the supplied user_id,
// and never use close code 1008 (browsers only allow 1000 or 4000-4999).
function gbChatWelcomeMatches(data, expected) {
  if (!data || !data.session_id || !data.user_id || !data.bot_id) return false;
  var req = expected || {};
  if (req.session && String(req.session) !== String(data.session_id)) return false;
  if (req.bot && req.bot !== "default" && String(req.bot) !== String(data.bot_id)) return false;
  var hasSeparateAccount = Object.prototype.hasOwnProperty.call(data, "account_id");
  var serverAccount = hasSeparateAccount ? (data.account_id ?? null) : undefined;
  var expectedAccount = req.account === undefined ? null : req.account;
  if (hasSeparateAccount) {
    if (expectedAccount !== serverAccount) return false;
    if (req.sessionUser && String(req.sessionUser) !== String(serverAccount)) return false;
    return true;
  }
  // Legacy frame (no account_id key): user_id is the only account binding the
  // server sent. Compare it when the caller is signed in; never reject a
  // public/anonymous client whose expected account is null.
  if (expectedAccount !== null) {
    if (String(expectedAccount) !== String(data.user_id)) return false;
  }
  if (req.sessionUser && String(req.sessionUser) !== String(data.user_id)) return false;
  return true;
}
window.gbChatWelcomeMatches = gbChatWelcomeMatches;

function gbChatFrameMatchesSession(data, sessionId) {
  return !data || !data.session_id || String(data.session_id) === String(sessionId);
}
window.gbChatFrameMatchesSession = gbChatFrameMatchesSession;

function parseThemeEventContent(c) {
  if (typeof c !== "string" || c.trim().charAt(0) !== "{") return null;
  try { var o = JSON.parse(c); return o && o.event === "change_theme" ? o : null; } catch (e) { return null; }
}
function detachChatSocket() {
  chatDialSeq++;
  clearChatConnectTimeout();
  var socket = ChatState.pendingSocket || ChatState.ws;
  ChatState.pendingSocket = null;
  ChatState.ws = null;
  if (socket) {
    socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
    try { socket.close(1000); } catch (e) { /* already closed */ }
  }
}
function endChatLogin() {
  detachChatSocket();
  ChatState.offlineQueue = [];
  ChatState.lastUserTurnPayload = null;
  ChatState.pendingSend = null;
  ChatState.pendingText = "";
  ChatState.currentSessionId = null;
  ChatState.currentUserId = null;
  ChatState.chatAccountId = null;
  try {
    var root = document.getElementById("window-body-chat") || document.getElementById("chat-app");
    if (root && root.dataset) delete root.dataset.gbChatSessionReady;
  } catch (e) { /* no DOM */ }
  if (typeof clearChatPending === "function") clearChatPending();
}
window.addEventListener("gb:auth:logout", endChatLogin);
window.addEventListener("gb:session:cleared", endChatLogin);

function connectWebSocket() {
  if (ChatState.botUnavailable && ChatState.botUnavailableFor === ChatState.currentBotName) {
    showBotUnavailable(ChatState.botUnavailableFor);
    return;
  }
  detachChatSocket();
  var seq = chatDialSeq;
  updateConnectionStatus("connecting");
  probeBotAccess(function (state) {
    if (seq !== chatDialSeq) return;
    if (state === "auth_required") {
      showAuthRequired(ChatState.currentBotName);
      return;
    }
    if (state !== "allowed") {
      showProbeError(ChatState.currentBotName);
      return;
    }
    dialChatSocket(seq);
  });
}

function getChatWsUrl() {
  // The handshake carries the HttpOnly session cookie.
  return WS_BASE_URL + window.location.host + "/ws";
}

function dialChatSocket(seq) {
  var requested = {
    session: ChatState.currentSessionId,
    bot: ChatState.currentBotId,
    user: ChatState.currentUserId,
    account: ChatState.chatAccountId === undefined
      ? (window.__GB_SESSION__?.user_id ?? null) : ChatState.chatAccountId,
  };
  var base = getChatWsUrl();
  var url = base +
    (base.indexOf("?") === -1 ? "?" : "&") +
    "session_id=" + encodeURIComponent(ChatState.currentSessionId || "") +
    "&user_id=" + encodeURIComponent(ChatState.currentUserId || "") +
    "&bot_name=" + encodeURIComponent(ChatState.currentBotName || "default");

  // Keep the socket private until the server confirms the binding. Every
  // sender, including tool actions, reads only ChatState.ws.
  var ws = (ChatState.pendingSocket = new WebSocket(url));
  function current() {
    return seq === chatDialSeq && (ChatState.pendingSocket === ws || ChatState.ws === ws);
  }
  if (window.GBAppLifecycle) GBAppLifecycle.socket("chat", ws);
  clearChatConnectTimeout();
  ChatState.wsConnectTimeout = setTimeout(function () {
    ChatState.wsConnectTimeout = null;
    if (seq !== chatDialSeq || ChatState.pendingSocket !== ws) return;
    ChatState.pendingSocket = null;
    try { ws.onclose = null; ws.onerror = null; } catch (e) { window.gbLogError ? gbLogError(e, "dialChatSocket") : console.error("dialChatSocket", e); }
    try { ws.close(); } catch (e) { window.gbLogError ? gbLogError(e, "dialChatSocket") : console.error("dialChatSocket", e); }
    ChatState.ws = null;
    updateConnectionStatus("disconnected");
    ChatState.reconnectAttempts++;
    updateConnectionStatus("connecting");
    setTimeout(function () {
      if (seq === chatDialSeq && !ChatState.ws) connectWebSocket();
    }, Math.min(1000 * ChatState.reconnectAttempts, 10000));
  }, CHAT_CONNECT_TIMEOUT_MS);
  ws.onmessage = function (event) {
    if (!current() || ws.readyState !== WebSocket.OPEN) return;
    try {
      var data = JSON.parse(event.data);
      if (ChatState.pendingSocket === ws && data.type !== "connected") return;
      ChatState.lastFrameAt = Date.now();

      if (!gbChatFrameMatchesSession(data, requested.session)) return;

      if (data.type === "message_received") {
        var pending = ChatState.pendingSend;
        if (pending && pending.payload && (!data.session_id || data.session_id === pending.payload.session_id) &&
            (!data.message_id || data.message_id === pending.payload.message_id)) pending.acked = true;
        return;
      }

      if (data.type === "connected") {
        if (ChatState.pendingSocket !== ws ||
            !gbChatWelcomeMatches(data, {
              session: requested.session,
              bot: requested.bot,
              account: requested.account,
              sessionUser: window.__GB_SESSION__?.user_id || null,
            })) {
          try { ws.close(4008, "Session mismatch"); } catch (e) { /* socket already closing */ }
          return;
        }
        ChatState.pendingSocket = null;
        ChatState.ws = ws;
        ChatState.currentUserId = data.user_id;
        if (!ChatState.currentSessionId) ChatState.currentSessionId = data.session_id;
        flushQueued(data);
        announceConnection();
        return;
      }

      if (data.event) { if (data.event === "change_theme") applyThemeData(data.data || {}); return; }

      var contentObj = parseThemeEventContent(data.content);
      if (contentObj) { applyThemeData(contentObj.data || {}); return; }

      if (data.type === "chat_status") { if (typeof setChatStatus === "function") setChatStatus(data.text || ""); return; }
      if (data.event === "gb-doc-delta") {
        try { document.dispatchEvent(new CustomEvent("gb-doc-delta", { detail: data })); } catch (e) { window.gbLogError ? gbLogError(e, "onmessage") : console.error("onmessage", e); }
        return;
      }

      if (data.type === "run_cancelled") { if (window.GBTurn) GBTurn.forceHide(); return; }
      if (data.type === "gb.steering_queued") { notifySteering(data.message || "Queued for the next step."); return; }
      if (data.type === "gb.steer") { notifySteering("Steering: " + (data.message || "")); return; }
      if (window.GBTurn) {
        try { GBTurn.observe(data); } catch (e) { console.warn("[WS] turn state failed:", e); }
      }
      if (data.seq) { try { window.dispatchEvent(new CustomEvent("gb-run-frame", { detail: { frame: data } })); } catch (e) { window.gbLogError ? gbLogError(e, "onmessage") : console.error("onmessage", e); } }
      if (data.type === "run_resume_done") { try { window.dispatchEvent(new CustomEvent("run_resume_done", { detail: data })); } catch (e) { window.gbLogError ? gbLogError(e, "onmessage") : console.error("onmessage", e); } }
      if (window.RunTimeline) { try { window.RunTimeline.handleFrame(data); } catch (e) { console.warn("[WS] run timeline frame failed:", e); } }
      if (data.type === "CUSTOM" && data.data && window.SurfaceRenderer) {
        if (data.data.name === "gb.surface") {
          window.SurfaceRenderer.renderFromFrame(data);
        } else if (data.data.name === "gb.question") {
          window.SurfaceRenderer.renderQuestion(data);
        } else if (data.data.name === "gb.plan") {
          window.SurfaceRenderer.renderFromFrame(data);
        } else if (data.data.name === "gb.surface_update") {
          window.SurfaceRenderer.applyUpdate(data);
        } else if (data.data.name === "gb.app" && window.AppFrame) {
          window.AppFrame.renderFromFrame(data);
        } else if (data.data.name === "gb.subagent" && window.GBSubagents) {
          window.GBSubagents.apply(data.data.payload || {});
        }
      }
      if (window.AgentMode && data.type && ["thought_process", "terminal_output", "browser_ready", "step_progress", "step_complete", "todo_update", "agent_status", "file_created"].indexOf(data.type) !== -1) {
        window.AgentMode.handleMessage(data);
      }

      if (data.css && typeof data.css === "string" && data.css.length > 0) {
        var cssId = "bot-style-" + ChatState.currentBotName;
        if (!document.getElementById(cssId)) {
          var styleEl = document.createElement("style");
          styleEl.id = cssId; styleEl.textContent = data.css;
          document.head.appendChild(styleEl);
          window.__cssInjected = (window.__cssInjected || 0) + 1;
        }
      }

      var parallelActive = window.GBMultiChat && GBMultiChat.activeId &&
        GBMultiChat.activeId !== "tab-default";
      if (parallelActive &&
          (data.message_type === MessageType.USER ||
           data.message_type === MessageType.BOT_RESPONSE ||
           data.message_type === MessageType.UI_ACTION)) {
        if (data.message_type === MessageType.UI_ACTION) return;
        if (typeof GBMultiChat.onDefaultTabFrame === "function") {
          GBMultiChat.onDefaultTabFrame(data);
        }
        return;
      }

      if (data.message_type === MessageType.USER || data.message_type === 1) {
        if (data.sender_client_id && data.sender_client_id === ChatState.clientId) {
          return;
        }
        if (!data.sender_client_id && data.sender_id && data.sender_id === ChatState.currentUserId) {
          return;
        }
        if (data.content && typeof data.content === "string" && data.content.trim() !== "") {
          if (typeof addMessage === "function") {
            addMessage("user", data.content, data.message_id || data.id || null, null, data.timestamp);
          }
        }
        return;
      }

      if (data.message_type === MessageType.BOT_RESPONSE) {
        if (window.GBTurn) GBTurn.touch();
        if (window.__GB_DEBUG_CHAT_WS__) {
          console.debug("[WS] frame complete=" + data.is_complete + " len=" + (data.content || "").length);
        }
        processMessage(data);
      }

      if (data.message_type === MessageType.UI_ACTION && data.plan) {
        if (window.GBUiOrchestrator) {
          window.GBUiOrchestrator.executePlan(data.plan);
        } else {
          console.warn("[WS] UI_ACTION received but GBUiOrchestrator not loaded");
        }
      }
    } catch (e) { console.error("[WS] onmessage error:", e); }
  };

  ws.onclose = function () {
    if (!current()) return;
    ChatState.pendingSocket = null;
    ChatState.ws = null;
    clearChatConnectTimeout();
    updateConnectionStatus("disconnected");
    if (!ChatState.disconnectNotified) {
      notify(gbT("chat-disconnected-reconnecting", "Chat disconnected. Reconnecting..."), "error", { reconnect: true });
      ChatState.disconnectNotified = true;
    }
    ChatState.reconnectAttempts++;
    var delay = Math.min(1000 * ChatState.reconnectAttempts, 10000);
    updateConnectionStatus("connecting");
    setTimeout(function () {
      if (seq === chatDialSeq && !ChatState.ws && !ChatState.pendingSocket) connectWebSocket();
    }, delay);
  };

  function announceConnection() {
    if (seq !== chatDialSeq || ChatState.ws !== ws) return;
    clearChatConnectTimeout();
    ChatState.reconnectAttempts = 0;
    ChatState.disconnectNotified = false;
    ChatState.isStreaming = false;
    ChatState.streamingMessageId = null;
    ChatState.currentStreamingContent = "";
    ChatState.streamingBuffer = "";
    var loadingOverlay = document.getElementById("chatLoadingOverlay");
    if (loadingOverlay) loadingOverlay.style.display = "none";
    if (typeof window.showChatApp === "function") {
      window.showChatApp();
    }
    var params = new URLSearchParams(window.location.search);
    var q = params.get("q");
    if (q !== null) {
      params.delete("q");
      var newSearch = params.toString();
      var newUrl = window.location.pathname + (newSearch ? "?" + newSearch : "") + window.location.hash;
      window.history.replaceState({}, "", newUrl);
      // A link can propose text, but only a composer action may send it.
      var composer = document.getElementById("messageInput");
      if (composer && !composer.value && q) {
        composer.value = q;
        composer.dispatchEvent(new Event("input", { bubbles: true }));
        composer.focus({ preventScroll: true });
      }
    }
    updateConnectionStatus("connected");
    try {
      window.dispatchEvent(new CustomEvent("gb-chat-connected", {
        detail: { session_id: ChatState.currentSessionId },
      }));
    } catch (e) {   }
  }

  function flushQueued(welcome) {
    var queued = Array.isArray(ChatState.offlineQueue) ? ChatState.offlineQueue : [];
    ChatState.offlineQueue = [];
    for (var index = 0; index < queued.length; index++) {
      if (seq !== chatDialSeq || ChatState.ws !== ws) return;
      var payload = queued[index];
      if (!payload || (payload.user_id && payload.user_id !== requested.user &&
          payload.user_id !== welcome.user_id)) continue;
      if ((payload.bot_id && payload.bot_id !== "default" && payload.bot_id !== welcome.bot_id) ||
          (payload.session_id && payload.session_id !== welcome.session_id)) {
        ChatState.offlineQueue.push(payload);
        continue;
      }
      try {
        if (!payload.bot_id || payload.bot_id === "default") payload.bot_id = welcome.bot_id;
        payload.user_id = welcome.user_id;
        if (!payload.session_id) payload.session_id = ChatState.currentSessionId;
        if (payload.session_id !== welcome.session_id) {
          ChatState.offlineQueue.push(payload);
          continue;
        }
        if (!payload.client_id) payload.client_id = ChatState.clientId;
        if (!Array.isArray(payload.active_switchers)) {
          payload.active_switchers = Array.from(ChatState.activeSwitchers || []);
        }
        ws.send(JSON.stringify(payload));
      } catch (e) {
        ChatState.offlineQueue = ChatState.offlineQueue.concat(queued.slice(index));
        break;
      }
      window.dispatchEvent(new CustomEvent("gb-chat-message-sent", {
        detail: { session_id: payload.session_id || ChatState.currentSessionId, queued: true },
      }));
    }
  }

  ws.onerror = function () {
    if (!current()) return;
    clearChatConnectTimeout();
    updateConnectionStatus("disconnected");
  };
}

(function () {
  "use strict";
  var WINDOW_MS = 3000;

  function suppressed(data) {
    var cs = window.ChatState;
    if (!cs || !cs.cancelledAt) return false;
    if (Date.now() - Number(cs.cancelledAt) > WINDOW_MS) return false;
    if (window.GBTurn && typeof GBTurn.active === "function" && GBTurn.active()) return false;
    return !!(data && (
      data.is_complete || data.content || data.thinking || data.message_type === 2
    ));
  }

  var original = window.processMessage;
  if (typeof original !== "function" || original.__gbCancelGuard) return;
  var wrapped = function (data) {
    if (suppressed(data)) return;
    return original.apply(this, arguments);
  };
  wrapped.__gbCancelGuard = true;
  window.processMessage = wrapped;

  window.addEventListener("gb-chat-message-sent", function () {
    if (window.ChatState) window.ChatState.cancelledAt = 0;
  });
})();
