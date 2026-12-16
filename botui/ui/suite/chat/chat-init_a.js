"use strict";

function isMobileShell() {
  return !!window.__GB_MOBILE_SERVER_ORIGIN__;
}

function isLocalDesktopShell() {
  return (
    !isMobileShell() &&
    (
      !!(window.__TAURI__ || window.__TAURI_INTERNALS__) ||
      !!(
        window.productConfig &&
        (window.productConfig.shell_mode === true ||
          window.productConfig.edition === "os")
      )
    )
  );
}

function proceedWithChatInit() {
  try {
    if (ChatState.ws) {
      ChatState.ws.onclose = null;
      ChatState.ws.onerror = null;
      ChatState.ws.onmessage = null;
      ChatState.ws.close();
    }
  } catch (e) { window.gbLogError ? gbLogError(e, "proceedWithChatInit") : console.error("proceedWithChatInit", e); }

  var botName = (typeof window.GBResolveActiveBot === "function")
    ? window.GBResolveActiveBot()
    : (window.__INITIAL_BOT_NAME__ || "default");
  var requestedBot = readRequestedBot();
  if (requestedBot && requestedBot !== botName) {
    botName = requestedBot;
    ChatState.currentBotName = botName;
  }
  if (ChatState.botUnavailableFor && ChatState.botUnavailableFor !== botName) {
    ChatState.botUnavailable = false;
    ChatState.botUnavailableFor = null;
  }
  if (window.__gbBotFallbackFor && window.__gbBotFallbackFor !== botName) {
    window.__gbBotFallbackDone = false;
    window.__gbBotFallbackFor = null;
  }
  ChatState.botAccess = null;
  var storageKey = "gb_chat_" + botName;
  var requestedSession = readRequestedSession();
  if (!requestedSession) {
    try {
      if (sessionStorage.getItem("gb:new-conversation") === "1") {
        sessionStorage.removeItem("gb:new-conversation");
        localStorage.removeItem("gb.chat.session." + botName);
      }
    } catch (e) {   }
  }
  // A persisted chat session id is never resumed before /api/auth: it may
  // belong to the previous account on this browser profile. The server
  // resolves the signed-in user's own recent session, and the identity-scoped
  // record is verified afterwards (#3572 marker).

  try {
    var qs = new URLSearchParams(window.location.search);
    if (qs.get("vibe") !== null || qs.get("run_id") !== null) {
      var vibeBare = !qs.get("vibe") && !qs.get("run_id");
      var vibeClosed = false;
      try {
        vibeClosed = vibeBare &&
          localStorage.getItem("gb.vibe.closed") === "1";
      } catch (e2) {   }
      if (!vibeClosed) {
        if (window.VibeB) {
          window.VibeB.open({
            project: qs.get("vibe") || "",
            run_id: qs.get("run_id") || ""
          });
        } else {
          sessionStorage.setItem("gb_vibe_deeplink", window.location.search);
        }
      }
    }
  } catch (e) {   }

  function clearStaleChatAuthTokens() {
    var lsKeys = ["gb-access-token", "management_token", "token", "id_token", "gb_token",
      "management_email", "management_name", "management_is_admin", "gb-refresh-token"];
    var ssKeys = ["gb-access-token", "token", "id_token", "gb_token", "gb-refresh-token"];
    lsKeys.forEach(function (k) { try { localStorage.removeItem(k); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); } });
    ssKeys.forEach(function (k) { try { sessionStorage.removeItem(k); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); } });
    if (window.GBSecurity && window.GBSecurity.clearTokens) {
      try { window.GBSecurity.clearTokens(); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
    }
  }

  try {
    var u = new URL(window.location.href);
    var urlTok = u.searchParams.get("token");
    if (urlTok) {
      u.searchParams.delete("token");
      window.history.replaceState({}, "", u.pathname + u.search + u.hash);
      try { localStorage.removeItem("gb-access-token"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      try { localStorage.removeItem("management_token"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      try { localStorage.removeItem("token"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      try { localStorage.removeItem("id_token"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      try { localStorage.removeItem("gb_token"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      if (window.GBSecurity && window.GBSecurity.setTokens) {
        window.GBSecurity.setTokens(urlTok, sessionStorage.getItem("gb-refresh-token"), null, true);
      } else {
        try { sessionStorage.setItem("gb-access-token", urlTok); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      }
      if (isMobileShell()) {
        // The mobile WebView has no persistent sessionStorage between launches,
        // so keep a copy in localStorage. The login page and the next boot
        // restore it; logout clears it explicitly.
        try { localStorage.setItem("gb-access-token", urlTok); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      }
    } else {
      var legacyPersisted =
        (function () { try { return localStorage.getItem("gb-access-token"); } catch (e) { return ""; } })() ||
        (function () { try { return localStorage.getItem("management_token"); } catch (e) { return ""; } })() ||
        (function () { try { return localStorage.getItem("token"); } catch (e) { return ""; } })() ||
        (function () { try { return localStorage.getItem("id_token"); } catch (e) { return ""; } })() ||
        (function () { try { return localStorage.getItem("gb_token"); } catch (e) { return ""; } })();
      if (legacyPersisted) {
        var hasTransient = !!((window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
          (function () { try { return sessionStorage.getItem("gb-access-token"); } catch (e) { return ""; } })());
        if (!hasTransient) {
          if (window.GBSecurity && window.GBSecurity.setTokens) {
            window.GBSecurity.setTokens(legacyPersisted, sessionStorage.getItem("gb-refresh-token"), null, true);
          } else {
            try { sessionStorage.setItem("gb-access-token", legacyPersisted); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
          }
        }
        ["gb-access-token", "management_token", "token", "id_token", "gb_token"].forEach(function (k) {
          if (isMobileShell() && k === "gb-access-token") { return; }
          try { localStorage.removeItem(k); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
        });
      }
    }
  } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }

  var authUrl = "/api/auth?bot_name=" + encodeURIComponent(botName);
  // Never forward a client-supplied session id: a persisted id from the
  // previous account used to come back as the new account's session (#UAT).

  var authHeaders = {};
  var gbToken = null;
  if (window.getGBAccessToken) {
    gbToken = window.getGBAccessToken();
  } else if (window.GBSecurity && window.GBSecurity.getToken) {
    gbToken = window.GBSecurity.getToken();
  } else {
    try { gbToken = sessionStorage.getItem("gb-access-token"); } catch (e) { gbToken = null; }
  }
  if (gbToken) authHeaders["Authorization"] = "Bearer " + gbToken;

  fetch(authUrl, { headers: authHeaders })
    .then(function (response) { return response.json(); })
    .then(function (auth) {
      if (!auth.is_authenticated && auth.status !== "authenticated" && gbToken && !window.__BOT_IS_PUBLIC__) {
        if (isLocalDesktopShell()) {
          console.warn("[chat] session could not be verified; staying in the local desktop shell");
        } else {
          clearStaleChatAuthTokens();
          var loginUrl = window.GB_LOGIN_URL || "/login";
          window.location.href = loginUrl + "?redirect=" + encodeURIComponent(window.location.href);
          return;
        }
      }
      window.__gbChatInitRetries = 0;
      ChatState.currentUserId = auth.user_id;
      ChatState.currentSessionId = auth.session_id;
      ChatState.currentBotId = auth.bot_id || "default";
      ChatState.currentBotName = botName;
      if (auth.bot_id === "00000000-0000-0000-0000-000000000000") {
        var fallbackBot = window.__INITIAL_BOT_NAME__ || "default";
        try { localStorage.removeItem("gb_selected_bot"); } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
        var canFallback = (!window.__gbBotFallbackDone || window.__gbBotFallbackFor !== botName) &&
          botName !== fallbackBot;
        if (canFallback) {
          window.__gbBotFallbackDone = true;
          window.__gbBotFallbackFor = botName;
          notify('Bot "' + botName + '" was not found — opening ' + fallbackBot, "error");
          ChatState.currentBotName = fallbackBot;
          setTimeout(proceedWithChatInit, 0);
          return;
        }
        showBotUnavailable(botName);
        return;
      }
      ChatState.botUnavailable = false;
      ChatState.botUnavailableFor = null;
      window.__gbBotFallbackDone = false;
      window.__gbBotFallbackFor = null;
      try {
        localStorage.setItem(storageKey, JSON.stringify({ user_id: auth.user_id }));
      } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      // Re-scope the persisted session id to the identity /api/auth just
      // returned. A record owned by another account (or still carrying the
      // previous marker before the auth refresh) is discarded with its cached
      // history, so it can never become a request for this account.
      if (window.GBSessionIsolation &&
          typeof window.GBSessionIsolation.readChatSession === "function") {
        var scopedSession = window.GBSessionIsolation.readChatSession(botName);
        if (scopedSession && scopedSession !== auth.session_id) {
          window.GBSessionIsolation.forgetChatSession(botName);
        }
        window.GBSessionIsolation.writeChatSession(
          botName,
          auth.session_id,
          auth.user_id,
        );
      } else {
        try {
          localStorage.setItem("gb.chat.session." + botName, auth.session_id);
        } catch (e) { window.gbLogError ? gbLogError(e, "clearStaleChatAuthTokens") : console.error("clearStaleChatAuthTokens", e); }
      }

      window.dispatchEvent(new CustomEvent("gb-chat-session-changed", {
        detail: { session_id: auth.session_id },
      }));

      var readyToConnect = auth.session_id
        ? loadSessionHistory(auth.session_id, true)
        : Promise.resolve();
      readyToConnect.then(function () {

      fetch("/api/bot/public?bot_name=" + encodeURIComponent(botName))
        .then(function (r) { return r.json(); })
        .then(function (cfg) {
          var isPub = cfg.is_public === "true" || cfg.is_public === true;
          var isAuth = window.GBSecurity && window.GBSecurity.isAuthenticated && window.GBSecurity.isAuthenticated();
          /* A cookie-only session (login domain, no localStorage token) was
           * verified by /api/auth at boot; the HttpOnly cookie authenticates
           * this request and the WebSocket handshake too. */
          if (!isAuth && window.__GB_COOKIE_SESSION__ === true) isAuth = true;
          if (!isPub && !isAuth) {
            if (isLocalDesktopShell() || (!isMobileShell() && botName === "default")) {
              console.warn("[chat] bot access could not be verified; staying in the local desktop shell");
            } else {
              window.location.href = (window.GB_LOGIN_URL || "/login") + "?redirect=" + encodeURIComponent(window.location.href);
              return;
            }
          }
          if (isPub) window.__BOT_IS_PUBLIC__ = true;
          connectWebSocket();
        })
        .catch(function () { connectWebSocket(); });

      });
    })
    .catch(function () {
      notify("Failed to connect to chat server", "error", { reconnect: true });
      var retries = Number(window.__gbChatInitRetries || 0);
      if (retries >= 20) return;  
      window.__gbChatInitRetries = retries + 1;
      setTimeout(proceedWithChatInit, 3000);
    });
}

var gbFocusQueued = false;
function gbScheduleComposerFocus() {
  if (gbFocusQueued) return;
  gbFocusQueued = true;
  if (window.gbIdle) window.gbIdle(gbApplyComposerFocus);
  else setTimeout(gbApplyComposerFocus, 1);
}
function gbApplyComposerFocus() {
  gbFocusQueued = false;
  var input = document.getElementById("messageInput");
  if (!input || !input.isConnected) return;
  var active = document.activeElement;
  var typingElsewhere = active && active !== document.body && active !== input &&
    (active.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(active.tagName));
  if (typingElsewhere) return;
  input.focus({ preventScroll: true });
}

function applyDeepLinkMessage() {
  try {
    var msg = "";
    if (window.__gbAppParams__ && window.__gbAppParams__.message) {
      msg = String(window.__gbAppParams__.message);
      delete window.__gbAppParams__.message;
    } else {
      msg = new URLSearchParams(window.location.search).get("message") || "";
    }
    if (!msg) return;
    var input = document.getElementById("messageInput");
    if (input) {
      input.value = msg;
      gbScheduleComposerFocus();
    }
  } catch (e) {   }
}

(function ensureDeepLinkApplies() {
  var applied = false;
  function tryApply() {
    if (applied) return;
    var input = document.getElementById("messageInput");
    if (!input) return;
    var msg = "";
    try {
      if (window.__gbAppParams__ && window.__gbAppParams__.message) {
        msg = String(window.__gbAppParams__.message);
      } else {
        msg = new URLSearchParams(window.location.search).get("message") || "";
      }
    } catch (e) { msg = ""; }
    if (!msg) { applied = true; return; }
    input.value = msg;
    gbScheduleComposerFocus();
    if (window.__gbAppParams__) delete window.__gbAppParams__.message;
    applied = true;
  }
  var tries = 0;
  var iv = setInterval(function () {
    tryApply();
    if (applied || ++tries > 20) clearInterval(iv);
  }, 150);
  document.addEventListener("gb:deep-link", function (e) {
    var detail = e.detail || {};
    if (String(detail.appId) === "chat") {
      applied = false;
      tryApply();
    }
  });
  tryApply();
})();

function autoFocusInput() {
  setTimeout(function() {
    gbScheduleComposerFocus();
    applyDeepLinkMessage();
  }, 500);
}

function refocusComposerAfterLayoutChange() {
  setTimeout(gbScheduleComposerFocus, 120);
}

