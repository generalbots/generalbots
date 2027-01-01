/* Cloud home — lead-with-new-bot surface and deterministic bot identity.
 *
 * Pure helpers are exported for offline tests and reused by mount(). The
 * module never reads browser storage to decide which bot is first/current/new:
 * server flags and stable tuple ordering (default, created_at, id) are the
 * only identity inputs.
 */
(function (rootScope, factory) {
  "use strict";

  var api = factory(rootScope);
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (rootScope && typeof rootScope === "object") {
    rootScope.CloudHomeFirstBot = api;
  }

  if (!rootScope || !rootScope.document) return;
  if (rootScope.__chfbListenersInstalled) return;
  rootScope.__chfbListenersInstalled = true;

  function start() {
    try { api.autoMount(); } catch (error) {
      if (rootScope.gbLogError) rootScope.gbLogError(error, "cloud-home-first-bot");
      else if (rootScope.console && rootScope.console.error) rootScope.console.error(error);
    }
  }

  if (rootScope.document.readyState === "loading") {
    rootScope.document.addEventListener("DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
  if (typeof rootScope.addEventListener === "function") {
    rootScope.addEventListener("gb:cloud-fragment-loaded", start);
    rootScope.addEventListener("htmx:afterSwap", start);
    rootScope.addEventListener("gb:cloud-context-change", function () {
      rootScope.document.querySelectorAll("[data-cloud-home-first-bot]").forEach(function (node) {
        if (node.__chfbController) node.__chfbController.reload();
      });
    });
    rootScope.addEventListener("pageshow", function (event) {
      if (!event.persisted) return;
      rootScope.document.querySelectorAll("[data-cloud-home-first-bot]").forEach(function (node) {
        if (node.__chfbController) node.__chfbController.reload();
      });
    });
  }
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : null), function (rootScope) {
  "use strict";

  var MAX_TIME = 9007199254740991;

  function text(value, fallback) {
    if (value === null || value === undefined || value === "") return fallback === undefined ? "" : String(fallback);
    return String(value);
  }

  function t(key, fallback, params) {
    var translated = fallback;
    try {
      if (rootScope && typeof rootScope.gbT === "function") {
        translated = rootScope.gbT(key, fallback, params);
      }
    } catch (_) { translated = fallback; }
    if (translated === null || translated === undefined) translated = fallback;
    translated = String(translated);
    if (params) {
      Object.keys(params).forEach(function (name) {
        var value = String(params[name]);
        translated = translated
          .split("{" + name + "}").join(value)
          .split("{$" + name + "}").join(value);
      });
    }
    return translated;
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value).replace(/[&<>"']/g, function (ch) {
      switch (ch) {
        case "&": return "&amp;";
        case "<": return "&lt;";
        case ">": return "&gt;";
        case '"': return "&quot;";
        default: return "&#39;";
      }
    });
  }

  function parseTimestampMs(value) {
    if (value === null || value === undefined || value === "") return MAX_TIME;
    var parsed;
    if (value instanceof Date) parsed = value.getTime();
    else if (typeof value === "number") parsed = value;
    else parsed = Date.parse(String(value));
    return isFinite(parsed) ? parsed : MAX_TIME;
  }

  function finiteOrder(bot) {
    if (!bot || typeof bot !== "object") return null;
    var raw = bot.sort_order !== undefined ? bot.sort_order : bot.order;
    if (typeof raw === "number" && isFinite(raw)) return raw;
    if (typeof raw === "string" && raw.trim() !== "" && isFinite(Number(raw))) return Number(raw);
    return null;
  }

  function normalizeBots(payload) {
    if (Array.isArray(payload)) return payload;
    if (payload && typeof payload === "object" && Array.isArray(payload.bots)) return payload.bots;
    return [];
  }

  /** Deterministic ordering: explicit server order, first/default flag, then
   * created_at ASC, id ASC, slug ASC, name ASC and original index as last tie. */
  function deterministicSort(bots) {
    var list = normalizeBots(bots).filter(function (bot) {
      return bot && typeof bot === "object";
    });
    return list.map(function (bot, index) {
      return { bot: bot, index: index };
    }).sort(function (left, right) {
      var lo = finiteOrder(left.bot);
      var ro = finiteOrder(right.bot);
      if (lo !== null || ro !== null) {
        if (lo === null) lo = MAX_TIME;
        if (ro === null) ro = MAX_TIME;
        if (lo !== ro) return lo - ro;
      }
      var lf = (left.bot.is_first_bot === true || left.bot.is_default_for_branch === true) ? 0 : 1;
      var rf = (right.bot.is_first_bot === true || right.bot.is_default_for_branch === true) ? 0 : 1;
      if (lf !== rf) return lf - rf;
      var lt = parseTimestampMs(left.bot.created_at);
      var rt = parseTimestampMs(right.bot.created_at);
      if (lt !== rt) return lt - rt;
      var lid = text(left.bot.id);
      var rid = text(right.bot.id);
      if (lid !== rid) return lid < rid ? -1 : 1;
      var lslug = text(left.bot.slug);
      var rslug = text(right.bot.slug);
      if (lslug !== rslug) return lslug < rslug ? -1 : 1;
      var lname = text(left.bot.name);
      var rname = text(right.bot.name);
      if (lname !== rname) return lname < rname ? -1 : 1;
      return left.index - right.index;
    }).map(function (entry) { return entry.bot; });
  }

  function newestComparator(a, b) {
    var at = parseTimestampMs(a.created_at);
    var bt = parseTimestampMs(b.created_at);
    if (at !== bt) return at > bt ? 1 : -1;
    var aid = text(a.id);
    var bid = text(b.id);
    if (aid !== bid) return aid > bid ? 1 : -1;
    var aslug = text(a.slug);
    var bslug = text(b.slug);
    if (aslug !== bslug) return aslug > bslug ? 1 : -1;
    var aname = text(a.name);
    var bname = text(b.name);
    if (aname !== bname) return aname > bname ? 1 : -1;
    return 0;
  }

  function uniqueMarkedIndex(bots, key) {
    var found = -1;
    for (var i = 0; i < bots.length; i++) {
      if (bots[i] && bots[i][key] === true) {
        if (found >= 0) return -1;
        found = i;
      }
    }
    return found;
  }

  /** Marks exactly one lead (first/current) and one newest additional bot.
   * Honors a unique server marker when present, otherwise derives it from the
   * deterministic order. Input objects are never mutated. */
  function identifyBots(payload) {
    var sorted = deterministicSort(payload);
    if (!sorted.length) {
      return {
        bots: [],
        lead: null,
        firstBot: null,
        currentBot: null,
        newestBot: null,
        others: [],
        hasBots: false,
        count: 0
      };
    }

    var leadIndex = uniqueMarkedIndex(sorted, "is_current_bot");
    if (leadIndex < 0) leadIndex = uniqueMarkedIndex(sorted, "is_first_bot");
    if (leadIndex < 0) leadIndex = 0;

    var newestSource = -1;
    if (sorted.length > 1) {
      var markedNewest = uniqueMarkedIndex(sorted, "is_newest_bot");
      if (markedNewest >= 0 && markedNewest !== leadIndex) {
        newestSource = markedNewest;
      } else {
        for (var n = 0; n < sorted.length; n++) {
          if (n === leadIndex) continue;
          if (newestSource < 0 || newestComparator(sorted[n], sorted[newestSource]) > 0) {
            newestSource = n;
          }
        }
      }
    }

    var order = [leadIndex];
    var newIndexes = [];
    newIndexes[leadIndex] = 0;
    for (var i = 0; i < sorted.length; i++) {
      if (i === leadIndex) continue;
      newIndexes[i] = order.length;
      order.push(i);
    }
    var bots = order.map(function (sourceIndex, index) {
      var source = sorted[sourceIndex];
      var copy = {};
      Object.keys(source).forEach(function (key) {
        if (key === "__proto__" || key === "constructor" || key === "prototype") return;
        copy[key] = source[key];
      });
      copy.is_first_bot = index === 0;
      copy.is_current_bot = index === 0;
      copy.is_newest_bot = sourceIndex === newestSource;
      copy.role = index === 0 ? "first" : (sourceIndex === newestSource ? "new" : "bot");
      copy.sort_order = index;
      return copy;
    });
    var newestIndex = newestSource >= 0 ? newIndexes[newestSource] : -1;
    return {
      bots: bots,
      lead: bots[0],
      firstBot: bots[0],
      currentBot: bots[0],
      newestBot: newestIndex >= 0 ? bots[newestIndex] : null,
      others: bots.slice(1),
      hasBots: true,
      count: bots.length
    };
  }

  function buildChatUrl(bot, options) {
    var opts = options || {};
    if (!bot || typeof bot !== "object") return "";
    var openUrl = typeof bot.open_url === "string" ? bot.open_url.trim() : "";
    if (/^https?:\/\//i.test(openUrl) || (openUrl.charAt(0) === "/" && openUrl.charAt(1) !== "/")) {
      return openUrl;
    }
    var rawSlug = text(bot.slug).trim();

    var slug = encodeURIComponent(rawSlug);
    // The HttpOnly session cookie authenticates the workspace; keep session
    // credentials out of links, clipboard copies and browser history.
    var platform = opts.platformDomain
      ? String(opts.platformDomain).replace(/^https?:\/\//i, "").replace(/\/+$/, "").trim()
      : "";
    var base = opts.chatBase ? String(opts.chatBase).replace(/\/+$/, "") : "http://localhost:3000";
    // The local Cloud server also injects a default public platform domain.
    // Keep local workspace links on the paired local Suite instead.
    var localCloud = rootScope && rootScope.location &&
      /^(localhost|127\.0\.0\.1|\[::1\])$/i.test(rootScope.location.hostname);
    var localSuite = /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:[0-9]+)?$/i.test(base);
    if (localCloud && localSuite) {
      // Retain the host of the signed-in cookie when Cloud uses a loopback alias.
      base = base.replace(/^(https?:\/\/)(localhost|127\.0\.0\.1|\[::1\])/i, "$1" + rootScope.location.hostname);
    }
    if (!rawSlug) {
      // Legacy bots may have only a name. Suite accepts it as the bot selector.
      var name = text(bot.name).trim();
      return name ? base + "/chat?bot=" + encodeURIComponent(name) : "";
    }
    if (platform && !(localCloud && localSuite)) return "https://" + slug + "." + platform;
    return base + "/" + slug;
  }

  function standardInvitation(plan) {
    var normalized = text(plan).trim().toLowerCase();
    if (normalized !== "free") return null;
    return {
      planId: "shared",
      displayName: "Standard",
      title: t("cloud-home-standard-title", "Invite Standard to this workspace"),
      body: t(
        "cloud-home-standard-body",
        "Compare Standard workspace limits, storage and pricing in Plans."
      ),
      stay: t("cloud-stay-free", "Stay on Free"),
      compareLabel: t("cloud-compare-standard", "Compare Standard"),
      compareUrl: "/cloud/plans?plan=shared"
    };
  }

  function shortcutItems(options) {
    var opts = options || {};
    var items = [];
    if (opts.leadUrl) {
      items.push({
        id: "chat",
        label: t("cloud-home-shortcut-chat", "Open chat"),
        href: opts.leadUrl,
        icon: "↗",
        external: true
      });
    }
    items.push(
      { id: "services", label: t("cloud-home-shortcut-services", "My Services"), href: "/services", icon: "▤" },
      { id: "invoices", label: t("cloud-home-shortcut-invoices", "Invoices"), href: "/invoices", icon: "▥" },
      { id: "store", label: t("cloud-home-shortcut-store", "Store"), href: "/store", icon: "▦" },
      { id: "domains", label: t("cloud-home-shortcut-domains", "Domains"), href: "/domains", icon: "◎" },
      { id: "organizations", label: t("cloud-home-shortcut-organizations", "Organizations"), href: "/organizations", icon: "▣" }
    );
    return items;
  }

  function resolveUrlOptions(options) {
    var opts = options || {};
    return {
      platformDomain: opts.platformDomain !== undefined
        ? opts.platformDomain
        : (rootScope && rootScope.GB_PLATFORM_DOMAIN) || "",
      chatBase: opts.chatBase !== undefined
        ? opts.chatBase
        : (rootScope && rootScope.GB_CHAT_URL) || ""
    };
  }

  function canOpenBot(bot) {
    return bot.is_active !== false && (!bot.provisioning_status || bot.provisioning_status === "ready");
  }

  function botBadges(bot) {
    var html = "";
    if (bot.provisioning_status && bot.provisioning_status !== "ready") {
      var label = bot.provisioning_status === "failed"
        ? t("cloud-home-bot-failed", "Bot setup failed.")
        : t("cloud-home-bot-preparing", "Preparing your bot…");
      html += '<span class="chfb-badge" role="status">' + escapeHtml(label) + "</span>";
    } else if (bot.is_active === false) {
      html += '<span class="chfb-badge chfb-badge-paused">' +
        escapeHtml(t("cloud-home-badge-paused", "Paused")) + "</span>";
    }
    if (bot.is_first_bot) {
      html += '<span class="chfb-badge chfb-badge-current">' +
        escapeHtml(t("cloud-home-badge-current", "Current bot")) + "</span>";
    }
    if (bot.is_newest_bot) {
      html += '<span class="chfb-badge chfb-badge-new">' +
        escapeHtml(t("cloud-home-badge-new", "New")) + "</span>";
    }
    return html ? '<div class="chfb-badges">' + html + "</div>" : "";
  }

  function renderFirstBot(bot, chatUrl) {
    if (!bot) return "";
    var name = text(bot.name, bot.slug || bot.id || "Bot");
    var slug = text(bot.slug);
    var description = text(bot.description);
    var active = canOpenBot(bot);
    return '<article class="chfb-first-bot" data-chfb-bot-id="' + escapeHtml(bot.id) +
      '" data-chfb-role="first" aria-current="true">' +
      botBadges(bot) +
      "<div><h3>" + escapeHtml(name) + "</h3>" +
      (slug ? '<p class="chfb-slug">' + escapeHtml(slug) + "</p>" : "") +
      (description ? '<p class="chfb-description">' + escapeHtml(description) + "</p>" : "") +
      (!active && (!bot.provisioning_status || bot.provisioning_status === "ready") ? '<p class="chfb-paused-note">' + escapeHtml(t("cloud-home-paused-explanation", "This bot is paused and cannot be opened right now.")) + "</p>" : "") +
      "</div>" +
      '<div class="chfb-actions">' +
      (active && chatUrl
        ? '<a class="chfb-btn chfb-btn-primary chfb-open-chat" href="' + escapeHtml(chatUrl) +
          '" target="_blank" rel="noopener noreferrer" data-chfb-action="open-first" aria-label="' +
          escapeHtml(t("cloud-home-open-chat-with", "Open chat with {name}", { name: name })) +
          '">' + escapeHtml(t("cloud-home-open-chat", "Open chat")) + "</a>"
        : "") +
      (active && bot.is_public === true && chatUrl ? '<button type="button" class="chfb-btn chfb-btn-ghost" data-chfb-action="copy" data-chfb-bot-id="' +
      escapeHtml(bot.id) + '" aria-label="' +
      escapeHtml(t("cloud-home-copy-link", "Copy link") + ": " + name) + '">' +
      escapeHtml(t("cloud-home-copy-link", "Copy link")) + "</button>" +
      '<span class="chfb-copy-status" role="status" aria-live="polite" data-chfb-copy-status></span>' : "") +
      "</div></article>";
  }

  function renderTile(bot, chatUrl) {
    var name = text(bot.name, bot.slug || bot.id || "Bot");
    var slug = text(bot.slug);
    var description = text(bot.description);
    var role = bot.is_newest_bot ? "new" : "bot";
    var active = canOpenBot(bot);
    return '<li><article class="chfb-tile" data-chfb-bot-id="' + escapeHtml(bot.id) +
      '" data-chfb-role="' + escapeHtml(role) + '">' +
      botBadges(bot) +
      "<div><h3>" + escapeHtml(name) + "</h3>" +
      (slug ? '<p class="chfb-slug">' + escapeHtml(slug) + "</p>" : "") +
      (description ? '<p class="chfb-description">' + escapeHtml(description) + "</p>" : "") +
      (!active && (!bot.provisioning_status || bot.provisioning_status === "ready") ? '<p class="chfb-paused-note">' + escapeHtml(t("cloud-home-paused-explanation", "This bot is paused and cannot be opened right now.")) + "</p>" : "") +
      "</div>" +
      '<div class="chfb-actions">' +
      (active && chatUrl
        ? '<a class="chfb-btn chfb-open-chat" href="' + escapeHtml(chatUrl) +
          '" target="_blank" rel="noopener noreferrer" data-chfb-action="open-bot" aria-label="' +
          escapeHtml(t("cloud-home-open-chat-with", "Open chat with {name}", { name: name })) +
          '">' + escapeHtml(t("cloud-home-open", "Open")) + "</a>"
        : "") +
      (active && bot.is_public === true && chatUrl ? '<button type="button" class="chfb-btn chfb-btn-ghost" data-chfb-action="copy" data-chfb-bot-id="' +
      escapeHtml(bot.id) + '" aria-label="' +
      escapeHtml(t("cloud-home-copy-link", "Copy link") + ": " + name) + '">' +
      escapeHtml(t("cloud-home-copy-link", "Copy link")) + "</button>" +
      '<span class="chfb-copy-status" role="status" aria-live="polite" data-chfb-copy-status></span>' : "") +
      "</div></article></li>";
  }

  function renderLoading() {
    return '<div class="chfb-loading" role="status" aria-live="polite">' +
      '<span class="chfb-spinner" aria-hidden="true"></span>' +
      "<span>" + escapeHtml(t("cloud-home-loading-bots", "Loading your bots…")) + "</span></div>";
  }

  function renderError(message) {
    return '<div class="chfb-error" role="alert" aria-live="assertive">' +
      "<p>" + escapeHtml(message || t("cloud-home-error", "We could not load your bots.")) + "</p>" +
      '<button type="button" class="chfb-btn" data-chfb-action="retry">' +
      escapeHtml(t("cloud-retry-load", "Retry")) + "</button></div>";
  }

  function renderHome(options) {
    var opts = options || {};
    var status = opts.status || "ready";
    if (status === "loading") return renderLoading();
    if (status === "error") return renderError(opts.errorMessage);

    var identity = opts.identity || identifyBots(opts.bots || []);
    var urlOptions = resolveUrlOptions(opts);
    // A paused lead has no supported launch action. Keep its URL out of the
    // shortcut model as well as hiding the card's Open and Copy controls.
    var leadUrl = identity.lead && canOpenBot(identity.lead)
      ? buildChatUrl(identity.lead, urlOptions)
      : "";
    var newBotHref = text(opts.newBotHref, "/dashboard?new=bot");
    var html = '<header class="chfb-head"><div>' +
      '<h2 class="chfb-title">' + escapeHtml(t("cloud-your-bots", "Your Bots")) + "</h2>" +
      '<p class="chfb-subtitle">' +
      escapeHtml(t("cloud-home-first-bot-subtitle", "Open your current bot or start a new one.")) +
      "</p></div></header>";

    html += '<div class="chfb-lead-grid">';
    if (identity.lead) html += renderFirstBot(identity.lead, leadUrl);
    html += '<a class="chfb-new-bot" href="' + escapeHtml(newBotHref) +
      '" data-chfb-action="new-bot" aria-label="' +
      escapeHtml(t("cloud-home-new-bot-aria", "Start a new bot")) + '">' +
      '<span class="chfb-new-bot-icon" aria-hidden="true">+</span>' +
      '<span class="chfb-new-bot-copy">' +
      '<span class="chfb-new-bot-title">' + escapeHtml(t("cloud-home-new-bot", "New bot")) + "</span>" +
      '<span class="chfb-new-bot-desc">' +
      escapeHtml(t("cloud-home-new-bot-desc", "Start another assistant in this workspace.")) +
      "</span></span>" +
      '<span class="chfb-new-bot-cta">' +
      escapeHtml(t("cloud-home-new-bot-cta", "Create bot →")) + "</span></a>";

    if (!identity.lead) {
      html += '<div class="chfb-empty" role="status" aria-live="polite">' +
        "<strong>" + escapeHtml(t("cloud-home-empty-title", "No bots yet")) + "</strong>" +
        "<span>" + escapeHtml(t("cloud-home-empty-body", "Create your first bot to start chatting.")) +
        "</span></div>";
    }
    html += "</div>";

    if (identity.others.length) {
      html += '<p class="chfb-section-label">' + escapeHtml(t("cloud-home-more-bots", "More bots")) + "</p>" +
        '<ul class="chfb-tiles" aria-label="' + escapeHtml(t("cloud-home-more-bots", "More bots")) + '">' +
        identity.others.map(function (bot) {
          return renderTile(bot, buildChatUrl(bot, urlOptions));
        }).join("") + "</ul>";
    }

    var shortcuts = shortcutItems({ leadUrl: leadUrl });
    if (shortcuts.length) {
      html += '<nav class="chfb-shortcuts-wrap" aria-label="' +
        escapeHtml(t("cloud-home-shortcuts", "Shortcuts")) + '">' +
        '<p class="chfb-section-label">' + escapeHtml(t("cloud-home-shortcuts", "Shortcuts")) + "</p>" +
        '<ul class="chfb-shortcuts">' +
        shortcuts.map(function (item) {
          return '<li><a class="chfb-shortcut" href="' + escapeHtml(item.href) + '" data-chfb-shortcut="' +
            escapeHtml(item.id) + '"' + (item.external ? ' target="_blank" rel="noopener noreferrer"' : "") + ">" +
            '<span class="chfb-shortcut-icon" aria-hidden="true">' + escapeHtml(item.icon) + "</span>" +
            "<span>" + escapeHtml(item.label) + "</span></a></li>";
        }).join("") + "</ul></nav>";
    }

    var invite = standardInvitation(opts.plan);
    if (invite) {
      html += '<aside class="chfb-standard" data-chfb-standard-invitation="true" data-plan-id="' +
        escapeHtml(invite.planId) + '" aria-label="' +
        escapeHtml(t("cloud-home-standard-invitation", "Standard invitation")) + '">' +
        '<div class="chfb-standard-copy">' +
        '<p class="chfb-standard-title">' + escapeHtml(invite.title) + "</p>" +
        '<p class="chfb-standard-body">' + escapeHtml(invite.body) + "</p></div>" +
        '<div class="chfb-standard-actions">' +
        '<a class="chfb-btn chfb-btn-primary" href="' + escapeHtml(invite.compareUrl) +
        '" data-chfb-action="standard">' + escapeHtml(invite.compareLabel) + "</a>" +
        '<button type="button" class="chfb-btn chfb-btn-ghost" data-chfb-stay>' +
        escapeHtml(invite.stay) + "</button></div></aside>";
    }

    return html;
  }

  function requestJson(state, url) {
    return Promise.resolve().then(function () {
      var opts = state.options || {};
      var init = { method: "GET", credentials: "same-origin", headers: {} };
      if (typeof opts.fetch === "function") return opts.fetch(url, init);
      if (rootScope && typeof rootScope.cloudFetch === "function") {
        return rootScope.cloudFetch(url, init);
      }
      if (rootScope && rootScope.GBShared && rootScope.GBShared.auth &&
          typeof rootScope.GBShared.auth.headers === "function") {
        init.headers = rootScope.GBShared.auth.headers(init.headers, { management: true });
      }
      if (typeof fetch !== "function") throw new Error("fetch unavailable");
      return fetch(url, init);
    }).then(function (response) {
      if (!response) throw new Error("empty response");
      if (!response.ok) {
        var error = new Error("HTTP " + (response.status || "error"));
        error.status = response.status || 0;
        throw error;
      }
      return response.json();
    });
  }

  function planFromOrganizations(data) {
    var list = Array.isArray(data) ? data : (data && Array.isArray(data.organizations) ? data.organizations : []);
    // The Standard invitation is only safe when the account has one known
    // Free organization. Missing, ambiguous, and incomplete responses must
    // not be interpreted as Free.
    if ((data && data.is_admin === true) || list.length !== 1 || !list[0] || typeof list[0].plan !== "string") return "";
    var plan = list[0].plan.trim().toLowerCase();
    return plan === "free" ? plan : "";
  }

  function announce(target, message) {
    if (!target) return;
    var actions = target && typeof target.closest === "function" ? target.closest(".chfb-actions") : null;
    var status = actions && actions.querySelector ? actions.querySelector("[data-chfb-copy-status]") : null;
    if (status) status.textContent = message;
  }

  function writeClipboard(value, returnFocus) {
    if (rootScope && rootScope.navigator && rootScope.navigator.clipboard &&
        typeof rootScope.navigator.clipboard.writeText === "function") {
      try {
        return Promise.resolve(rootScope.navigator.clipboard.writeText(value));
      } catch (error) {
        return Promise.reject(error);
      }
    }
    return new Promise(function (resolve, reject) {
      var area = null;
      try {
        if (!rootScope || !rootScope.document) throw new Error("clipboard unavailable");
        area = rootScope.document.createElement("textarea");
        area.value = value;
        area.setAttribute("readonly", "");
        area.style.position = "fixed";
        area.style.opacity = "0";
        rootScope.document.body.appendChild(area);
        area.focus();
        area.select();
        var ok = rootScope.document.execCommand && rootScope.document.execCommand("copy");
        if (ok) resolve();
        else reject(new Error("copy failed"));
      } catch (error) {
        reject(error);
      } finally {
        if (area) {
          if (area.parentNode) area.parentNode.removeChild(area);
          else if (typeof area.remove === "function") area.remove();
        }
        if (returnFocus && typeof returnFocus.focus === "function") {
          try { returnFocus.focus(); } catch (_) { /* focus restoration is best-effort */ }
        }
      }
    });
  }

  function bindEvents(state) {
    if (state.bound) return;
    state.bound = true;
    state.root.addEventListener("click", function (event) {
      var target = event.target && typeof event.target.closest === "function"
        ? event.target.closest("[data-chfb-action]")
        : null;
      if (!target || !state.root.contains(target)) return;
      var action = target.getAttribute("data-chfb-action");
      if (action === "retry") {
        event.preventDefault();
        loadAndRender(state);
        return;
      }
      if (action === "copy") {
        event.preventDefault();
        var id = target.getAttribute("data-chfb-bot-id") || "";
        var bot = null;
        if (state.identity) {
          for (var i = 0; i < state.identity.bots.length; i++) {
            if (text(state.identity.bots[i].id) === id) { bot = state.identity.bots[i]; break; }
          }
        }
        if (!bot || bot.is_public !== true || !canOpenBot(bot)) return;
        var url = buildChatUrl(bot, state.urlOptions || resolveUrlOptions(state.options));
        if (!url) return;
        writeClipboard(url, target).then(function () {
          announce(target, t("cloud-home-link-copied", "Link copied"));
        }).catch(function () {
          announce(target, t("cloud-home-copy-failed", "Copy failed"));
        });
        return;
      }
      if (action === "new-bot" && rootScope && typeof rootScope.dispatchEvent === "function") {
        try {
          var custom = new rootScope.CustomEvent("gb:cloud-new-bot", { detail: { source: "home" }, cancelable: true });
          if (rootScope.dispatchEvent(custom) === false) event.preventDefault();
        } catch (_) { /* navigation fallback remains */ }
      }
    });
  }

  function applyResult(state, botsPayload, plan) {
    var identity = identifyBots(botsPayload);
    state.identity = identity;
    state.plan = plan;
    state.urlOptions = resolveUrlOptions(state.options);
    var status = identity.hasBots ? "ready" : "empty";
    state.root.setAttribute("aria-busy", "false");
    state.root.setAttribute("data-chfb-state", status);
    state.root.innerHTML = renderHome({
      status: status,
      bots: normalizeBots(botsPayload),
      identity: identity,
      plan: plan,
      newBotHref: state.options.newBotHref,
      platformDomain: state.urlOptions.platformDomain,
      chatBase: state.urlOptions.chatBase
    });
  }

  function workspaceResult(bots, orgs, workspace) {
    if (!workspace || workspace === "default") {
      var list = orgs && orgs.organizations;
      return { payload: bots, plan: planFromOrganizations(orgs),
        organization: list && list.length === 1 && list[0] && list[0].id };
    }
    var allowed = orgs && Array.isArray(orgs.organizations) &&
      orgs.organizations.some(function (org) { return org && org.id === workspace; });
    if (!allowed || !bots || !Array.isArray(bots.bots)) throw new Error("Workspace unavailable");
    var selected = bots.bots.filter(function (bot) { return bot && bot.org_id === workspace; });
    return { payload: { bots: selected }, plan: planFromOrganizations(orgs), organization: workspace };
  }

  function loadAndRender(state) {
    // A refresh may follow a change of workspace. Never reuse an earlier
    // request or let a late result restore its bot links or plan.
    var generation = ++state.generation;
    state.identity = null;
    state.plan = null;
    state.root.setAttribute("aria-busy", "true");
    state.root.setAttribute("data-chfb-state", "loading");
    state.root.innerHTML = renderHome({ status: "loading" });

    var request;
    if (typeof state.options.load === "function") {
      request = Promise.resolve().then(function () { return state.options.load(); });
    } else {
      var shell = rootScope && rootScope.GBCloudShell;
      var workspace = shell && shell.getContext && shell.getContext().workspace;
      var bots = requestJson(state, "/api/cloud/bots");
      var orgs = state.options.plan && (!workspace || workspace === "default")
        ? Promise.resolve(null)
        : requestJson(state, "/api/cloud/organizations").catch(function () { return null; });
      request = Promise.all([bots, orgs]).then(function (results) {
        return workspaceResult(results[0], results[1], workspace);
      });
    }
    return request.then(function (data) {
      if (generation !== state.generation) return null;
      var plan = state.options.plan;
      if (plan == null) plan = data && data.plan;
      var payload = typeof state.options.load === "function" ? data : data.payload;
      applyResult(state, payload, plan);
      if (rootScope.GBHomeOffer && plan === "free") {
        var invitation = state.root.querySelector("[data-chfb-standard-invitation]");
        if (invitation) rootScope.GBHomeOffer.enhance(invitation, data.organization, function (url) {
          return requestJson(state, url);
        });
      }
      return state.identity;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      state.root.setAttribute("aria-busy", "false");
      state.root.setAttribute("data-chfb-state", "error");
      state.root.innerHTML = renderHome({
        status: "error",
        errorMessage: error && error.status === 401
          ? t("cloud-home-sign-in-required", "Sign in to load your bots.")
          : undefined
      });
      if (error && error.status === 401 && rootScope && typeof rootScope.dispatchEvent === "function") {
        try {
          rootScope.dispatchEvent(new rootScope.CustomEvent("gb:session-expired", { detail: { source: "home-first-bot" } }));
        } catch (_) {}
      }
      return null;
    });
  }

  function mount(root, options) {
    if (!root || root.nodeType !== 1) return null;
    if (root.__chfbController) return root.__chfbController;
    var state = { root: root, options: options || {}, identity: null, plan: null, generation: 0, bound: false };
    var controller = {
      reload: function () { return loadAndRender(state); },
      getIdentity: function () { return state.identity; }
    };
    root.__chfbController = controller;
    root.setAttribute("data-chfb-mounted", "true");
    bindEvents(state);
    if (state.options.initialData) {
      var initial = state.options.initialData;
      applyResult(state, initial.bots || initial, state.options.plan !== undefined
        ? state.options.plan
        : (initial && initial.plan ? initial.plan : ""));
    } else {
      loadAndRender(state);
    }
    return controller;
  }

  function autoMount() {
    if (!rootScope || !rootScope.document || typeof rootScope.document.querySelectorAll !== "function") return [];
    var nodes = rootScope.document.querySelectorAll("[data-cloud-home-first-bot]");
    var mounted = [];
    for (var i = 0; i < nodes.length; i++) {
      if (nodes[i].__chfbController) continue;
      var controller = mount(nodes[i], {});
      if (controller) mounted.push(controller);
    }
    return mounted;
  }

  return {
    escapeHtml: escapeHtml,
    parseTimestampMs: parseTimestampMs,
    deterministicSort: deterministicSort,
    identifyBots: identifyBots,
    buildChatUrl: buildChatUrl,
    standardInvitation: standardInvitation,
    planFromOrganizations: planFromOrganizations,
    workspaceResult: workspaceResult,
    shortcutItems: shortcutItems,
    renderHome: renderHome,
    mount: mount,
    autoMount: autoMount
  };
});
