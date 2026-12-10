"use strict";

/* #3289 — connect a provider in the conversation instead of handing off.
 *
 * `integrations.connect.start` explains a provider and offers
 * `app://integrations?provider=<id>`; that link used to become only an "Open in
 * app" button, so answering "connect Zendesk" meant leaving chat. The card
 * below carries the provider id into the message, reads that provider from the
 * same catalogue the Integrations app reads (`auth.fields`) and asks
 * `chat/modules/72_surface_forms.js` to lay the fields out with the module that
 * already renders in-chat forms — no second provider form. Submitting posts the
 * app's own body to the app's own route, resolved server-side by
 * `GET /api/apps/integrations/context`; secrets go from a `type=password` input
 * straight to the connection control plane, never through the WebSocket.
 */
var CONNECT_SLUG = /^[A-Za-z0-9._-]{1,64}$/;
var CONNECT_KINDS = { api_key: 1, basic: 1, token: 1, access_key: 1, oauth2: 1, protocol: 1 };
var CONNECT_LOAD_FAILED = {
  workspace: ["chat-connect-no-workspace",
    "There is no workspace with an active bot yet, so the credential has nowhere to go."],
  catalogue: ["chat-connect-unavailable",
    "The integration catalogue did not respond. Open the Integrations app to continue."],
};
var connectWorkspace = null;
var connectWaits = 0;
var connectResumeInsertedFor = "";

/* #3289 — the pending provider survives a reload and the OAuth return.
 * Session storage is the only store that a same-tab redirect keeps and a
 * private window can safely deny, so every access is guarded. `step` records
 * how far setup got; `original_request` lets the same turn continue instead
 * of asking the user to repeat what they wanted. */
var CONNECT_PENDING_KEY = "gb_connect_pending";
var CONNECT_PENDING_MAX_AGE = 30 * 60 * 1000;

function connectPendingRead() {
  try {
    var raw = window.sessionStorage.getItem(CONNECT_PENDING_KEY);
    if (!raw) return null;
    var state = JSON.parse(raw);
    if (!state || !state.provider_id) return null;
    if (state.started_at && Date.now() - state.started_at > CONNECT_PENDING_MAX_AGE) {
      window.sessionStorage.removeItem(CONNECT_PENDING_KEY);
      return null;
    }
    return state;
  } catch (error) {
    return null;
  }
}

function connectPendingWrite(state) {
  try {
    window.sessionStorage.setItem(CONNECT_PENDING_KEY, JSON.stringify(state));
  } catch (error) {
    /* Private browsing and restricted frames may deny session storage. */
  }
}

function connectPendingPatch(patch) {
  var state = connectPendingRead() || {};
  Object.keys(patch || {}).forEach(function (key) { state[key] = patch[key]; });
  connectPendingWrite(state);
}

function connectPendingClear() {
  connectResumeInsertedFor = "";
  try {
    window.sessionStorage.removeItem(CONNECT_PENDING_KEY);
  } catch (error) {
    /* Nothing to clear when storage is unavailable. */
  }
}

function connectOriginalRequest() {
  try {
    var payload = window.ChatState && window.ChatState.lastUserTurnPayload;
    if (payload && typeof payload.content === "string" && payload.content.trim()) {
      return payload.content.trim();
    }
  } catch (error) {
    /* A missing chat state only means the request text is unavailable. */
  }
  return "";
}

window.gbConnectPending = {
  read: connectPendingRead,
  write: connectPendingWrite,
  patch: connectPendingPatch,
  clear: connectPendingClear,
};

