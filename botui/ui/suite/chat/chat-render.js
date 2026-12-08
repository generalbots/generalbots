"use strict";

/* OAuth callbacks return here with a provider marker. Consume it once so a
 * completed flow cannot be resumed accidentally by a later chat visit. */
function clearOAuthResumeState() {
  if (typeof window === "undefined" || !window.location) return;
  var params = new URLSearchParams(window.location.search || "");
  var providerId = params.get("gb_oauth_resume");
  if (!providerId) return;
  var status = params.get("gb_oauth_status");
  try {
    var raw = window.sessionStorage.getItem("gb_oauth_resume");
    var state = raw ? JSON.parse(raw) : null;
    if (state && String(state.provider_id || "") === providerId) {
      window.sessionStorage.removeItem("gb_oauth_resume");
    }
  } catch (error) {
    /* Storage may be unavailable or contain malformed stale data. */
  }
  if (window.history && typeof window.history.replaceState === "function") {
    params.delete("gb_oauth_resume");
    params.delete("gb_oauth_status");
    var query = params.toString();
    window.history.replaceState({}, document.title, window.location.pathname + (query ? "?" + query : "") + window.location.hash);
  }
  if ((status === "connected" || status === "error") && typeof document !== "undefined" && document.body) {
    var banner = document.createElement("div");
    banner.className = "surface-help gb-oauth-status";
    banner.setAttribute("role", "status");
    if (status === "connected") {
      banner.textContent = connectText("chat-oauth-connected", "Provider connected successfully.");
    } else {
      var notCompleted = connectText("chat-oauth-not-completed", "Provider connection was not completed.");
      /* The retry link continues the sentence on the same line. */
      banner.textContent = notCompleted + " ";
      var retry = document.createElement("a");
      retry.href = "/integrations";
      retry.textContent = connectText("chat-oauth-retry", "Try again");
      banner.appendChild(retry);
    }
    document.body.insertBefore(banner, document.body.firstChild);
  }
}

clearOAuthResumeState();

function renderMentionInMessage(content) {
  return content.replace(/@(\w+):([^\s]+)/g, function (match, type, name) {
    var entityType = EntityTypes[type.toLowerCase()];
    if (entityType) {
      return '<span class="mention-tag" role="link" tabindex="0" data-type="' + type + '" data-name="' + escapeHtml(name) + '">' +
        '<span class="mention-icon">' + entityType.icon + "</span>" +
        '<span class="mention-text">@' + type + ":" + escapeHtml(name) + "</span>" +
        "</span>";
    }
    return match;
  });
}

function enrichMentionIds(container) {
  if (!container || !Array.isArray(ChatState.selectedMentions)) return;
  var pool = ChatState.selectedMentions.filter(function (m) {
    return (m.kind === "contact" || m.kind === "person") && m.id;
  });
  container.querySelectorAll(".mention-tag[data-type]").forEach(function (tag) {
    var kind = (tag.getAttribute("data-type") || "").toLowerCase();
    if (kind !== "contact" && kind !== "person") return;
    for (var i = 0; i < pool.length; i++) {
      if (pool[i].kind === kind) {
        tag.setAttribute("data-id", String(pool[i].id));
        pool.splice(i, 1);
        return;
      }
    }
  });
}

function stripThinkTags(content) {
  return content.replace(/<think>[\s\S]*?(?:<\/think>|$)/gi, "");
}

function stripReasoningPrefix(content) {
  var htmlStart = content.search(/<[a-zA-Z]/);
  if (htmlStart > 0) {
    return content.substring(htmlStart);
  }
  return content;
}

function stripSectorInfo(content) {
  var c = content.replace(/[-–—]\s*(Setor|Departamento|Cargo|Se[cç]ão|Enfermaria|Administra[çc][aã]o)\s*[^.<>]*/gi, "");
  return c.replace(/Ramal(\d)/g, "Ramal $1");
}

function stripMarkdownBlocks(content) {
  var cleanContent = stripThinkTags(content);
  cleanContent = stripReasoningPrefix(cleanContent);
  cleanContent = stripSectorInfo(cleanContent);
  cleanContent = cleanContent.replace(/(^|\n)```(?:markdown|md|text|plain)\s*\n([\s\S]*?)\n?```\s*(\n|$)/gi, "$1$2$3");
  cleanContent = cleanContent
    .replace(/^```(?:(?:html|xml|markdown|md|text|plain)\s*\n|\n)/i, "")
    .replace(/\n?```\s*$/i, "");
  var hasHtmlTags = /<\/?[a-zA-Z][^>]*>|<!--|-->/i.test(cleanContent);
  if (hasHtmlTags) {
    cleanContent = stripSectorInfo(cleanContent);
    return cleanContent;
  }
  var htmlMatch = cleanContent.match(/^```(?:html|xml|markdown|md|text|plain)?\s*\n([\s\S]+?)\n?```$/i);
  if (htmlMatch) return htmlMatch[1];
  return cleanContent;
}

