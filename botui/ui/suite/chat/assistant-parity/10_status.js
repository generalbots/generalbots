"use strict";
/* Chat / assistant parity — model + destination status line.
   `/api/llm/config` carries the same fields the assistant reads, but it is
   admin-only; `/api/chat/models` exposes the bot's `destination` to every chat
   user, so it is the fallback for non-admins. Unknown data hides the line. */
(function () {
  var P = window.GBChatAssistantParity = window.GBChatAssistantParity || {};
  var mounted = false;
  var pending = null;

  var state = {
    loaded: false,
    config: false,
    mode: "",
    model: "",
    defaultModel: "",
    destination: null,
    tiers: {},
    accounts: [],
    agents: []
  };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function headers() {
    var h = {};
    try {
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        var all = window.GBShared.auth.headers();
        Object.keys(all).forEach(function (key) { h[key] = all[key]; });
      }
    } catch (error) {   }
    try {
      var token = (typeof window.getChatAccessToken === "function" && window.getChatAccessToken()) ||
        (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) ||
        sessionStorage.getItem("gb-access-token") || "";
      if (token) h.Authorization = "Bearer " + token;
    } catch (error) {   }
    return h;
  }

  function get(url) {
    return fetch(url, { credentials: "same-origin", cache: "no-store", headers: headers() })
      .then(function (response) { return response.ok ? response.json() : null; })
      .catch(function () { return null; });
  }

  function botName() {
    return (window.ChatState && window.ChatState.currentBotName) ||
      window.__INITIAL_BOT_NAME__ || "";
  }

  function rememberMode(mode) {
    if (!mode) return;
    try { localStorage.setItem("gb-engine-mode", mode); }
    catch (error) {   }
  }

  function shortModel(model) {
    var value = String(model || "").trim();
    if (!value) return "";
    if (value.indexOf("sub:") === 0) value = value.slice(4).split("/").pop();
    return value.replace(/^acct:[^/]+\//, "").replace(/\.gguf$/i, "");
  }

  function engineName(kind, tier) {
    if (typeof P.engineName === "function") return P.engineName(kind, tier || "group");
    return kind === "free" ? t("chat-vm-engine-free-group", "Free model") : kind;
  }

  function findAccount(provider) {
    var wanted = String(provider || "").toLowerCase();
    if (!wanted) return null;
    for (var i = 0; i < state.accounts.length; i++) {
      var account = state.accounts[i];
      if (!account) continue;
      var id = String(account.id || account.provider || "").toLowerCase();
      var name = String(account.name || "").toLowerCase();
      if (id === wanted || name === wanted) return account;
    }
    return null;
  }

  function findAgent(provider) {
    for (var i = 0; i < state.agents.length; i++) {
      var agent = state.agents[i];
      if (agent && String(agent.provider || "").toLowerCase() === String(provider || "").toLowerCase()) return agent;
    }
    return null;
  }

  function agentLabel(provider) {
    var agent = findAgent(provider);
    if (agent && agent.name) return agent.name;
    return String(provider || "").replace(/[-_]/g, " ");
  }

  function providerForHost(host) {
    var h = String(host || "").toLowerCase();
    if (!h) return "";
    for (var i = 0; i < state.accounts.length; i++) {
      var account = state.accounts[i];
      var known = String((account && (account.host || account.id)) || "").toLowerCase();
      if (known && (h === known || h.indexOf(known) >= 0)) return account.name || account.id || "";
    }
    return "";
  }

  function pickerValue() {
    var picker = document.getElementById("modelPicker");
    if (picker && picker.value) return String(picker.value);
    try { return localStorage.getItem("gb-model-preference") || "auto"; }
    catch (error) { return "auto"; }
  }

  function current() {
    var value = pickerValue();
    var subscription = /^sub:(.+)$/.exec(value);
    if (subscription) {
      var rest = subscription[1];
      var slash = rest.indexOf("/");
      var provider = slash > 0 ? rest.slice(0, slash) : rest;
      var modelId = slash > 0 ? rest.slice(slash + 1) : "";
      return {
        value: value,
        model: modelId,
        label: agentLabel(provider) + (modelId ? " \u00B7 " + shortModel(modelId) : ""),
        host: "sub:" + provider,
        providerName: agentLabel(provider),
        hostLabel: agentLabel(provider),
        scope: "external",
        external: true,
        free: false,
        kind: "acp"
      };
    }
    var account = /^acct:([^/]+)\/(.+)$/.exec(value);
    if (account) {
      var entry = findAccount(account[1]);
      return {
        value: value,
        model: account[2],
        label: shortModel(account[2]),
        host: (entry && (entry.host || entry.id)) || account[1],
        providerName: (entry && entry.name) || account[1],
        hostLabel: (entry && entry.name) || account[1],
        scope: "external",
        external: true,
        free: false,
        kind: "own"
      };
    }
    var tier = state.tiers[value] || null;
    var model = (tier && tier.model) || state.model || "";
    var destination = state.destination || null;
    var scope = destination && destination.scope ? String(destination.scope) : "unknown";
    var external = scope === "external" || (scope === "unknown" && state.mode === "free");
    return {
      value: value,
      model: model,
      label: shortModel(model || value),
      host: (destination && destination.host) || "",
      providerName: scope === "external" ? providerForHost(destination && destination.host) : "",
      hostLabel: "",
      scope: external ? "external" : scope,
      external: external,
      free: state.mode === "free",
      kind: state.mode === "local" ? "local" : (state.mode === "free" ? "free" : "own")
    };
  }

  function destinationText(target) {
    var scope = target.scope;
    var host = target.host || "";
    if (scope === "machine") return t("chat-engine-on-this-computer", "on this computer");
    if (scope === "network") {
      return host
        ? t("chat-engine-network-with-host", "on your network ({ $host })", { host: host })
        : t("chat-engine-on-your-network", "on your network");
    }
    if (scope !== "external") return "";
    if (target.kind === "acp") return engineName("acp", "detail").toLowerCase();
    if (target.providerName) return target.providerName;
    if (target.free) return engineName("free", "group").toLowerCase();
    return host
      ? t("chat-engine-external-with-host", "external: { $host }", { host: host })
      : t("chat-engine-external", "external");
  }

  var ARROW = '<svg class="gb-parity-engine-arrow" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true" focusable="false"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/></svg>';

  function host() {
    var el = document.getElementById("gbParityEngineStatus");
    if (el) return el;
    var form = document.getElementById("chatForm");
    if (!form || !form.parentNode) return null;
    el = document.createElement("div");
    el.id = "gbParityEngineStatus";
    el.className = "gb-parity-engine-status";
    el.setAttribute("role", "status");
    el.setAttribute("aria-live", "polite");
    el.hidden = true;
    form.parentNode.insertBefore(el, form);
    return el;
  }

  function render() {
    var el = host();
    if (!el) return;
    var target = current();
    var where = destinationText(target);
    if (!state.loaded || !target.label || !where) {
      el.hidden = true;
      el.textContent = "";
      return;
    }
    var mark = typeof P.engineLogo === "function"
      ? P.engineLogo(target.value, target.label, "", target.kind)
      : "";
    el.setAttribute("aria-label", t("chat-engine-status-label", "Model and destination"));
    el.textContent = "";
    if (mark) {
      var icon = document.createElement("span");
      icon.className = "gb-parity-engine-mark";
      icon.innerHTML = mark;
      el.appendChild(icon);
    }
    if (target.external) {
      var arrow = document.createElement("span");
      arrow.className = "gb-parity-engine-arrow-wrap";
      arrow.innerHTML = ARROW;
      el.appendChild(arrow);
    }
    var text = document.createElement("span");
    text.className = "gb-parity-engine-text" + (target.external ? " is-external" : "");
    text.textContent = target.label + " \u00B7 " + where;
    text.title = text.textContent;
    el.appendChild(text);
    el.hidden = false;
  }

  function load() {
    if (pending) return pending;
    var bot = botName();
    pending = Promise.all([
      get("/api/llm/config"),
      get("/api/chat/models" + (bot ? "?bot=" + encodeURIComponent(bot) : "")),
      get("/api/llm/accounts"),
      get("/api/ai-accounts")
    ]).then(function (results) {
      var config = results[0];
      var models = results[1];
      var accounts = results[2];
      var agents = results[3];
      state.loaded = true;
      state.config = !!(config && config.mode);
      state.mode = (config && config.mode) || "";
      state.model = (config && config.model) || (models && models.default_model) || "";
      state.defaultModel = (models && models.default_model) || state.model;
      state.destination = (config && config.endpoint_scope && config.endpoint_scope !== "unknown")
        ? { scope: config.endpoint_scope, host: config.endpoint_host || "" }
        : ((models && models.destination) || null);
      state.accounts = (accounts && accounts.accounts) || (models && models.accounts) || [];
      state.agents = (agents && agents.accounts) || [];
      state.tiers = {};
      ((models && models.tiers) || []).forEach(function (tier) {
        if (tier && tier.id) state.tiers[tier.id] = tier;
      });
      rememberMode(state.mode);
      pending = null;
      render();
      return state;
    });
    return pending;
  }

  // The chat fragment is swapped into the desktop shell after this module
  // runs, and a missing `#chatForm` makes `host()` return null, so the line
  // would never attach. Watch for the form once, then draw.
  function whenFormReady(callback) {
    if (document.getElementById("chatForm")) {
      callback();
      return;
    }
    var observer = new MutationObserver(function () {
      if (document.getElementById("chatForm")) {
        observer.disconnect();
        callback();
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
    window.setTimeout(function () { observer.disconnect(); }, 30000);
  }

  function mount() {
    if (mounted) return;
    mounted = true;
    whenFormReady(render);
    load();
    document.addEventListener("change", function (event) {
      if (event.target && event.target.id === "modelPicker") render();
    }, true);
    window.addEventListener("gb-chat-session-changed", function () { load(); });
    window.addEventListener("gb:auth:login", function () { load(); });
    window.addEventListener("gb-chat-ready", function () { load(); });
    window.addEventListener("localeChanged", function () { render(); });
    window.addEventListener("gb-free-mode-changed", function () { render(); });
    window.setTimeout(render, 600);
    window.setTimeout(render, 2600);
    window.setTimeout(function () { load(); }, 3000);
  }

  P.engine = {
    state: state,
    mount: mount,
    load: load,
    render: render,
    current: current,
    ready: function () { return state.loaded ? Promise.resolve(state) : load(); },
    destinationText: destinationText,
    refresh: function () { pending = null; return load(); }
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount, { once: true });
  } else {
    mount();
  }
})();
