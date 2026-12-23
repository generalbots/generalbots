"use strict";

(function () {
  var MAX_ENTRIES = 100;
  var MAX_VALUE_LEN = 500;
  var owner = "";
  var revision = 0;
  var pending = "";
  var enabled = false;
  var facts = Object.create(null);

  function botId() {
    var id = window.ChatState?.currentBotId || window.__GB_SESSION__?.bot_id;
    return id && id !== "default" && id !== "00000000-0000-0000-0000-000000000000" ? id : null;
  }

  function scope() {
    var chat = window.ChatState;
    var user = window.__GB_SESSION__?.user_id;
    if (user && chat?.currentUserId && user !== chat.currentUserId) return "";
    if (!window.GBSession?.isAuthenticated?.() && !window.__GB_COOKIE_SESSION__ &&
        !window.getChatAccessToken?.() && !window.GBSecurity?.getToken?.()) return "";
    return JSON.stringify([window.GBSession?.credentialVersion?.(), user || chat?.currentUserId,
      window.GBSessionIsolation?.currentScope?.(), botId(), chat?.currentBotName]);
  }

  function clearMemory() {
    revision++;
    pending = "";
    owner = "";
    enabled = false;
    facts = Object.create(null);
  }

  function loadMemory() {
    if (owner !== scope()) clearMemory();
    return Object.assign(Object.create(null), facts);
  }

  function memoryRequest(path, init) {
    var options = Object.assign({}, init, {
      credentials: "same-origin", mode: "same-origin", cache: "no-store", redirect: "error",
    });
    if (window.GBSession?.fetch) return window.GBSession.fetch(path, options);
    var headers = options.headers || {};
    if (window.GBSecurity?.buildAuthHeaders) headers = window.GBSecurity.buildAuthHeaders(headers);
    else {
      var token = window.getChatAccessToken?.() || window.GBSecurity?.getToken?.();
      if (token) headers.Authorization = "Bearer " + token;
    }
    return fetch(path, Object.assign(options, { headers: headers }));
  }

  async function syncFromServer() {
    var active = scope();
    if (active !== owner) clearMemory();
    if (!active) return;
    var request = ++revision;
    pending = active;
    try {
      var response = await memoryRequest("/api/user/memory");
      if (request !== revision || active !== scope()) return;
      if (!response.ok) {
        if (response.status === 401 || response.status === 403) clearMemory();
        return;
      }
      var payload = await response.json();
      if (request !== revision || active !== scope()) return;
      var memories = Array.isArray(payload.memories) ? payload.memories : [];
      owner = active;
      enabled = payload.enabled !== false;
      // Replace the snapshot even when empty, so a deletion cannot be undone
      // by a previous merge. Specific rows take precedence over global rows.
      facts = Object.create(null);
      var bot = botId();
      var count = 0;
      if (enabled) memories.forEach(function (entry) {
        if (!entry || !entry.key || (entry.bot_id && entry.bot_id !== bot)) return;
        if (facts[entry.key] && (!entry.bot_id || facts[entry.key].bot_id)) return;
        if (!facts[entry.key] && count >= MAX_ENTRIES) return;
        if (!facts[entry.key]) count++;
        facts[entry.key] = { value: String(entry.value || "").substring(0, MAX_VALUE_LEN),
          bot_id: entry.bot_id || null, _ts: Date.parse(entry.updated_at) || Date.now() };
      });
      document.dispatchEvent(new CustomEvent("gb-memory-synced"));
    } catch (e) { /* retain only the current session's in-memory snapshot */ }
    finally {
      if (request === revision) pending = "";
    }
  }

  function remember(key, value) {
    if (!key || typeof key !== "string" || !enabled || owner !== scope()) return;
    var keys = Object.keys(facts);
    if (keys.length >= MAX_ENTRIES && !(key in facts)) {
      var oldest = keys.sort(function (a, b) { return facts[a]._ts - facts[b]._ts; })[0];
      delete facts[oldest];
    }
    revision++;
    pending = "";
    var bot = facts[key] ? facts[key].bot_id : botId();
    facts[key] = { value: String(value).substring(0, MAX_VALUE_LEN), bot_id: bot, _ts: Date.now() };
    memoryRequest("/api/user/memory", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ key: key, value: String(value), bot_id: bot }),
    }).catch(function () { /* offline */ });
  }

  function forget(key) {
    if (!enabled || owner !== scope() || !facts[key] || !key || key === "." || key === "..") return;
    var bot = facts[key].bot_id || "global";
    revision++;
    pending = "";
    delete facts[key];
    memoryRequest("/api/user/memory/" + encodeURIComponent(key) +
      "?scope=" + encodeURIComponent(bot), { method: "DELETE" }).catch(function () { /* offline */ });
  }

  function getMemorySummary() {
    var mem = loadMemory();
    var keys = Object.keys(mem);
    if (keys.length === 0) return null;
    var lines = keys.map(function (k) { return k + ": " + mem[k].value; });
    return lines.join("; ");
  }

  function getMemoryEntries() {
    var mem = loadMemory();
    var result = [];
    Object.keys(mem).forEach(function (k) { result.push({ key: k, value: mem[k].value }); });
    return result;
  }

  window.addEventListener("gb:auth:logout", clearMemory);
  window.addEventListener("gb:session:cleared", clearMemory);
  window.addEventListener("gb:auth:login", function () { clearMemory(); syncFromServer(); });
  window.addEventListener("gb:session:ready", function (event) {
    if (!event.detail?.authenticated) clearMemory();
    // A 401 can dispatch session:ready while the first read is still pending.
    else if (scope() !== owner && scope() !== pending) syncFromServer();
  });
  window.addEventListener("gb-chat-session-changed", syncFromServer);
  document.addEventListener("gb-memory-changed", function (event) {
    clearMemory();
    if (event.detail?.enabled !== false) syncFromServer();
  });

  document.addEventListener("gb-ws-frame", function (e) {
    var data = e.detail;
    if (!data) return;
    if (data.type === "memory_update" || data.message_type === "memory_update") {
      var updates = data.memories || data.facts || [];
      if (Array.isArray(updates)) {
        updates.forEach(function (entry) {
          if (!entry || (entry.bot_id && entry.bot_id !== botId())) return;
          if (entry.forget) forget(entry.key);
          else remember(entry.key, entry.value);
        });
      }
    }
  });

  syncFromServer();
  document.addEventListener("gb-chat-ready", syncFromServer);

  window.ChatMemory = {
    syncFromServer: syncFromServer,
    remember: remember,
    forget: forget,
    getMemorySummary: getMemorySummary,
    getMemoryEntries: getMemoryEntries,
    clearMemory: clearMemory,
    loadMemory: loadMemory,
  };
})();
