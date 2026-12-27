var CHAT_FRIENDLY_ERRORS = {
  "WebSocket connection failed": "Connection lost. Trying to reconnect...",
};

/* #3755 — connection state is Chat's own status, not a desktop notification.
 * These messages used to become a fixed toast in the top-right corner, over
 * the title bar of whichever window was in front, so a background Chat hid a
 * Sheet's App actions/Minimize/Fullscreen/Close. They now update the banner
 * inside the Chat window and never take part in window stacking. */
var CHAT_RECONNECT_NOTICES = {
  "WebSocket connection failed": true,
  "Message not delivered": true,
  "Message not delivered — reconnecting": true,
  "Reconnecting — your message will be sent when the connection is back.": true,
};

function isChatReconnectNotice(message, friendly) {
  var raw = String(message == null ? "" : message);
  var text = String(friendly == null ? "" : friendly);
  return CHAT_RECONNECT_NOTICES[raw] === true ||
    CHAT_RECONNECT_NOTICES[text] === true ||
    /reconnect|disconnect|failed to connect/i.test(raw) || /reconnect|disconnect|failed to connect/i.test(text);
}

function chatFriendlyError(message) {
  if (typeof gbT !== "function") return CHAT_FRIENDLY_ERRORS[message] || message;
  if (/disconnect/i.test(message)) return gbT("chat-disconnected-reconnecting", "Chat disconnected. Reconnecting...");
  if (/failed to connect/i.test(message)) return gbT("chat-connect-retrying", "Could not reach the chat server. Retrying...");
  if (message === "WebSocket connection failed") return gbT("chat-connection-lost", "Connection lost. Trying to reconnect...");
  return CHAT_FRIENDLY_ERRORS[message] || message;
}

function notify(message, type, options) {
  type = type || "info";
  var friendly = chatFriendlyError(message);
  /* #3755 — the reconnect warning stays in the Chat window. It is a status
   * band, not a modal/top-layer surface: one element, updated in place, so
   * repeated attempts never stack toasts over other apps. Producers that
   * already localized their text pass `{ reconnect: true }`, so the routing
   * never depends on an English substring. */
  var reconnect = (options && options.reconnect === true) || isChatReconnectNotice(message, friendly);
  if (reconnect) {
    if (showChatReconnectBanner(friendly)) return;
    /* No Chat window to own the warning: announce it once and keep it out of
     * window stacking instead of reviving a desktop toast. */
    if (typeof document !== "undefined" && document && document.body) announceChatStatus(friendly);
    console.info(friendly);
    return;
  }
  if (window.GBToasts && typeof window.GBToasts.show === "function" &&
      options && typeof options.retry === "function") {
    window.GBToasts.show(options.title || "Chat", friendly, type === "error" ? "error" : "info", options);
    return;
  }
  if (window.GBAlerts) {
    if (type === "error") {
      window.GBAlerts.warning("Chat", friendly);
    } else {
      window.GBAlerts.info("Chat", friendly);
    }
    return;
  }
  if (window.GBToasts && typeof window.GBToasts.show === "function") {
    window.GBToasts.show("Chat", friendly, type === "error" ? "error" : "info");
    return;
  }
  if (typeof window.showToast === "function") {
    window.showToast(friendly, type);
    return;
  }
  console.info(friendly);
}

function notifySteering(message) {
  if (typeof window.showToast === "function") {
    window.showToast(message, "info");
    return;
  }
  if (window.GBToasts && typeof window.GBToasts.show === "function") {
    window.GBToasts.show("Steering", message, "info");
    return;
  }
  console.info(message);
}

function chatAppRoot() {
  if (typeof document === "undefined" || !document) return null;
  return document.getElementById("chat-app") ||
    (document.querySelector ? document.querySelector(".chat-layout.gb-app") : null);
}

function chatReconnectBanner() {
  var root = chatAppRoot();
  if (!root) return null;
  var banner = root.querySelector(".chat-reconnect-banner") ||
    root.querySelector("#connectionStatus");
  return banner && root.contains(banner) ? banner : null;
}

/* The banner is a child of #chat-app, so it scrolls/clips with the Chat
 * window and can never paint over another window's title bar. Repeated
 * reconnect attempts reuse the same node instead of stacking notices. */
