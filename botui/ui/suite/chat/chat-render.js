"use strict";

var connectOAuthResumeProvider = "";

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
  if (status === "connected") {
    connectOAuthResumeProvider = providerId;
    if (typeof scheduleOAuthResume === "function") {
      setTimeout(function () { scheduleOAuthResume(providerId); }, 300);
    }
  } else if (status === "error" && typeof connectPendingClear === "function") {
    connectPendingClear();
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

/* #3853 — "Setor", "Departamento", "Cargo", "Seção", "Enfermaria" and
   "Administração" are ordinary Portuguese words. They are not structural
   markers, so a list item that begins with one of them must survive verbatim.
   Only the Ramal spacing normalisation is kept; no answer text is removed. */
function normalizeRamalSpacing(content) {
  return content.replace(/Ramal(\d)/g, "Ramal $1");
}

/* #3852 — content is the visible answer unless it carries an explicit
   reasoning boundary (`<think>` or the separate reasoning field). Prose before
   an inline tag is answer text, so it must never be cut off. */
function stripMarkdownBlocks(content) {
  var cleanContent = stripThinkTags(content);
  cleanContent = normalizeRamalSpacing(cleanContent);
  cleanContent = cleanContent.replace(/(^|\n)```(?:markdown|md|text|plain)\s*\n([\s\S]*?)\n?```\s*(\n|$)/gi, "$1$2$3");
  cleanContent = cleanContent
    .replace(/^```(?:(?:html|xml|markdown|md|text|plain)\s*\n|\n)/i, "")
    .replace(/\n?```\s*$/i, "");
  var hasHtmlTags = /<\/?[a-zA-Z][^>]*>|<!--|-->/i.test(cleanContent);
  if (hasHtmlTags) {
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


/* #3626 — the marked output is sanitized before this runs, so any HTML built
 * here bypasses GBSanitize completely. A markdown link URL therefore has to be
 * validated and attribute-escaped instead of being pasted into `href="..."`:
 * a quote in the URL would otherwise add arbitrary attributes (e.g.
 * `[x](https://a/"onmouseover="alert(1))`). */
function escapeChatLinkAttribute(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/* The sanitized text carries character references for the characters that
 * matter inside an attribute. Decode them once before validating so `&quot;`
 * is judged as the quote it represents and a legitimate `&amp;` query
 * separator is not double-encoded. */
function decodeChatLinkEntities(value) {
  return String(value == null ? "" : value)
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*34;/g, '"')
    .replace(/&#x0*22;/gi, '"')
    .replace(/&#0*39;/g, "'")
    .replace(/&#x0*27;/gi, "'")
    .replace(/&amp;/gi, "&");
}

function safeChatLinkUrl(value) {
  var candidate = decodeChatLinkEntities(value).trim();
  if (!candidate) return "";
  // No whitespace, control, quote, angle-bracket or backslash characters:
  // browsers normalize `\` to `/`, and quotes/angles break the attribute.
  if (/[\u0000-\u0020"'<>`\\]/.test(candidate)) return "";
  if (!/^https?:\/\//i.test(candidate)) return "";
  if (typeof URL === "function") {
    try {
      var parsed = new URL(candidate);
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return "";
    } catch (e) {
      return "";
    }
  }
  return candidate;
}

/* #3858 — prose transforms run on the HTML that `marked` already produced,
 * so a literal `**raw**` inside a fenced code block used to become a
 * `<strong>` element. The rendered block then no longer held the source and
 * "Copy code" copied the changed literal. Park every `<pre>`/`<code>` subtree
 * while the prose pass runs and put it back untouched: display and copy must
 * keep the exact source, including quotes, entities, indentation and a
 * trailing newline. */
function transformOutsideCode(html, transform) {
  var blocks = [];
  var parked = String(html == null ? "" : html).replace(
    /<pre\b[\s\S]*?<\/pre>|<code\b[\s\S]*?<\/code>/gi,
    function (block) {
      blocks.push(block);
      return "\u0000CODE" + (blocks.length - 1) + "\u0000";
    }
  );
  return transform(parked).replace(/\u0000CODE(\d+)\u0000/g, function (match, index) {
    return blocks[Number(index)] || match;
  });
}

/* #3854 — Marked turns a Markdown hard break (two trailing spaces or a
   trailing backslash) into a `<br>`. Removing every `<br>` after parsing
   merged the two lines into a single word, both while streaming and after
   completion. Keep a break that joins inline content; only drop the redundant
   breaks that sit against a block boundary, where paragraph, list and code
   layout already provides the separation. Code subtrees stay untouched. */
function normalizeHardBreaks(html) {
  return transformOutsideCode(html, function (prose) {
    var blocks = "p|h[1-6]|li|ul|ol|blockquote|table|thead|tbody|tfoot|tr|td|th|div|pre|hr|section|details|summary|figure|figcaption|dl|dt|dd";
    return String(prose == null ? "" : prose)
      .replace(new RegExp("(<\\/(?:" + blocks + ")>)\\s*<br\\s*\\/?>", "gi"), "$1")
      .replace(new RegExp("<br\\s*\\/?>\\s*(?=<\\/?(?:" + blocks + ")\\b)", "gi"), "")
      .replace(new RegExp("(<(?:p|h[1-6]|li|ul|ol|blockquote|table|thead|tbody|tfoot|tr|td|th|div|pre|hr|section|details|summary|figure|figcaption|dl|dt|dd)\\b[^>]*>)\\s*<br\\s*\\/?>", "gi"), "$1");
  });
}

function renderInlineMarkdown(html) {
  if (!html) return html;
  return transformOutsideCode(html, function (prose) {
    var out = prose.replace(
      /\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g,
      function (match, label, href) {
        var safeHref = safeChatLinkUrl(href);
        if (!safeHref) return match;
        return '<a href="' + escapeChatLinkAttribute(safeHref) +
          '" target="_blank" rel="noopener noreferrer">' + label + '</a>';
      }
    );
    return out.replace(/\*\*([^*<>]+)\*\*/g, "<strong>$1</strong>");
  });
}

function convertNumberedLists(html) {
  return transformOutsideCode(html, convertNumberedListsProse);
}

function convertNumberedListsProse(html) {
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
