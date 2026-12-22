function formatAttachSize(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / (1024 * 1024)).toFixed(1) + " MB";
}

function queueOfflineMessage(payload) {
  if (ChatState.botAccess === "auth_required" || ChatState.botAccess === "probe_error" || window.chatAccessTerminal) {
    if (typeof window.clearBlockedChatTurn === "function") window.clearBlockedChatTurn();
    if (typeof window.gbRestoreBlockedComposer === "function") window.gbRestoreBlockedComposer();
    if (ChatState.botAccess === "auth_required" || window.chatAccessTerminal === "auth") notify(chatPrivateSigninMessage(), "error"); return;
  }
  if (!Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = [];
  ChatState.offlineQueue.push(payload);
  if (ChatState.offlineQueue.length > 50) ChatState.offlineQueue.shift();
  notify((typeof gbT === "function") ? gbT("chat-reconnecting-queued", "Reconnecting — your message will be sent when the connection is back.") : "Reconnecting — your message will be sent when the connection is back.", "info", { reconnect: true });
  if (typeof updateConnectionStatus === "function") updateConnectionStatus("connecting");
  if (ChatState.reconnectAttempts >= ChatState.maxReconnectAttempts) {
    ChatState.reconnectAttempts = 0;
    if (typeof connectWebSocket === "function") connectWebSocket();
  }
}

function ensureChatConnection() {
  if (typeof ChatState === "undefined") return;
  if (ChatState.botUnavailable || ChatState.botAccess === "auth_required") return;
  if (!ChatState.currentSessionId || !ChatState.currentBotName) return;
  var ws = ChatState.pendingSocket || ChatState.ws;
  if (ws && ws.readyState === WebSocket.OPEN) return;
  if (ws && ws.readyState === WebSocket.CONNECTING) return;
  if (typeof connectWebSocket === "function") connectWebSocket();
}

(function installChatReconnectGuards() {
  if (window.__gbChatReconnectGuards) return;
  window.__gbChatReconnectGuards = true;
  function resume() { setTimeout(ensureChatConnection, 0); }
  window.addEventListener("online", resume);
  window.addEventListener("pageshow", resume);
  document.addEventListener("visibilitychange", function () { if (!document.hidden) resume(); });
})();

window.sendMessage = sendMessage;

window.gbResendChatPayload = function (originalPayload) {
  if (!originalPayload || typeof originalPayload !== "object") return;
  if ((originalPayload.session_id && originalPayload.session_id !== ChatState.currentSessionId) ||
      (originalPayload.bot_id && originalPayload.bot_id !== "default" &&
       originalPayload.bot_id !== ChatState.currentBotId) ||
      (originalPayload.user_id && originalPayload.user_id !== ChatState.currentUserId &&
       originalPayload.user_id !== window.__GB_SESSION__?.user_id)) return;
  var payload = {};
  try {
    payload = JSON.parse(JSON.stringify(originalPayload));
  } catch (e) {
    payload = {};
    Object.keys(originalPayload).forEach(function (k) { payload[k] = originalPayload[k]; });
  }
  payload.session_id = payload.session_id || ChatState.currentSessionId;
  payload.bot_id = ChatState.currentBotId;
  payload.user_id = ChatState.currentUserId;
  payload.client_id = ChatState.clientId;
  payload.timestamp = new Date().toISOString();
  if (!payload.message_id || typeof payload.message_id !== "string" || payload.message_id === "") {
    try {
      if (typeof crypto !== "undefined" && crypto && typeof crypto.randomUUID === "function") {
        payload.message_id = crypto.randomUUID();
      } else {
        payload.message_id = "m-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
      }
    } catch (e) {
      payload.message_id = "m-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
    }
  }

  var text = payload.content || "";
  var hasFiles = !!(payload.files && payload.files.length) || !!payload.file;

  function doResend() {
    var sentPayload = payload;
    var sentOk = false;
    try {
      if (!ChatState.ws || typeof ChatState.ws.send !== "function") throw new Error("socket unavailable");
      ChatState.ws.send(JSON.stringify(sentPayload));
      sentOk = true;
    } catch (sendError) {
      if (window.gbLogError) gbLogError(sendError, "gbResendChatPayload");
      else console.error("gbResendChatPayload", sendError);
      if (!Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = [];
      if (ChatState.offlineQueue.indexOf(sentPayload) === -1) {
        ChatState.offlineQueue.push(sentPayload);
      }
      notify((typeof gbT === "function") ? gbT("chat-reconnecting-queued", "Reconnecting — your message will be sent when the connection is back.") : "Reconnecting — your message will be sent when the connection is back.", "info", { reconnect: true });
      if (typeof connectWebSocket === "function") connectWebSocket();
    }
    armChatPending(text || (hasFiles ? "attachment" : ""), "tab-default");
    ChatState.pendingSend = {
      payload: sentPayload,
      at: Date.now(),
      attempts: 1,
      acked: false,
      tabId: ChatState.pendingTabId || "tab-default",
    };
    if (typeof scheduleChatSendCheck === "function") scheduleChatSendCheck(sentPayload);
    var retryText = (typeof gbT === "function") ? gbT("chat-retry", "Retry") : "Retry";
    var retryingAttachmentText = (typeof gbT === "function") ? gbT("chat-retrying-attachment", "Retrying attachment") : "Retrying attachment";
    if (window.GBTurn) {
      GBTurn.start(text || (hasFiles ? retryingAttachmentText : retryText));
      var retryTurn = typeof GBTurn.active === "function" ? GBTurn.active({ tabId: "tab-default" }) : null;
      if (retryTurn) retryTurn.payload = sentPayload;
    }
    else if (typeof showThinkingIndicator === "function") showThinkingIndicator();
    return sentOk;
  }

  ChatState.lastUserTurnPayload = payload;
  if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
    doResend();
  } else {
    queueOfflineMessage(payload);
    if (ChatState.botAccess === "auth_required" || ChatState.botAccess === "probe_error" || window.chatAccessTerminal) {
      return;
    }
    armChatPending(text || (hasFiles ? "attachment" : ""), "tab-default");
    ChatState.pendingSend = {
      payload: payload,
      at: Date.now(),
      attempts: 1,
      acked: false,
      tabId: ChatState.pendingTabId || "tab-default",
    };
    if (typeof scheduleChatSendCheck === "function") scheduleChatSendCheck(payload);
    var offlineRetryText = (typeof gbT === "function") ? gbT("chat-retry", "Retry") : "Retry";
    var offlineAttachmentText = (typeof gbT === "function") ? gbT("chat-retrying-attachment", "Retrying attachment") : "Retrying attachment";
    if (window.GBTurn) {
      GBTurn.start(text || (hasFiles ? offlineAttachmentText : offlineRetryText));
      var offlineTurn = typeof GBTurn.active === "function" ? GBTurn.active({ tabId: "tab-default" }) : null;
      if (offlineTurn) offlineTurn.payload = payload;
    }
    else if (typeof showThinkingIndicator === "function") showThinkingIndicator();
  }
};

window.ChatSend = window.ChatSend || {};
window.ChatSend.sendStructured = function (detail) {
  detail = detail || {};
  if (detail.action === "approve_plan") {
    var steps = Array.isArray(detail.steps) ? detail.steps : [];
    var titles = steps.map(function (step) { return step.title || ""; }).filter(Boolean);
    var approvedPrefix = (typeof gbT === "function") ? gbT("chat-approved-plan", "Approved plan: ") : "Approved plan: ";
    sendMessage(approvedPrefix + titles.join(" → "), {
      plan_approval: { surface_id: detail.surface_id || null, steps: steps },
    });
    return;
  }
  var values = detail.values || {};
  var text = Object.keys(values).map(function (key) {
    return key + ": " + values[key];
  }).join("\n");
  sendMessage(text || "Continue.", {
    question_answers: values,
    question_id: detail.surface_id || null,
  });
};

(function () {
  "use strict";

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }
  function ensureStyles() {
    if (document.getElementById("gbChatBusySendStyles")) return;
    var style = document.createElement("style");
    style.id = "gbChatBusySendStyles";
    style.textContent = [
      ".gb-chat-busy-send{position:relative;z-index:var(--z-top,60);margin:8px 12px;padding:10px 12px;border:1px solid var(--id-warn);border-radius: var(--id-radius-sm);background:var(--id-warn-soft);color:var(--id-warn-text);font-size:var(--id-text-sm)}",
      ".gb-chat-busy-head{display:flex;align-items:center;gap:8px;font-weight:600}",
      ".gb-chat-busy-text{margin:6px 0 10px;line-height:1.4}",
      ".gb-chat-busy-actions{display:flex;gap:8px;flex-wrap:wrap}",
      ".gb-chat-busy-actions button{padding:5px 11px;border:1px solid var(--id-line);border-radius: var(--id-radius-sm);background:var(--id-surface-solid);color:inherit;cursor:pointer;font:inherit}",
      ".gb-chat-busy-actions button:focus-visible{box-shadow:var(--id-focus)}"
    ].join("");
    (document.head || document.documentElement).appendChild(style);
  }
  function focusComposer() {
    var input = document.getElementById("messageInput");
    if (!input || typeof input.focus !== "function") return;
    try { input.focus({ preventScroll: true }); } catch (e) { input.focus(); }
  }
  function activeTabId() {
    return (window.GBMultiChat && window.GBMultiChat.activeId) ||
      (window.GBTabs && GBTabs.state && GBTabs.state.activeTabId) || "tab-default";
  }
  function busy() {
    var cs = window.ChatState;
    if (!cs) return false;
    if (cs.botAccess === "auth_required" || cs.botAccess === "probe_error"
        || window.chatAccessTerminal === "auth" || window.chatAccessTerminal === "probe") return false;
    var tabId = activeTabId();
    if (cs.isStreaming && tabId === "tab-default") return true;
    var state = window.GBTurn && typeof GBTurn.state === "function" ? GBTurn.state({ tabId: tabId }) : "idle";
    return ["queued", "thinking", "tool", "streaming", "progress"].indexOf(state) !== -1;
  }
  function stopTurn() {
    var cs = window.ChatState;
    var tabId = activeTabId();
    if (cs && cs.isStreaming && tabId === "tab-default" && typeof window.finalizeStreaming === "function") {
      window.finalizeStreaming();
    }
    if (window.GBTurn && typeof window.GBTurn.cancel === "function") window.GBTurn.cancel(activeTabId());
    if (cs) {
      if (tabId === "tab-default") {
        cs.isStreaming = false;
        cs.streamingMessageId = null;
      }
      if (!cs.pendingTabId || cs.pendingTabId === tabId) cs.pendingResponseAt = null;
    }
    if (typeof window.clearChatPending === "function") window.clearChatPending(tabId);
  }
  function ask(go) {
    Array.prototype.forEach.call(document.querySelectorAll(".gb-chat-busy-send"), function (old) {
      if (old.parentNode) old.parentNode.removeChild(old);
    });
    ensureStyles();
    var box = document.createElement("div");
    box.className = "gb-chat-busy-send";
    box.setAttribute("role", "alertdialog");
    box.setAttribute("aria-labelledby", "gbChatBusyHead");
    box.setAttribute("aria-describedby", "gbChatBusyText");
    var head = document.createElement("div");
    head.className = "gb-chat-busy-head";
    head.id = "gbChatBusyHead";
    head.textContent = t("chat-busy-send-head", "The answer is still being written");
    var text = document.createElement("p");
    text.className = "gb-chat-busy-text";
    text.id = "gbChatBusyText";
    text.textContent = t("chat-busy-send-text", "Wait for the answer to finish, or stop it and send your message now.");
    var bar = document.createElement("div");
    bar.className = "gb-chat-busy-actions";
    var wait = document.createElement("button");
    wait.type = "button";
    wait.textContent = t("chat-busy-send-wait", "Keep waiting");
    var send = document.createElement("button");
    send.type = "button";
    send.textContent = t("chat-busy-send-stop", "Stop and send");
    function close() {
      if (box.parentNode) box.parentNode.removeChild(box);
      clearInterval(watch);
      document.removeEventListener("keydown", onKey, true);
    }
    function onKey(event) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      close();
      focusComposer();
    }
    wait.addEventListener("click", function () { close(); focusComposer(); });
    send.addEventListener("click", function () { close(); focusComposer(); go(); });
    bar.appendChild(wait);
    bar.appendChild(send);
    box.appendChild(head);
    box.appendChild(text);
    box.appendChild(bar);
    var watch = setInterval(function () {
      if (!box.isConnected) { clearInterval(watch); return; }
      if (!busy()) close();
    }, 500);
    var form = document.getElementById("chatForm");
    var host = form || document.getElementById("messageInput");
    if (host && host.parentNode) host.parentNode.insertBefore(box, host);
    else document.body.appendChild(box);
    document.addEventListener("keydown", onKey, true);
    wait.focus();
  }

  var original = window.sendMessage;
  if (typeof original !== "function" || original.__gbBusySendGuard) return;
  var guarded = function () {
    if (!busy()) return original.apply(this, arguments);
    var self = this, args = arguments;
    ask(function () { stopTurn(); return original.apply(self, args); });
  };
  guarded.__gbBusySendGuard = true;
  window.sendMessage = guarded;
})();