function showChatReconnectBanner(message) {
  var root = chatAppRoot();
  if (!root) return false;
  var banner = chatReconnectBanner();
  if (!banner) {
    banner = document.createElement("div");
    banner.id = "chatReconnectBanner";
    banner.setAttribute("role", "status");
    banner.setAttribute("aria-live", "polite");
    banner.setAttribute("aria-atomic", "true");
    root.appendChild(banner);
  }
  var text = banner.querySelector(".connection-text");
  if (!text) {
    text = document.createElement("span");
    text.className = "connection-text";
    banner.appendChild(text);
  }
  text.textContent = String(message || "");
  banner.className = "connection-status disconnected chat-reconnect-banner";
  banner.style.display = "flex";
  banner.setAttribute("data-gb-connection", "reconnecting");
  return true;
}

function hideChatReconnectBanner() {
  var root = chatAppRoot();
  if (!root) return;
  var created = root.querySelectorAll(".chat-reconnect-banner");
  for (var i = 0; i < created.length; i += 1) {
    if (created[i].id === "chatReconnectBanner") created[i].remove();
    else {
      created[i].classList.remove("chat-reconnect-banner");
      created[i].style.display = "none";
    }
  }
  var statusEl = root.querySelector("#connectionStatus");
  if (statusEl) {
    statusEl.classList.remove("chat-reconnect-banner");
    statusEl.style.display = "none";
    statusEl.removeAttribute("data-gb-connection");
  }
}

function updateConnectionStatus(status) {
  var statusEl = document.getElementById("connectionStatus");
  if (statusEl) {
    statusEl.className = "connection-status " + status;
  }
  var statusText = statusEl ? statusEl.querySelector(".connection-text") : null;
  var label = "";
  switch (status) {
    case "connected":
      label = tr("chat-online", "Connected");
      if (statusText) statusText.textContent = label;
      if (statusEl) statusEl.style.display = "none";
      hideChatReconnectBanner();
      if (window.GBAppLifecycle) {
        GBAppLifecycle.setState(null, label);
      } else {
        announceChatStatus(label);
      }
      break;
    case "disconnected":
      label = tr("chat-offline", "Disconnected");
      if (statusText) statusText.textContent = label;
      if (statusEl) statusEl.style.display = "flex";
      if (window.GBAppLifecycle) {
        GBAppLifecycle.setState("error", label);
      } else {
        announceChatStatus(label);
      }
      break;
    case "connecting":
      label = tr("chat-connecting", "Connecting...");
      if (statusText) statusText.textContent = label;
      if (statusEl) statusEl.style.display = "flex";
      if (window.GBAppLifecycle) {
        GBAppLifecycle.setState("loading", label);
      } else {
        announceChatStatus(label);
      }
      break;
  }
}

function announceChatStatus(message) {
  if (!message) return;
  var el = document.getElementById("gb-sr-live");
  if (!el) {
    el = document.createElement("div");
    el.id = "gb-sr-live";
    el.className = "gb-sr-status";
    el.setAttribute("role", "status");
    document.body.appendChild(el);
  }
  el.textContent = "";
  el.textContent = message;
}

function tr(key, fallback) {
  if (window.i18n && typeof window.i18n.t === "function") {
    var value = window.i18n.t(key);
    return value === key ? fallback : value;
  }
  return fallback;
}

