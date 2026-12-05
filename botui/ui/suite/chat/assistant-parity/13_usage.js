"use strict";
/* Chat / assistant parity — usage & limits drawer + composer Fast toggle. Ported from assistant
   `17_usage.js:143-259` (drawer, Fast `:12-24,90-113`), `10i_settings_limits.js:72-118` (bars/reset)
   `10k_limits_refresh.js:49-85`. Numbers come from `/api/llm/limits` (local capacity from
   `/api/llm/config/modes`). A missing source is explained, never drawn as a zero. */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var FAST_KEY = "gb-fast-available";   // persisted Fast preference (assistant A.fastEnabled)
  var mounted = false, drawer = null, opener = null;
  var limits = { engines: [], at: 0, failed: false, checkedAt: "", pending: null }, modes = { data: null, failed: false, pending: null };
  var product = { fast: false };
  var WINDOWS = { "5h": "chat-usage-window-5h", weekly: "chat-usage-window-weekly", requests: "chat-usage-window-requests", tokens: "chat-usage-window-tokens", input_tokens: "chat-usage-window-input", output_tokens: "chat-usage-window-output", daily: "chat-usage-window-daily", weekly_opus: "chat-usage-window-weekly-opus", weekly_sonnet: "chat-usage-window-weekly-sonnet", plan: "chat-usage-window-plan" };
  var STATUS = { allowed: "chat-usage-status-within", allowed_warning: "chat-usage-status-warning", rejected: "chat-usage-status-rejected" };
  var HOW = { live: ["chat-usage-how-live", "read from the service on refresh"], turns: ["chat-usage-how-answer", "reported with each answer"], headers: ["chat-usage-how-answer", "reported with each answer"], none: ["chat-usage-how-none", "it only says so when the quota runs out"] };
  var SOURCE = { "codex-session": ["chat-usage-source-session", "agent session"], "codex-service": ["chat-usage-source-service", "read from the service"], "agent-turn": ["chat-usage-source-turn", "agent's last answer"], "response-headers": ["chat-usage-source-headers", "provider response"] };
  var SILENT = {
    "codex-cli": ["chat-usage-silent-codex", "Codex has not reported its quota yet. Tap Refresh to read it now, or send a message with Codex."],
    "claude-code": ["chat-usage-silent-claude", "Claude Code reports its quota with each answer and has not answered since the server started. You can also see it on claude.ai, under Settings › Usage."],
    antigravity: ["chat-usage-silent-antigravity", "Antigravity does not report limits here. Check the quota in Antigravity itself, signed in with the same Google account."],
    "chatgpt-plan": ["chat-usage-silent-plan", "The plan reports its limits with each answer, and there has been no answer since the server started."]
  };

  function t(key, fallback, params) { return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback; }
  function locale() { return document.documentElement.getAttribute("lang") || undefined; }
  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls; if (text) node.textContent = text;
    return node;
  }
  function num(value) {
    if (typeof value !== "number") return "";
    try { return typeof window.gbFormatNumber === "function" ? window.gbFormatNumber(value, {}, locale()) : new Intl.NumberFormat(locale()).format(value); } catch (error) { return String(value); }
  }
  function hhmm(date) { return String(date.getHours()).padStart(2, "0") + ":" + String(date.getMinutes()).padStart(2, "0"); }
  function fmt(date, opts) {
    try { return new Intl.DateTimeFormat(locale(), opts).format(date); } catch (error) { return ""; }
  }
  function whenText(date) {
    if (date.toDateString() === new Date().toDateString()) return hhmm(date);
    return (fmt(date, { day: "2-digit", month: "2-digit" }) || date.toLocaleDateString()) + " " + hhmm(date);
  }
  function headers() {
    var h = {};
    try {
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        var all = window.GBShared.auth.headers();
        Object.keys(all).forEach(function (key) { h[key] = all[key]; });
      }
      var token = (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
        (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
        sessionStorage.getItem("gb-access-token") || "";
      if (token) h.Authorization = "Bearer " + token;
    } catch (error) {   }
    return h;
  }
  function readJson(url) {
    return fetch(url, { credentials: "same-origin", cache: "no-store", headers: headers() })
      .then(function (response) { if (!response.ok) throw new Error("HTTP " + response.status); return response.json(); });
  }
  function loadLimits(fresh) {
    if (limits.pending) return limits.pending;
    var call = readJson(fresh ? "/api/llm/limits?refresh=1" : "/api/llm/limits").then(function (data) {
      limits.failed = false;
      limits.engines = data && Array.isArray(data.engines) ? data.engines : [];
      limits.checkedAt = (data && data.checked_at) || "";
      limits.at = Date.now();
      return limits;
    }, function () { limits.failed = true; return limits; })   // last known engines stay, labelled
      .then(function (value) { if (limits.pending === call) limits.pending = null; paintTrigger(); if (drawer && !drawer.hidden) renderDrawer(); return value; });
    limits.pending = call;
    return call;
  }
  function loadModes() {
    if (modes.pending) return modes.pending;
    var call = readJson("/api/llm/config/modes").then(function (data) {
      modes.data = data || null; modes.failed = !data; return modes;
    }, function () { modes.data = null; modes.failed = true; return modes; })   // admin-only: no hardware line
      .then(function (value) { if (modes.pending === call) modes.pending = null; return value; });
    modes.pending = call;
    return call;
  }
  function loadProduct() {
    if (window.productConfig && typeof window.productConfig.fast_available === "boolean") { product.fast = window.productConfig.fast_available === true; paintFast(); return Promise.resolve(product); }
    return readJson("/api/product").then(function (data) {
      product.fast = !!(data && data.fast_available === true); paintFast(); return product;
    }, function () { product.fast = false; paintFast(); return product; });   // cannot confirm: keep hidden
  }

  function pctOf(window) {
    if (typeof window.used_percent === "number") return Math.max(0, Math.min(100, Math.round(window.used_percent)));
    if (typeof window.limit === "number" && window.limit > 0 && typeof window.remaining === "number") return Math.max(0, Math.min(100, Math.round((window.limit - window.remaining) / window.limit * 100)));
    return null;
  }
  function tone(pct) { return pct >= 85 ? "is-danger" : pct >= 60 ? "is-warn" : "is-ok"; }
  function windowName(name) { return WINDOWS[name] ? t(WINDOWS[name], String(name || "")) : String(name || ""); }
  function statusText(status) { return STATUS[status] ? t(STATUS[status], String(status)) : ""; }
  function valueText(window) {
    var hasLimit = typeof window.limit === "number", hasLeft = typeof window.remaining === "number";
    if (hasLimit && hasLeft) return t("chat-usage-value-left-of", "{ $remaining } of { $limit } left", { remaining: num(window.remaining), limit: num(window.limit) });
    if (hasLeft) return t("chat-usage-value-left", "{ $remaining } left", { remaining: num(window.remaining) });
    return hasLimit ? t("chat-usage-value-limit", "Limit { $limit }", { limit: num(window.limit) }) : "";
  }
  function resetText(iso) {
    var date = iso ? new Date(iso) : null, now = new Date();
    if (!date || isNaN(date.getTime()) || date <= now) return t("chat-usage-reset-unknown", "Reset time not reported");
    if (date.getHours() === 0 && date.getMinutes() === 0 && date - now <= 86400000) return t("chat-usage-reset-midnight", "Renews at midnight");
    if (date.toDateString() === now.toDateString()) return t("chat-usage-reset-at", "Renews at { $time }", { time: hhmm(date) });
    var when = date - now < 6 * 86400000 ? (fmt(date, { weekday: "short" }) + " " + hhmm(date)).trim() : whenText(date);
    return t("chat-usage-reset-on", "Renews { $when }", { when: when });
  }
  function barsOf(engine) {
    return ((engine && engine.windows) || []).map(function (window) {
      var pct = pctOf(window), said = statusText(window.status);
      if (pct === null && !said) return null;
      return { label: windowName(window.name), pct: pct,
        tone: pct !== null ? tone(pct) : (window.status === "allowed_warning" ? "is-warn" : "is-ok"),
        value: [said, valueText(window)].filter(Boolean).join(" · "), reset: resetText(window.resets_at) };
    }).filter(Boolean);
  }
  function tightest(engine) {
    var best = null;
    ((engine && engine.windows) || []).forEach(function (window) {
      var pct = pctOf(window);
      if (pct !== null && (best === null || pct > best.pct)) best = { pct: pct, window: window };
    });
    return best;
  }
  function howText(engine) {
    if (engine && engine.source === "codex-service") return "";
    var reports = engine && (engine.reports || (engine.kind === "api_key" || engine.kind === "free" ? "headers" : ""));
    return HOW[reports] ? t(HOW[reports][0], HOW[reports][1]) : "";
  }
  function provenance(engine) {
    var seen = engine && engine.observed_at ? t("chat-usage-seen", "seen { $when }", { when: whenText(new Date(engine.observed_at)) }) : "";
    var source = SOURCE[engine && engine.source];
    var parts = [howText(engine), source ? t(source[0], source[1]) : "", seen].filter(Boolean);
    return parts.length ? t("chat-usage-provenance", "How this was read: { $parts }", { parts: parts.join(" · ") }) : "";
  }
  function silentText(engine) {
    if (engine && SILENT[engine.provider]) return t(SILENT[engine.provider][0], SILENT[engine.provider][1]);
    return engine && engine.kind === "api_key" ? t("chat-usage-silent-api-key", "This provider has not sent limits yet. They arrive with each answer, when the provider reports them.") : "";
  }
  function engineTitle(engine) {
    if (engine.kind === "local" || engine.kind === "free") {
      var named = typeof P.engineNameByLimitKind === "function" ? P.engineNameByLimitKind(engine.kind, "group") : "";
      if (named) return named;
    }
    return String(engine.label || engine.provider || "");
  }
  function localHardware() {
    var local = modes.data ? (modes.data.modes || []).filter(function (mode) { return mode.id === "local"; })[0] : null;
    var hardware = local && local.hardware;
    if (!hardware || !hardware.device) return "";
    return typeof hardware.vram_gb === "number" && hardware.vram_gb > 0
      ? t("chat-usage-local-hw", "{ $device } · { $vram } GB of video memory", { device: hardware.device, vram: num(hardware.vram_gb) })
      : String(hardware.device);
  }
  function currentTarget() {
    if (!P.engine || typeof P.engine.current !== "function") return null;
    try { return P.engine.current(); } catch (error) { return null; }
  }
  function currentEngine() {
    var target = currentTarget();
    if (!target) return null;
    var list = limits.engines || [], value = String(target.value || "");
    var sub = /^sub:([^/]+)/.exec(value), acct = /^acct:([^/]+)\//.exec(value);
    function pick(kind, provider) {
      var wanted = String(provider || "").toLowerCase();
      return list.filter(function (engine) {
        if (!engine || engine.kind !== kind) return false;
        var candidate = String(engine.provider || "").toLowerCase();
        return !wanted || Boolean(candidate && (candidate === wanted || candidate.indexOf(wanted) >= 0));
      })[0] || null;
    }
    if (sub) return pick("subscription", sub[1]);
    if (acct) return pick("api_key", acct[1]);
    if (target.kind === "free") return pick("free");
    if (target.kind === "local") return pick("local");
    return pick("api_key", target.host || "");
  }
  function destinationText(target) {
    if (!target) return "";
    var host = String(target.host || "");
    if (target.scope === "machine") return t("chat-engine-on-this-computer", "on this computer");
    if (target.scope === "network") return host ? t("chat-engine-network-with-host", "on your network ({ $host })", { host: host }) : t("chat-engine-on-your-network", "on your network");
    if (target.scope !== "external") return "";
    if (target.kind === "acp" && typeof P.engineName === "function") return P.engineName("acp", "detail");
    if (target.providerName) return target.providerName;
    if (target.free && typeof P.engineName === "function") return P.engineName("free", "group");
    return host ? t("chat-engine-external-with-host", "external: { $host }", { host: host }) : t("chat-engine-external", "external");
  }

  function fastOn() {
    if (!product.fast) return false;
    try { return localStorage.getItem(FAST_KEY) === "1"; } catch (error) { return false; }
  }
  function setFast(on) {
    try { localStorage.setItem(FAST_KEY, on ? "1" : "0"); } catch (error) { /* private mode */ }
    paintFast();
    if (drawer && !drawer.hidden) renderDrawer();
  }
  function paintFast() {
    var label = t("chat-usage-fast", "Fast"), toggles = document.querySelectorAll(".gb-parity-fast-toggle");
    for (var i = 0; i < toggles.length; i++) {
      var button = toggles[i], text = button.querySelector(".gb-parity-fast-label");
      button.hidden = !product.fast;
      button.setAttribute("aria-pressed", String(fastOn()));
      button.setAttribute("aria-label", label); button.title = t("chat-usage-fast-title", "Faster, shorter answers. Increases usage.");
      if (text) text.textContent = label;
    }
  }
  // A Fast turn carries `fast: true`, like assistant 02_api.js:369. Wrapping keeps the existing
  // send guards in the chain (11_send_guard.js:208-218, chat-send_b.js:246-254).
  function wrapSend() {
    var real = window.sendMessage;
    if (typeof real !== "function" || real.__gbFastFlag) return;
    var wrapped = function (text, extra) {
      if (!fastOn()) return real.apply(this, arguments);
      var merged = {};
      if (extra && typeof extra === "object") Object.keys(extra).forEach(function (key) { merged[key] = extra[key]; });
      if (typeof merged.fast === "undefined") merged.fast = true;
      return real.call(this, text, merged);
    };
    wrapped.__gbExternalGuard = real.__gbExternalGuard; wrapped.__gbBusySendGuard = real.__gbBusySendGuard;
    wrapped.__gbFastFlag = true; window.sendMessage = wrapped;
  }

  var GAUGE = '<svg class="gb-parity-usage-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M12 14l4-4"/><path d="M3.5 18a9.5 9.5 0 1 1 17 0"/></svg>';
  var CLOSE = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  function note(text, extra) { return el("p", "gb-parity-usage-note" + (extra ? " " + extra : ""), text); }

  function composerMeta() {
    var form = document.getElementById("chatForm");
    if (!form || document.getElementById("gbParityComposerMeta")) return;
    var box = el("div", "gb-parity-composer-meta");
    box.id = "gbParityComposerMeta";
    box.innerHTML = '<button type="button" class="gb-parity-usage-trigger" aria-controls="gbParityUsageDrawer" aria-expanded="false">' +
      GAUGE + '<span class="gb-parity-usage-pct">\u2014</span></button>' +
      '<button type="button" class="gb-parity-fast-toggle" aria-pressed="false" hidden>' +
      '<span class="gb-parity-fast-label"></span><span class="gb-parity-fast-track"></span></button>';
    box.querySelector(".gb-parity-usage-trigger").setAttribute("aria-label", t("chat-usage-trigger", "View usage and limits"));
    var send = document.getElementById("sendBtn");
    if (send && send.parentNode === form) form.insertBefore(box, send);
    else form.appendChild(box);
  }
  function checkedText() {
    if (limits.failed) return "";
    var at = limits.checkedAt ? new Date(limits.checkedAt) : (limits.at ? new Date(limits.at) : null);
    return !at || isNaN(at.getTime()) ? "" : t("chat-usage-checked-at", "Updated at { $time }", { time: hhmm(at) });
  }
  function place() {
    if (!drawer || drawer.hidden) return;
    var app = document.getElementById("chat-app"), form = document.getElementById("chatForm");
    if (!app || !form) return;
    var area = app.getBoundingClientRect(), composer = form.getBoundingClientRect();
    drawer.style.setProperty("--gb-parity-usage-bottom", Math.max(0, Math.round(area.bottom - composer.top)) + "px");
  }
  function ensureDrawer() {
    if (drawer && drawer.isConnected) return drawer;
    var app = document.getElementById("chat-app") || document.getElementById("chatContentWrapper");
    if (!app) return null;
    drawer = el("aside", "gb-parity-usage-drawer"); drawer.id = "gbParityUsageDrawer"; drawer.hidden = true;
    drawer.setAttribute("aria-labelledby", "gbParityUsageTitle");
    drawer.innerHTML = '<header class="gb-parity-usage-head"><h3 class="gb-parity-usage-title" id="gbParityUsageTitle"></h3>' +
      '<button type="button" class="gb-parity-usage-close"></button></header>' +
      '<div class="gb-parity-usage-tools"><button type="button" class="gb-parity-usage-refresh"></button>' +
      '<span class="gb-parity-usage-checked" role="status" aria-live="polite"></span></div>' +
      '<div class="gb-parity-usage-body"></div>' +
      '<footer class="gb-parity-usage-foot"><button type="button" class="gb-parity-usage-adjust"></button></footer>';
    var close = drawer.querySelector(".gb-parity-usage-close");
    close.innerHTML = CLOSE;
    app.appendChild(drawer);
    close.addEventListener("click", function () { setOpen(false, true); });
    drawer.querySelector(".gb-parity-usage-refresh").addEventListener("click", function () {
      refreshAll(this, drawer.querySelector(".gb-parity-usage-checked"));
    });
    drawer.querySelector(".gb-parity-usage-adjust").addEventListener("click", function () {
      setOpen(false);
      if (window.openApp) window.openApp("settings");
      else window.location.hash = "#limits";
      window.setTimeout(function () {
        if (typeof window.GBSettingsActivateSection === "function") { window.GBSettingsActivateSection("limits"); return; }
        var nav = document.querySelector('a.nav-item[href="#limits"], [data-section="limits"]');
        if (nav && typeof nav.click === "function") nav.click();
      }, 250);
    });
    renderDrawer();
    return drawer;
  }

  function setOpen(open, returnFocus) {
    if (!ensureDrawer()) return;
    drawer.hidden = !open;
    var triggers = document.querySelectorAll(".gb-parity-usage-trigger");
    for (var i = 0; i < triggers.length; i++) triggers[i].setAttribute("aria-expanded", String(open));
    if (!open) {
      if (returnFocus && opener && opener.isConnected) opener.focus();
      return;
    }
    place();
    renderDrawer();
    var close = drawer.querySelector(".gb-parity-usage-close");
    if (close) close.focus();
    var repaint = function () { if (drawer && !drawer.hidden) renderDrawer(); };
    loadLimits(false).then(repaint); loadModes().then(repaint);
  }
  function toggleDrawer(button) {
    if (!ensureDrawer()) return;
    if (!drawer.hidden) return setOpen(false, true);
    opener = button;
    setOpen(true);
  }
  function refreshAll(button, status) {
    if (button.disabled) return;
    button.disabled = true;
    button.setAttribute("aria-busy", "true");
    status.textContent = t("chat-usage-refreshing", "Refreshing…");
    Promise.all([loadLimits(true), loadModes()]).then(function () {
      button.disabled = false;
      button.removeAttribute("aria-busy");
      status.textContent = limits.failed ? t("chat-usage-refresh-failed", "Could not refresh now.") : checkedText();
      renderDrawer();
    });
  }
  function barRow(bar) {
    var row = el("div", "gb-parity-usage-bar " + bar.tone), top = el("div", "gb-parity-usage-bar-top");
    top.append(el("span", "", bar.label), el("b", "", bar.pct === null ? "" : bar.pct + "%"));
    var track = el("div", "gb-parity-usage-bar-track"), foot = el("div", "gb-parity-usage-bar-foot");
    track.innerHTML = '<i class="gb-parity-usage-bar-fill" style="width:' + (bar.pct || 0) + '%"></i>';
    foot.append(el("span", "", bar.value), el("span", "", bar.reset));
    row.append(top, track, foot);
    return row;
  }
  function engineBlock(engine, isCurrent) {
    var box = el("div", "gb-parity-usage-engine" + (isCurrent ? " is-current" : ""));
    var head = el("div", "gb-parity-usage-engine-head");
    head.appendChild(el("strong", "gb-parity-usage-engine-name", engineTitle(engine)));
    if (isCurrent) head.appendChild(el("span", "gb-parity-usage-tag", t("chat-usage-current", "In use")));
    var tight = tightest(engine), pct = el("b", "gb-parity-usage-pct");
    pct.textContent = engine.unlimited ? "\u221E" : tight ? tight.pct + "%" : "\u2014";
    pct.className += engine.unlimited ? " is-ok" : tight ? " " + tone(tight.pct) : "";
    if (engine.unlimited) pct.setAttribute("aria-label", t("chat-usage-unlimited", "No quota"));
    head.appendChild(pct);
    box.appendChild(head);
    var bars = barsOf(engine);
    if (engine.unlimited && !bars.length) box.appendChild(note(t("chat-usage-local-open", "No quota and no cost. The limit is the capacity of this computer.")));
    bars.forEach(function (bar) { box.appendChild(barRow(bar)); });
    if (engine.kind === "local" && localHardware()) box.appendChild(note(localHardware(), "gb-parity-usage-hw"));
    if (provenance(engine)) box.appendChild(note(provenance(engine), "gb-parity-usage-how"));
    if (engine.refresh_failed) box.appendChild(note(t("chat-usage-refresh-note", "Could not read it now; showing the last known value.")));
    if (!bars.length && !engine.unlimited) box.appendChild(note(silentText(engine) || t("chat-usage-no-bars", "This engine does not report limits or reset times. Check with the provider.")));
    return box;
  }

  function renderDrawer() {
    if (!drawer) return;
    var title = drawer.querySelector(".gb-parity-usage-title"), close = drawer.querySelector(".gb-parity-usage-close");
    var refresh = drawer.querySelector(".gb-parity-usage-refresh"), adjust = drawer.querySelector(".gb-parity-usage-adjust");
    var checked = drawer.querySelector(".gb-parity-usage-checked");
    if (title) title.textContent = t("chat-usage-title", "Usage and limits");
    if (close) { close.setAttribute("aria-label", t("chat-usage-close", "Close")); close.title = t("chat-usage-close", "Close"); }
    if (refresh) refresh.textContent = t("chat-usage-refresh", "Refresh");
    if (adjust) adjust.textContent = t("chat-usage-adjust", "Adjust limits in Settings");
    var body = drawer.querySelector(".gb-parity-usage-body");
    if (!body) return;
    body.replaceChildren();
    var target = currentTarget(), label = target && (target.label || target.model) ? String(target.label || target.model) : "";
    var where = destinationText(target);
    body.appendChild(el("p", "gb-parity-usage-model", label ? (where ? label + " \u00B7 " + where : label) : t("chat-usage-no-model", "No active model")));
    body.appendChild(el("div", "gb-parity-usage-label", t("chat-usage-limits", "Limits")));
    var engines = limits.engines || [], empty = limits.failed ? t("chat-usage-unavailable", "Usage limits are unavailable right now.") : limits.pending && !limits.at ? t("chat-usage-loading", "Reading the limits…") : t("chat-usage-empty", "This server does not report engine limits.");
    if (!engines.length) body.appendChild(note(empty));
    else {
      if (limits.failed) body.appendChild(note(t("chat-usage-refresh-note", "Could not read it now; showing the last known value.")));
      var current = currentEngine();
      engines.forEach(function (engine) { body.appendChild(engineBlock(engine, engine === current)); });
    }
    if (checked) checked.textContent = limits.failed ? "" : checkedText();
  }
  function paintTrigger() {
    var current = currentEngine(), tight = current ? tightest(current) : null, open = Boolean(current && current.unlimited);
    var triggers = document.querySelectorAll(".gb-parity-usage-trigger");
    for (var i = 0; i < triggers.length; i++) {
      var button = triggers[i], pct = button.querySelector(".gb-parity-usage-pct");
      if (!pct) continue;
      pct.textContent = open ? "\u221E" : tight ? tight.pct + "%" : "\u2014";
      pct.className = "gb-parity-usage-pct" + (open ? " is-ok" : tight ? " " + tone(tight.pct) : "");
      var title = [t("chat-usage-trigger", "View usage and limits")];
      if (open) title.push(t("chat-usage-unlimited", "No quota"));
      else if (tight) title.push(windowName(tight.window.name) + ": " + tight.pct + "%");
      else if (current) title.push(t("chat-usage-no-bars", "This engine does not report limits or reset times. Check with the provider."));
      button.title = title.join(" \u00B7 ");
      button.setAttribute("aria-label", button.title);
    }
  }
  function whenFormReady(callback) {
    if (document.getElementById("chatForm")) { callback(); return; }
    var observer = new MutationObserver(function () {
      if (!document.getElementById("chatForm")) return;
      observer.disconnect();
      callback();
    });
    observer.observe(document.body, { childList: true, subtree: true }); window.setTimeout(function () { observer.disconnect(); }, 30000);
  }
  function onEscape(event) {
    if (event.key !== "Escape" || !drawer || drawer.hidden) return;
    event.stopPropagation();
    setOpen(false, true);
  }
  function onClick(event) {
    if (!event.target || !event.target.closest) return;
    var trigger = event.target.closest(".gb-parity-usage-trigger");
    if (trigger) { event.preventDefault(); toggleDrawer(trigger); return; }
    if (event.target.closest(".gb-parity-fast-toggle")) { event.preventDefault(); setFast(!fastOn()); }
  }
  function bindSend() {
    wrapSend();
    window.setTimeout(wrapSend, 1300);   // after 11_send_guard.js reinstalls its wrapper
  }

  function mount() {
    if (mounted) return;
    mounted = true;
    whenFormReady(function () { composerMeta(); ensureDrawer(); paintFast(); bindSend(); });
    document.addEventListener("click", onClick);
    document.addEventListener("keydown", onEscape, true);
    document.addEventListener("change", function (event) {
      if (event.target && event.target.id === "modelPicker") { paintTrigger(); if (drawer && !drawer.hidden) renderDrawer(); }
    }, true);
    window.addEventListener("resize", place);
    window.addEventListener("localeChanged", function () { paintFast(); paintTrigger(); if (drawer && !drawer.hidden) renderDrawer(); });
    window.addEventListener("gb-chat-ready", function () {
      composerMeta(); ensureDrawer(); paintFast(); bindSend();
      limits.at = 0;
      loadLimits(false).then(paintTrigger);
    });
    window.addEventListener("gb-chat-session-changed", paintTrigger);
    window.addEventListener("gb:auth:login", function () { limits.at = 0; loadProduct(); loadLimits(false).then(paintTrigger); });
    loadProduct();
    loadLimits(false).then(paintTrigger);
  }

  P.usage = { mount: mount, close: function () { setOpen(false, true); }, fastOn: fastOn, setFast: setFast,
    open: function () { var trigger = document.querySelector(".gb-parity-usage-trigger"); if (trigger) toggleDrawer(trigger); },
    fastAvailable: function () { return product.fast; }, refresh: function () { return loadLimits(true); },
    limits: function () { return limits; }, currentEngine: currentEngine };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount, { once: true });
  else mount();
})();