function stripLiveArtifactBlock(content) {
  var text = String(content || "");
  if (window.GBLiveArtifact && typeof window.GBLiveArtifact.strip === "function") {
    return window.GBLiveArtifact.strip(text);
  }
  if (/^\s*<svg[\s>][\s\S]*<\/svg>\s*$/i.test(text)) return "";
  if (/^\s*<svg[\s>]/i.test(text) && text.indexOf("```") < 0) return "";
  if (/^\s*&lt;\s*svg[\s>]/i.test(text) && text.indexOf("```") < 0) return "";
  return text
    .replace(/```(?:svg|html|htm|xml)\s*\n[\s\S]*?```\s*/gi, "")
    .replace(/```(?:svg|html|htm|xml)\s*\n[\s\S]*$/i, "")
    .trim();
}

function renderThinkingSection(reasoning) {
  if (!reasoning || reasoning.trim() === "") return "";
  var safeReasoning = escapeHtml(reasoning);
  return '<details class="thinking-section">' +
    '<summary><span class="thinking-summary-icon">\u{1F9E0}</span> Thinking</summary>' +
    '<div class="thinking-content">' + safeReasoning + '</div>' +
    '</details>';
}


function renderInlineMarkdown(html) {
  if (!html) return html;
  var out = html.replace(
    /\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g,
    '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>'
  );
  out = out.replace(/\*\*([^*<>]+)\*\*/g, "<strong>$1</strong>");
  return out;
}

function convertNumberedLists(html) {
  var lines = html.split('\n');
  var result = [];
  var group = null;

  for (var i = 0; i < lines.length; i++) {
    var trimmed = lines[i].trim();
    var m = trimmed.match(/^(\d+)\.\s+([\s\S]*)/);

    if (m) {
      if (!group) group = [];
      group.push({ num: parseInt(m[1], 10), content: m[2] });
    } else {
      if (group) {
        if (group.length >= 2) flushGroup();
        else result.push(group.map(function(g) { return g.num + '. ' + g.content; }).join('\n'));
        group = null;
      }
      result.push(lines[i]);
    }
  }
  if (group) {
    if (group.length >= 2) flushGroup();
    else result.push(group.map(function(g) { return g.num + '. ' + g.content; }).join('\n'));
  }

  function flushGroup() {
    var startAttr = group[0].num !== 1 ? ' start="' + group[0].num + '"' : '';
    var lis = group.map(function(it) { return '<li>' + it.content.trim() + '</li>'; }).join('');
    result.push('<ol' + startAttr + '>' + lis + '</ol>');
  }

  return result.join('\n');
}

function parseDeepLinkParams(query) {
  var params = {};
  if (!query) return params;
  query.split("&").forEach(function (pair) {
    var kv = pair.split("=");
    if (kv[0]) params[decodeURIComponent(kv[0])] = decodeURIComponent(kv[1] || "");
  });
  return params;
}

var deepLinkCatalog = null;
(function loadDeepLinkCatalog() {
  if (typeof window.fetch !== "function") return;
  window.fetch("/api/apps/catalog")
    .then(function (response) { return response.ok ? response.json() : null; })
    .then(function (data) {
      if (!data || !Array.isArray(data.apps)) return;
      var catalog = {};
      data.apps.forEach(function (app) {
        if (!app || !app.id) return;
        catalog[app.id] = (Array.isArray(app.deep_link_params) ? app.deep_link_params : [])
          .map(function (param) { return param && param.key; })
          .filter(Boolean);
      });
      deepLinkCatalog = catalog;
    })
    .catch(function () {   });
})();

function deepLinkTargetIsReal(appId, params) {
  params = params || {};
  var hasParams = Object.keys(params).length > 0;
  var declared = null;
  if (deepLinkCatalog) {
    if (!Object.prototype.hasOwnProperty.call(deepLinkCatalog, appId)) return false;
    declared = deepLinkCatalog[appId];
  } else {
    var registry = window.APPS_REGISTRY;
    var app = null;
    if (Array.isArray(registry) && registry.length) {
      registry.some(function (candidate) {
        if (candidate && candidate.id === appId) { app = candidate; return true; }
        return false;
      });
      if (!app) return false;
      declared = Array.isArray(app.deep_link_params) ? app.deep_link_params
        .map(function (param) { return param && param.key; }).filter(Boolean) : null;
    } else if (window.APP_CAPABILITIES && !window.APP_CAPABILITIES[appId]) {
      return false;
    }
  }
  if (!declared) return true;  
  var keys = declared.map(function (param) { return typeof param === "string" ? param : param && param.key; }).filter(Boolean);
  if (!hasParams) return true;
  if (!keys.length) return false;
  return keys.some(function (key) { return params[key] !== undefined && params[key] !== ""; });
}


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
var CONNECT_KINDS = { api_key: 1, basic: 1, token: 1, access_key: 1, oauth2: 1, protocol: 1, keyless: 1, imap: 1 };
var CONNECT_LOAD_FAILED = {
  workspace: ["chat-connect-no-workspace",
    "There is no workspace with an active bot yet, so the credential has nowhere to go."],
  catalogue: ["chat-connect-unavailable",
    "The integration catalogue did not respond. Open the Integrations app to continue."],
};
var connectWaits = 0;

function connectText(key, fallback, params) {
  return typeof gbT === "function" ? gbT(key, fallback, params) : fallback;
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
  card.setAttribute("data-gb-connect-busy", "1");
  var botId = window.ChatState && window.ChatState.currentBotId;
  var target = "/api/apps/integrations/context";
  if (/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(botId || "")) {
    target += "?bot_id=" + encodeURIComponent(botId);
  }
  var workspace = connectApi(target).then(function (result) {
    if (!result.ok || !result.data || !result.data.connections_url) throw new Error("workspace");
    return result.data;
  });
  Promise.all([connectApi("/api/apps/integrations/catalog/" + encodeURIComponent(slug)), workspace])
    .then(function (results) {
      card.removeAttribute("data-gb-connect-busy");
      if (!card.isConnected) return;
      var renderer = window.SurfaceRenderer;
      if (!renderer || typeof renderer.connectProfile !== "function" ||
          typeof renderer.renderConnect !== "function" || typeof renderer.renderConnectOAuth !== "function") {
        /* The deferred forms module has not run yet: retry a few times, and
         * keep the card shell so the "Open in app" button still works. */
        if (connectWaits < 20) {
          connectWaits += 1;
          setTimeout(function () { hydrateConnects(); }, 250);
        }
        return;
      }
      var profile = renderer.connectProfile(results[0].ok ? results[0].data : null, slug);
      var heading = card.querySelector(".surface-head h3");
      if (heading) heading.textContent = connectText("chat-connect-title-name", "Connect { $name }", { name: profile.name });
      if (!CONNECT_KINDS[profile.method] || (!profile.fields.length && profile.method !== "oauth2" && profile.method !== "keyless")) {
        card.setAttribute("data-gb-connect-state", "unsupported");
        connectNotify(card, connectText("chat-connect-unsupported",
          "This provider cannot be connected from chat yet. Open the Integrations app for its setup."));
      } else if (profile.method === "oauth2" && !profile.fields.length) {
        card.setAttribute("data-gb-connect-state", "ready");
        renderer.renderConnectOAuth(card, profile, results[1]);
      } else {
        card.setAttribute("data-gb-connect-state", "ready");
        renderer.renderConnect(card, profile, results[1]);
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

function renderDeepLinks(html) {
  if (!html || !window.WindowManager || !window.openDeepLink) return html;
  var codeBlocks = [];
  html = html.replace(/(<pre[\s\S]*?<\/pre>|<code[\s\S]*?<\/code>)/gi, function (m) {
    codeBlocks.push(m);
    return "\u0000CODE" + (codeBlocks.length - 1) + "\u0000";
  });
  var pattern = /<a\s+[^>]*href="app:\/\/[^"]*"[^>]*>([\s\S]*?)<\/a>/gi;
  html = html.replace(pattern, function (m, label) {
    var hrefMatch = m.match(/href="app:\/\/([^"]+)"/i);
    if (!hrefMatch) return m;
    var target = hrefMatch[1];
    var appId = target.split("?")[0];
    var params = parseDeepLinkParams(target.indexOf("?") !== -1 ? target.split("?")[1] : "");
    if (!deepLinkTargetIsReal(appId, params)) return label;
    var escapedLabel = String(label).replace(/"/g, "&quot;");
    var json = JSON.stringify(params).replace(/"/g, "&quot;");
    return '<button type="button" class="app-deeplink-btn" ' +
      'title="Open ' + appId + '" ' +
      'data-gb-app="' + appId + '" data-gb-params="' + json + '" ' +
      'onclick="window.openDeepLink(this.dataset.gbApp, JSON.parse(this.dataset.gbParams))">' +
      escapedLabel + "</button>" +
      (appId === "integrations" ? connectCardHtml(params) : "");
  });
  var barePattern = /(^|[\s(>])(app:\/\/[A-Za-z0-9\-_.]+(?:\?[A-Za-z0-9\-_.=&\{\}]+)?)/g;
  html = html.replace(barePattern, function (m, pre, target) {
    var stripped = target.replace(/^app:\/\//i, "");
    if (stripped.indexOf("/") !== -1) return m;
    var appId = stripped.split("?")[0];
    var params = parseDeepLinkParams(stripped.indexOf("?") !== -1 ? stripped.split("?")[1] : "");
    if (!deepLinkTargetIsReal(appId, params)) return m;
    var json = JSON.stringify(params).replace(/"/g, "&quot;");
    return pre + '<button type="button" class="app-deeplink-btn" ' +
      'title="Open ' + appId + '" ' +
      'data-gb-app="' + appId + '" data-gb-params="' + json + '" ' +
      'onclick="window.openDeepLink(this.dataset.gbApp, JSON.parse(this.dataset.gbParams))">' +
      'Open ' + appId + "</button>" +
      (appId === "integrations" ? connectCardHtml(params) : "");
  });
  html = html.replace(/\u0000CODE(\d+)\u0000/g, function (m, idx) {
    return codeBlocks[Number(idx)] || m;
  });
  return html;
}