var chatAccessTerminal = "";
function probeBotAccess(done) {
  if (window.__BOT_IS_PUBLIC__) { ChatState.botAccess = "allowed"; done("allowed"); return; }
  if (ChatState.botAccess === "allowed" || ChatState.botAccess === "auth_required") {
    done(ChatState.botAccess);
    return;
  }
  ChatState.botAccess = "probing";
  var bot = ChatState.currentBotName || window.__INITIAL_BOT_NAME__ || "default";
  function aware() {
    return !!(
      (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
        window.GBSession.isAuthenticated()) ||
      window.__GB_COOKIE_SESSION__ === true
    );
  }
  fetch("/api/bot/public?bot_name=" + encodeURIComponent(bot), { credentials: "same-origin" })
    .then(function (r) {
      if (!r || !r.ok) {
        throw new Error("probe_failed");
      }
      return r.json();
    })
    .then(function (info) {
      if (!info || typeof info !== "object") {
        throw new Error("probe_failed");
      }
      var isPublic = info.is_public === true || String(info.is_public) === "true";
      var token = (window.GBSecurity && typeof GBSecurity.getToken === "function")
        ? GBSecurity.getToken() : null;
      /* A cookie-only session has no readable token; the boot probe already
       * told us whether the HttpOnly credential authenticates it. Wait for
       * that one answer instead of demanding localStorage. */
      var decide = function () {
        ChatState.botAccess = (isPublic || token || aware()) ? "allowed" : "auth_required";
        chatAccessTerminal = ChatState.botAccess === "allowed" ? "" : "auth";
        done(ChatState.botAccess);
      };
      if (window.GBSession && window.GBSession.ready && typeof window.GBSession.ready.then === "function") {
        window.GBSession.ready.then(decide, decide);
      } else {
        decide();
      }
    })
    .catch(function (err) {
      ChatState.botAccess = "probe_error";
      chatAccessTerminal = "probe";
      if (typeof window.clearBlockedChatTurn === "function") window.clearBlockedChatTurn();
      if (typeof window.gbRestoreBlockedComposer === "function" && window.gbRestoreBlockedComposer()) notify(gbT("chat-connect-retrying", "Could not reach the chat server. Retrying..."), "error", { reconnect: true });
      console.warn("[WS] bot access probe failed for '" + bot + "':", err);
      done("probe_error");
    });
}

function chatPrivateSigninMessage() { return (typeof gbT === "function") ? gbT("chat-bot-private-signin", "This bot is private — sign in to continue") : "This bot is private — sign in to continue"; }

function showAuthRequired(botName) {
  if (typeof window.clearBlockedChatTurn === "function") window.clearBlockedChatTurn();
  var statusEl = document.getElementById("connectionStatus");
  if (statusEl) {
    statusEl.className = "connection-status disconnected";
    statusEl.style.cursor = "";
    statusEl.onclick = null;
    var statusText = statusEl.querySelector(".connection-text");
    if (statusText) {
      statusText.textContent = (window.i18n && window.i18n.t("chat-private-signin")) || "Private bot — sign in required";
    }
    statusEl.style.display = "flex";
  }
  var login = window.GB_LOGIN_URL || "/login";
  if (statusEl) {
    statusEl.title = gbT("chat-str-sign-in-at", "Sign in at ") + login;
  }
  var privateMsg = chatPrivateSigninMessage();
  // The access probe succeeded. Show a sign-in action in Chat only,
  // leaving other open apps and the transport error panel alone.
  var chat = document.getElementById("chat-app");
  var link = document.getElementById("chatPrivateLogin");
  if (chat && link) {
    link.href = login + "?redirect=" + encodeURIComponent(
      window.location.origin + "/" + encodeURIComponent(botName || "chat")
    );
    link.textContent = privateMsg;
    chat.setAttribute("data-gb-state", "permission");
  } else {
    notify(privateMsg, "error");
  }
  console.warn("[WS] bot '" + botName + "' is private; WebSocket not attempted");
}