function connectText(key, fallback, params) {
  var text = typeof gbT === "function" ? gbT(key, fallback, params) : fallback;
  if (params && typeof params === "object") {
    Object.keys(params).forEach(function (name) {
      text = String(text).replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
  }
  return text;
}

function connectApi(path, init) {
  var options = init || {};
  var headers = { Accept: "application/json" };
  try {
    var token = typeof window.getChatAccessToken === "function" ? window.getChatAccessToken() : "";
    if (!token) token = sessionStorage.getItem("gb-access-token") || "";
    if (token) headers.Authorization = "Bearer " + token;
  } catch (error) {   }
  if (options.body !== undefined) {
    headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(options.body);
  }
  options.headers = headers;
  return fetch(path, options).then(function (response) {
    return response.text().then(function (text) {
      var data = null;
      try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
      return { ok: response.ok, status: response.status, data: data };
    });
  });
}

function connectNotify(card, text) {
  var body = card.querySelector("[data-gb-connect-body]");
  if (!body) return;
  body.textContent = "";
  var line = document.createElement("p");
  line.className = "surface-help";
  line.textContent = text || "";
  body.appendChild(line);
}

function connectCardHtml(params) {
  var slug = params && typeof params.provider === "string" ? params.provider.trim() : "";
  if (!CONNECT_SLUG.test(slug)) return "";
  var title = connectText("chat-connect-title", "Connect an integration");
  setTimeout(function () { hydrateConnects(); }, 0);
  return '<section class="surface-card" data-gb-connect="' + escapeHtml(slug) +
    '" aria-label="' + escapeHtml(title) + '"><header class="surface-head"><h3>' + escapeHtml(title) +
    "</h3></header>" +
    '<div class="surface-body" data-gb-connect-body><p class="surface-help">' +
    escapeHtml(connectText("chat-connect-loading", "Loading the provider's fields…")) + "</p></div>" +
    '<p class="surface-help" data-gb-connect-status role="status" aria-live="polite" aria-atomic="true" hidden></p>' +
    "</section>";
}

function hydrateConnectCard(card) {
  if (!card || card.getAttribute("data-gb-connect-state")) return;
  var slug = card.getAttribute("data-gb-connect") || "";
  if (!CONNECT_SLUG.test(slug) || card.getAttribute("data-gb-connect-busy")) return;
  var connected = card.getAttribute("data-gb-connect-connected");
  if (connected) {
    card.setAttribute("data-gb-connect-state", "connected");
    connectNotify(card, connected);
    return;
  }
  card.setAttribute("data-gb-connect-busy", "1");
  var workspace = connectWorkspace
    ? Promise.resolve(connectWorkspace)
    : connectApi("/api/apps/integrations/context").then(function (result) {
      if (!result.ok || !result.data || !result.data.connections_url) throw new Error("workspace");
      connectWorkspace = result.data;
      return connectWorkspace;
    });
  Promise.all([connectApi("/api/apps/integrations/catalog/" + encodeURIComponent(slug)), workspace])
    .then(function (results) {
      card.removeAttribute("data-gb-connect-busy");
      if (!card.isConnected) return;
      var ws = results[1] || {};
      /* #3289 — the role gate runs before any field is built. A member who
       * cannot manage integrations reads the refusal here instead of typing
       * a secret and discovering the 403 on submit. */
      if (ws.can_connect === false) {
        card.setAttribute("data-gb-connect-state", "forbidden");
        connectPendingClear();
        connectNotify(card, connectText("chat-connect-forbidden-role",
          "Your role ({ $role }) cannot connect integrations in this workspace. Ask an administrator.",
          { role: String(ws.role || "member") }));
        return;
      }
      var renderer = window.SurfaceRenderer;
      if (!renderer || typeof renderer.connectProfile !== "function" ||
          typeof renderer.renderConnect !== "function" || typeof renderer.renderConnectOAuth !== "function" ||
          !window.GBConnectFlow) {
        /* The deferred forms module has not run yet: retry a few times, and
         * keep the card shell so the "Open in app" button still works. */
        if (connectWaits < 60) {
          connectWaits += 1;
          setTimeout(function () { hydrateConnects(); }, 250);
        }
        return;
      }
      var profile = renderer.connectProfile(results[0].ok ? results[0].data : null, slug);
      var pending = connectPendingRead();
      if (!pending || pending.provider_id !== slug) {
        connectPendingWrite({
          provider_id: slug,
          bot_id: String(ws.bot_id || ""),
          step: profile.method === "oauth2" ? "oauth" : "form",
          original_request: connectOriginalRequest(),
          started_at: Date.now(),
        });
      } else {
        connectPendingPatch({ bot_id: String(ws.bot_id || pending.bot_id || "") });
      }
      var heading = card.querySelector(".surface-head h3");
      if (heading) heading.textContent = connectText("chat-connect-title-name", "Connect { $name }", { name: profile.name });
      if (!CONNECT_KINDS[profile.method] || (!profile.fields.length && profile.method !== "oauth2")) {
        card.setAttribute("data-gb-connect-state", "unsupported");
        connectNotify(card, connectText("chat-connect-unsupported",
          "This provider cannot be connected from chat yet. Open the Integrations app for its setup."));
      } else if (profile.method === "oauth2" && !profile.fields.length) {
        card.setAttribute("data-gb-connect-state", "ready");
        renderer.renderConnectOAuth(card, profile, ws);
      } else {
        card.setAttribute("data-gb-connect-state", "ready");
        renderer.renderConnect(card, profile, ws);
      }
    }).catch(function (error) {
      card.removeAttribute("data-gb-connect-busy");
      if (!card.isConnected) return;
      card.setAttribute("data-gb-connect-state", "failed");
      var known = CONNECT_LOAD_FAILED[error && error.message === "workspace" ? "workspace" : "catalogue"];
      connectNotify(card, connectText(known[0], known[1]));
    });
}

/* Called by chat-render and by the observer below. Safe to call twice. */
function hydrateConnects(root) {
  var scope = root && typeof root.querySelectorAll === "function" ? root
    : document.getElementById("messages") || document;
  if (!scope || typeof scope.querySelectorAll !== "function") return;
  scope.querySelectorAll("[data-gb-connect]:not([data-gb-connect-state]):not([data-gb-connect-busy])")
    .forEach(hydrateConnectCard);
}

function connectCardSelector(providerId) {
  return '[data-gb-connect="' + String(providerId || "") + '"]';
}

/* Appends one card for a pending setup. A plain reload uses the chat message
 * pipeline so the virtual history owns the node; the OAuth status card is a
 * one-shot wrapper because it does not carry a form. */
function connectResumeCard(pending, connectedText) {
  var host = document.getElementById("messages");
  if (!host) return null;
  if (!connectedText && typeof window.addMessage === "function" &&
      window.WindowManager && typeof window.openDeepLink === "function") {
    var cs = window.ChatState;
    var previous = cs && cs.suppressPersist;
    if (cs) cs.suppressPersist = true;
    try {
      window.addMessage("bot", "Connect integration: app://integrations?provider=" +
        String(pending.provider_id || ""));
    } finally {
      if (cs) cs.suppressPersist = previous;
    }
    return null;
  }
  var wrapper = document.createElement("div");
  wrapper.className = "gb-connect-resume";
  wrapper.innerHTML = connectCardHtml({ provider: pending.provider_id });
  var card = wrapper.querySelector("[data-gb-connect]");
  if (connectedText && card) card.setAttribute("data-gb-connect-connected", connectedText);
  host.appendChild(wrapper);
  hydrateConnects(host);
  return wrapper;
}

function connectContinuationText(pending, name, status) {
  var original = pending && pending.original_request ? String(pending.original_request).trim() : "";
  if (original) {
    return connectText("chat-connect-continue",
      "The { $name } connection is ready (verification: { $status }). Continue my original request: { $request }",
      { name: name, status: status, request: original });
  }
  return connectText("chat-connect-continue-plain",
    "The { $name } connection is ready (verification: { $status }). Continue with the next step.",
    { name: name, status: status });
}

/* #3289 — send the original request once setup succeeded, so the card is not
 * a dead end and the user never repeats the turn. Wait for the WebSocket and
 * an idle turn instead of stealing a reply that is still streaming. */
function sendConnectContinuation(pending, name, status, onSent, attempt) {
  attempt = attempt || 0;
  var cs = window.ChatState;
  var ready = typeof window.sendMessage === "function" && document.getElementById("messageInput");
  var busy = cs && (cs.isStreaming || cs.pendingResponseAt);
  if ((!ready || !cs || !cs.currentSessionId || busy) && attempt < 60) {
    setTimeout(function () {
      sendConnectContinuation(pending, name, status, onSent, attempt + 1);
    }, 500);
    return;
  }
  try {
    if (typeof window.sendMessage === "function") {
      window.sendMessage(connectContinuationText(pending, name, status));
      if (typeof onSent === "function") onSent();
    }
  } catch (error) {
    /* The pending state stays so a reload can try again. */
  }
}

function resumePendingConnect(attempt) {
  attempt = attempt || 0;
  if (attempt > 40) return;
  if (typeof connectOAuthResumeProvider !== "undefined" && connectOAuthResumeProvider) return;
  var pending = connectPendingRead();
  if (!pending) return;
  var host = document.getElementById("messages");
  if (!host) {
    setTimeout(function () { resumePendingConnect(attempt + 1); }, 500);
    return;
  }
  var selector = connectCardSelector(pending.provider_id);
  var cards = document.querySelectorAll(selector);
  /* Give history a moment to restore its own copy first, then insert once. */
  if (!cards.length && attempt >= 10 && connectResumeInsertedFor !== pending.provider_id) {
    connectResumeInsertedFor = pending.provider_id;
    connectResumeCard(pending, "");
  }
  hydrateConnects(host);
  setTimeout(function () { resumePendingConnect(attempt + 1); }, 500);
}

function scheduleOAuthResume(providerId, attempt) {
  attempt = attempt || 0;
  if (attempt > 60) return;
  var pending = connectPendingRead();
  if (!pending || String(pending.provider_id || "") !== String(providerId || "")) return;
  if (!document.getElementById("messages") || !document.getElementById("messageInput")) {
    setTimeout(function () { scheduleOAuthResume(providerId, attempt + 1); }, 500);
    return;
  }
  if (!document.querySelector(connectCardSelector(providerId) + "[data-gb-connect-connected]")) {
    connectResumeCard(pending, connectText("chat-oauth-connected", "Provider connected successfully."));
  }
  connectPendingPatch({ step: "connected", oauth_status: "connected" });
  sendConnectContinuation(pending, providerId, connectText("chat-connected-status", "connected"), function () {
    connectPendingClear();
  });
}

function schedulePendingConnectResume() {
  if (typeof connectOAuthResumeProvider !== "undefined" && connectOAuthResumeProvider) return;
  resumePendingConnect(0);
}

if (typeof document !== "undefined") {
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () {
      setTimeout(schedulePendingConnectResume, 250);
    });
  } else {
    setTimeout(schedulePendingConnectResume, 250);
  }
  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    window.addEventListener("load", function () { setTimeout(schedulePendingConnectResume, 400); });
  }
}

(function observeConnectCards() {
  if (typeof document === "undefined" || !document.body) return;
  if (typeof document.querySelectorAll !== "function") return;
  if (typeof window.MutationObserver !== "function") return;
  var pending = null;
  new window.MutationObserver(function () {
    if (pending) return;
    pending = setTimeout(function () {
      pending = null;
      hydrateConnects();
    }, 150);
  }).observe(document.body, { childList: true, subtree: true });
  hydrateConnects();
})();
