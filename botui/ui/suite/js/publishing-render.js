"use strict";

// #4577 — pure rendering and context helpers shared by the publishing client
// on Campaigns, Social and Video review. Kept separate to stay under 450 lines.

(function (window) {
  if (window.GBPublishingRender) return;
  var UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function isUuid(value) {
    var text = String(value == null ? "" : value).trim();
    return UUID_RE.test(text) && text.toLowerCase() !== "00000000-0000-0000-0000-000000000000";
  }

  function randomUuid() {
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") return String(window.crypto.randomUUID());
      if (window.crypto && typeof window.crypto.getRandomValues === "function") {
        var bytes = new Uint8Array(16);
        window.crypto.getRandomValues(bytes);
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        var hex = Array.prototype.map.call(bytes, function (b) { return ("0" + b.toString(16)).slice(-2); }).join("");
        return hex.slice(0, 8) + "-" + hex.slice(8, 12) + "-" + hex.slice(12, 16) + "-" + hex.slice(16, 20) + "-" + hex.slice(20);
      }
    } catch (ignore) { /* fallback below */ }
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, function (c) {
      var r = Math.random() * 16 | 0;
      return (c === "x" ? r : (r & 0x3 | 0x8)).toString(16);
    });
  }

  function makeTranslator(prefix) {
    return function tr(name, fallback, params) {
      var key = prefix ? prefix + "-" + name : name;
      var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
      if (params && typeof params === "object" && typeof window.gbT !== "function") {
        Object.keys(params).forEach(function (param) {
          text = String(text).split("{" + param + "}").join(String(params[param]));
        });
      }
      return text;
    };
  }

  function resolveBotIdFromPage(scope) {
    var win = scope || window;
    var list = [];
    var session = win.__GB_SESSION__ || {};
    // Standalone authentication can point at the gateway's default bot.
    // Only Integrations can resolve the workspace for that session.
    list.push(session.active_bot_id);
    if (session.bot_name !== "default") list.push(session.bot_id, session.botId);
    list.push(win.currentProjectBotId, win.botId, win.activeBotId, win.GB_BOT_ID);
    try { list.push(win.sessionStorage && win.sessionStorage.getItem("gb-vibe-project-bot-id")); } catch (ignore) { /* storage */ }
    try { list.push(win.localStorage && win.localStorage.getItem("gb-vibe-project-bot-id")); } catch (ignore) { /* storage */ }
    var doc = win.document;
    if (doc && typeof doc.querySelector === "function") {
      var meta = doc.querySelector('meta[name="bot-id"]');
      if (meta && typeof meta.getAttribute === "function") list.push(meta.getAttribute("content"));
      var holder = doc.querySelector("[data-bot-id]");
      if (holder && typeof holder.getAttribute === "function") list.push(holder.getAttribute("data-bot-id"));
    }
    for (var i = 0; i < list.length; i += 1) {
      if (isUuid(list[i])) return { id: String(list[i]).trim(), source: "page" };
    }
    return null;
  }

  function capabilityFor(capabilities, providerId) {
    var list = capabilities && Array.isArray(capabilities.providers) ? capabilities.providers : [];
    return list.find(function (row) { return row && row.provider_id === providerId; }) || null;
  }

  function connectionFor(connections, providerId) {
    var list = Array.isArray(connections) ? connections : [];
    return list.find(function (row) { return row && row.provider === providerId; }) || null;
  }

  function supportsKind(capability, kind) {
    if (!capability) return false;
    if (kind === "image") return !!capability.supports_image;
    if (kind === "video") return !!capability.supports_video;
    if (kind === "link") return !!capability.supports_link;
    return !!capability.supports_text;
  }

  function formatBytes(value) {
    var bytes = Number(value) || 0;
    if (bytes >= 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + " MB";
    if (bytes >= 1024) return (bytes / 1024).toFixed(0) + " KB";
    return bytes + " B";
  }

  function mediaLabels(capability, tr) {
    var labels = [];
    if (capability.supports_text) labels.push(tr("media-text", "text"));
    if (capability.supports_image) labels.push(tr("media-image", "image"));
    if (capability.supports_video) labels.push(tr("media-video", "video"));
    if (capability.supports_link) labels.push(tr("media-link", "link"));
    return labels.join(" / ");
  }

  function capabilityLimits(capability, kind, tr) {
    var count = (kind === "text" || kind === "link") && capability.max_text_chars
      ? capability.max_text_chars
      : (capability.max_caption_chars || 0);
    var parts = [tr("limits-chars", "{count} chars", { count: count })];
    var limit = capability.max_bytes || 0;
    if (kind === "image" && capability.max_image_bytes) limit = capability.max_image_bytes;
    if (kind === "video" && capability.max_video_bytes) limit = capability.max_video_bytes;
    if (limit) parts.push(formatBytes(limit));
    if (kind === "video" && capability.max_video_duration_secs) {
      parts.push(tr("limits-video-duration", "up to {seconds}s", { seconds: capability.max_video_duration_secs }));
    }
    return parts.join(" · ");
  }

  function destinationState(capability, connection, kind, tr) {
    var supported = supportsKind(capability, kind);
    var requires = !!capability.requires_connection;
    var healthy = !requires || !!(connection && connection.can_publish);
    var reason = "";
    if (!supported) reason = tr("unsupported-media", "Unsupported media");
    else if (requires && !connection) reason = tr("not-connected", "Not connected");
    else if (connection && !connection.can_publish) {
      reason = connection.reconnect_required ? tr("reconnect-needed", "Reconnect needed") : tr("connection-unavailable", "Connection unavailable");
    }
    var health = !requires ? tr("double", "Offline double") : connection
      ? (connection.can_publish ? tr("connected", "Connected") : reason) : tr("not-connected", "Not connected");
    if (connection && connection.selected_target && connection.can_publish) health += " · " + connection.selected_target;
    return { supported: supported, available: supported && healthy, health: health, reason: reason };
  }

  function renderDestinations(config) {
    var tr = config.t;
    var providers = config.capabilities && Array.isArray(config.capabilities.providers) ? config.capabilities.providers.slice() : [];
    var kind = config.mediaKind || "text";
    var idPrefix = config.idPrefix || "gb-publishing";
    var selection = config.selection || {};
    if (!providers.length) {
      return '<p class="gb-publishing-hint">' + escapeHtml(tr("no-destinations", "No publishing destinations support this media type.")) + "</p>";
    }
    var rows = providers.map(function (capability) {
      var connection = connectionFor(config.connections, capability.provider_id);
      return { capability: capability, connection: connection, row: destinationState(capability, connection, kind, tr) };
    });
    rows.sort(function (a, b) {
      var ar = a.row.available ? 0 : (a.connection ? 1 : 2);
      var br = b.row.available ? 0 : (b.connection ? 1 : 2);
      return ar - br;
    });
    var html = rows.map(function (item) {
      var capability = item.capability;
      var row = item.row;
      var provider = capability.provider_id;
      var metaId = idPrefix + "-meta-" + String(provider).replace(/[^a-z0-9_-]/gi, "-");
      var checked = row.available && selection[provider] !== false;
      var meta = mediaLabels(capability, tr) + " · " + capabilityLimits(capability, kind, tr) + " · " + row.health;
      if (!row.supported && row.reason && row.health !== row.reason) meta += " · " + row.reason;
      return '<label class="gb-publishing-destination' + (row.available ? "" : " is-disabled") + '">' +
        '<input type="checkbox" data-publishing-destination value="' + escapeHtml(provider) + '"' +
        ' id="' + escapeHtml(idPrefix + "-dest-" + provider) + '" aria-describedby="' + escapeHtml(metaId) + '"' +
        (checked ? " checked" : "") + (row.available ? "" : " disabled") + ">" +
        '<span class="gb-publishing-destination-name">' + escapeHtml(capability.display_name || provider) + "</span>" +
        '<span class="gb-publishing-meta" id="' + escapeHtml(metaId) + '">' + escapeHtml(meta) + "</span></label>";
    }).join("");
    return '<div class="gb-publishing-list" role="group" aria-label="' +
      escapeHtml(tr("destinations-title", "Publish to destinations")) + '">' + html + "</div>";
  }

  function safeHttpUrl(value) {
    return typeof value === "string" && /^https?:\/\//i.test(value.trim()) ? value.trim() : "";
  }

  function statusLabel(status, tr) {
    var labels = {
      published: tr("status-sent", "Sent"), failed: tr("status-failed", "Failed"),
      queued: tr("status-queued", "Queued"), in_progress: tr("status-in-progress", "In progress"),
      skipped: tr("status-skipped", "Skipped")
    };
    return labels[status] || status || "";
  }

  function renderReceipts(config) {
    var tr = config.t;
    var receipts = Array.isArray(config.receipts) ? config.receipts : [];
    var localErrors = Array.isArray(config.localErrors) ? config.localErrors : [];
    var rows = localErrors.concat(receipts);
    if (!rows.length) return '<p class="gb-publishing-hint">' + escapeHtml(tr("no-receipts", "No receipts yet.")) + "</p>";
    function labelFor(provider) {
      return typeof config.labelFor === "function" ? (config.labelFor(provider) || provider) : (provider || "");
    }
    var labels = [
      escapeHtml(tr("col-destination", "Destination")),
      escapeHtml(tr("col-status", "Status")),
      escapeHtml(tr("col-attempts", "Attempts")),
      escapeHtml(tr("col-reference", "Remote id / link")),
      escapeHtml(tr("col-error", "Error")),
      escapeHtml(tr("col-idempotency", "Idempotency key")),
      escapeHtml(tr("col-action", "Action"))
    ];
    function cell(index, content, cls) {
      return '<td data-label="' + labels[index] + '"' + (cls ? ' class="' + cls + '"' : "") + ">" + content + "</td>";
    }
    var body = rows.map(function (receipt) {
      var status = String(receipt.status || "");
      var cls = status === "published" ? "is-sent" : (status === "failed" ? "is-failed" : "is-pending");
      var reference = [];
      if (receipt.remote_id) reference.push('<span class="gb-publishing-remote-id">' + escapeHtml(receipt.remote_id) + "</span>");
      var link = safeHttpUrl(receipt.permalink);
      if (link) reference.push('<a href="' + escapeHtml(link) + '" target="_blank" rel="noopener noreferrer">' + escapeHtml(link) + "</a>");
      var retry = status === "failed" && receipt.id
        ? '<button type="button" class="btn-secondary gb-publishing-retry" data-publishing-retry="' + escapeHtml(receipt.id) + '">' + escapeHtml(tr("retry", "Retry")) + "</button>"
        : "";
      return '<tr data-publishing-receipt="' + escapeHtml(receipt.id || "") + '" data-publishing-receipt-status="' + escapeHtml(status) + '">' +
        cell(0, escapeHtml(labelFor(receipt.destination))) +
        cell(1, '<span class="gb-publishing-status ' + cls + '">' + escapeHtml(statusLabel(status, tr)) + "</span>") +
        cell(2, escapeHtml(receipt.attempts === undefined ? 0 : receipt.attempts)) +
        cell(3, reference.join(" "), "gb-publishing-reference") +
        cell(4, escapeHtml(receipt.error || "")) +
        cell(5, receipt.idempotency_key ? '<code class="gb-publishing-key">' + escapeHtml(receipt.idempotency_key) + "</code>" : "") +
        cell(6, retry) + "</tr>";
    }).join("");
    return '<div class="gb-publishing-table-wrap"><table class="gb-publishing-table">' +
      "<caption>" + escapeHtml(tr("receipts-caption", "Per-destination publishing receipts")) + "</caption>" +
      "<thead><tr>" + labels.map(function (label) { return '<th scope="col">' + label + "</th>"; }).join("") +
      "</tr></thead><tbody>" + body + "</tbody></table></div>";
  }


  function authHeaders(extra, options) {
    var headers = Object.assign({ Accept: "application/json" }, extra || {});
    try {
      if (options && typeof options.authHeaders === "function") return options.authHeaders(headers) || headers;
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        return window.GBSecurity.buildAuthHeaders(headers) || headers;
      }
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        return window.GBShared.auth.headers(headers) || headers;
      }
      var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
      if (!token) {
        var keys = ["gb-access-token", "gb-ws-token", "token", "id_token", "gb_token"];
        var stores = [window.localStorage, window.sessionStorage];
        for (var s = 0; s < stores.length && !token; s += 1) {
          for (var k = 0; k < keys.length && !token; k += 1) {
            try { token = stores[s] && stores[s].getItem(keys[k]); } catch (ignore) { token = ""; }
          }
        }
      }
      if (token && !headers.Authorization) headers.Authorization = "Bearer " + token;
    } catch (ignore) { /* optional auth bridge */ }
    return headers;
  }

  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var token = window.GBSecurity.getCsrfToken();
        if (token) return token;
      }
    } catch (ignore) { /* optional security bridge */ }
    try {
      var cookie = String(window.document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (cookie) return decodeURIComponent(cookie[1]);
    } catch (ignore) { /* fall back to the page token */ }
    var meta = window.document && window.document.querySelector ? window.document.querySelector('meta[name="csrf-token"]') : null;
    return meta && typeof meta.getAttribute === "function" ? meta.getAttribute("content") || "" : "";
  }

  function makeRequester(options, translate) {
    return async function requestJson(url, config) {
      var settings = Object.assign({ credentials: "same-origin" }, config || {});
      var method = String(settings.method || "GET").toUpperCase();
      settings.headers = authHeaders(Object.assign({ Accept: "application/json" }, settings.headers || {}), options);
      if (settings.body !== undefined) settings.headers["Content-Type"] = "application/json";
      if (method !== "GET" && method !== "HEAD") {
        var csrf = csrfToken();
        if (csrf) settings.headers["X-CSRF-Token"] = csrf;
      }
      var response = await window.fetch(url, settings);
      var payload = null;
      try { payload = response.status === 204 ? {} : await response.json(); } catch (ignore) { payload = null; }
      if (!response.ok) {
        var detail = payload && (payload.message || payload.error || payload.detail);
        var fallback = typeof translate === "function"
          ? translate("failed-http", "Request failed ({status})", { status: response.status })
          : ("Request failed (" + response.status + ")");
        var denied = response.status === 403 && options && options.permissionDeniedMessage;
        var error = new Error(denied || detail || fallback);
        error.status = response.status;
        error.payload = payload;
        throw error;
      }
      return payload || {};
    };
  }

  function normalizeContent(raw) {
    var content = raw && typeof raw === "object" ? raw : {};
    var metadata = {};
    if (content.metadata && typeof content.metadata === "object") {
      Object.keys(content.metadata).forEach(function (key) {
        var value = content.metadata[key];
        if (value !== undefined && value !== null && String(value) !== "") metadata[key] = String(value);
      });
    }
    return {
      media_kind: content.media_kind || "text", asset_url: content.asset_url || null,
      caption: content.caption == null ? null : String(content.caption),
      link: content.link || null, metadata: metadata
    };
  }

  // Provider limits count Unicode code points, matching Rust's chars().count().
  // String.length counts UTF-16 code units and treats many emoji as two.
  function characterCount(value) {
    var text = String(value == null ? "" : value);
    return typeof Array.from === "function" ? Array.from(text).length : text.length;
  }

  window.GBPublishingRender = {
    escapeHtml: escapeHtml, isUuid: isUuid, randomUuid: randomUuid,
    makeTranslator: makeTranslator, resolveBotIdFromPage: resolveBotIdFromPage,
    capabilityFor: capabilityFor, connectionFor: connectionFor, supportsKind: supportsKind,
    renderDestinations: renderDestinations, renderReceipts: renderReceipts,
    authHeaders: authHeaders, makeRequester: makeRequester, normalizeContent: normalizeContent,
    characterCount: characterCount
  };
})(window);