function showProbeError(botName) {
  if (typeof window.clearBlockedChatTurn === "function") window.clearBlockedChatTurn();
  var message = "Could not verify bot access";
  var detail = "The server did not respond or returned an invalid response. Bot access is unknown, so chat will not connect automatically.";
  var retryProbe = function () {
    ChatState.botAccess = null;
    updateConnectionStatus("connecting");
    connectWebSocket();
  };
  var statusEl = document.getElementById("connectionStatus");
  if (statusEl) {
    statusEl.className = "connection-status disconnected";
    statusEl.style.display = "flex";
    statusEl.style.cursor = "pointer";
    statusEl.title = (typeof window.gbT === "function" ? window.gbT("chat-retry-connection", "Retry connection") : "Retry connection");
    statusEl.onclick = retryProbe;
    var statusText = statusEl.querySelector(".connection-text");
    if (statusText) statusText.textContent = message + " — click to retry";
  }
  var messages = document.getElementById("messages");
  var loading = messages && messages.querySelector(".gb-state-loading");
  if (loading) {
    loading.className = "gb-state gb-state-error";
    var stateMsg = loading.querySelector(".gb-state-msg");
    if (stateMsg) {
      stateMsg.textContent = detail + " ";
      var link = document.createElement("button");
      link.type = "button";
      link.className = "gb-state-retry";
      link.textContent = (typeof gbT === "function") ? gbT("chat-retry", "Retry") : "Retry";
      link.style.marginLeft = "8px";
      link.onclick = retryProbe;
      stateMsg.appendChild(link);
    }
  } else if (messages && !messages.querySelector(".gb-probe-error")) {
    var box = document.createElement("div");
    box.className = "gb-state gb-state-error gb-probe-error";
    var msg = document.createElement("div");
    msg.className = "gb-state-msg";
    msg.textContent = message + ". " + detail + " ";
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "gb-state-retry";
    retry.textContent = (typeof gbT === "function") ? gbT("chat-retry", "Retry") : "Retry";
    retry.onclick = retryProbe;
    msg.appendChild(retry);
    box.appendChild(msg);
    messages.appendChild(box);
  }
  if (window.GBAppLifecycle) {
    GBAppLifecycle.setState("error", message);
  }
  notify(message + " — chat will not connect until access can be verified", "error");
  console.warn("[WS] bot access probe failed for '" + botName + "'; WebSocket not attempted");
}

function recoverFromUnavailableBot() {
  var fallbackBot = window.__INITIAL_BOT_NAME__ || "default";
  try { localStorage.removeItem("gb_selected_bot"); } catch (e) { window.gbLogError ? gbLogError(e, "recoverFromUnavailableBot") : console.error("recoverFromUnavailableBot", e); }
  try { localStorage.removeItem("gb.chat.session." + (ChatState.botUnavailableFor || ChatState.currentBotName || "")); } catch (e) { window.gbLogError ? gbLogError(e, "recoverFromUnavailableBot") : console.error("recoverFromUnavailableBot", e); }
  ChatState.botUnavailable = false;
  ChatState.botUnavailableFor = null;
  ChatState.botAccess = null;
  ChatState.currentBotName = fallbackBot;
  window.__gbBotFallbackDone = false;
  window.__gbBotFallbackFor = null;
  if (typeof proceedWithChatInit === "function") {
    proceedWithChatInit();
  }
}

function showBotUnavailable(botName) {
  var missingBot = botName || ChatState.botUnavailableFor || ChatState.currentBotName || "default";
  ChatState.botUnavailable = true;
  ChatState.botUnavailableFor = missingBot;
  var message = 'Bot "' + missingBot + '" was not found';
  var statusEl = document.getElementById("connectionStatus");
  if (statusEl) {
    statusEl.className = "connection-status disconnected";
    statusEl.style.display = "flex";
    statusEl.style.cursor = "pointer";
    statusEl.title = (typeof window.gbT === "function" ? window.gbT("chat-open-default-bot", "Open the default bot") : "Open the default bot");
    statusEl.onclick = function () { recoverFromUnavailableBot(); };
    var statusText = statusEl.querySelector(".connection-text");
    if (statusText) statusText.textContent = message + " — open the default bot";
  }
  var messages = document.getElementById("messages");
  var loading = messages && messages.querySelector(".gb-state-loading");
  if (loading) {
    loading.className = "gb-state gb-state-error";
    var stateMsg = loading.querySelector(".gb-state-msg");
    if (stateMsg) {
      stateMsg.textContent = message + ". ";
      var link = document.createElement("a");
      link.href = "#";
      link.textContent = (typeof window.gbT === "function" ? window.gbT("chat-open-default-bot-arrow", "Open the default bot →") : "Open the default bot →");
      link.onclick = function (e) { if (e && e.preventDefault) e.preventDefault(); recoverFromUnavailableBot(); };
      stateMsg.appendChild(link);
    }
  }
  if (window.GBAppLifecycle) GBAppLifecycle.setState("error", message);
  notify(message + " — open the default bot", "error");
  console.warn("[WS] bot '" + missingBot + "' does not exist; no socket dialled");
}

var chatDialSeq = 0;
var CHAT_CONNECT_TIMEOUT_MS = 12000;

function clearChatConnectTimeout() {
  if (ChatState.wsConnectTimeout) { clearTimeout(ChatState.wsConnectTimeout); ChatState.wsConnectTimeout = null; }
}

