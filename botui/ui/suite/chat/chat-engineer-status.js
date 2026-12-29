"use strict";
(function () {
  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  var idle = window.gbIdle || window.setTimeout;

  function text(el, value) {
    if (!el) return;
    var v = value == null ? "" : String(value);
    if (el.textContent !== v) el.textContent = v;
  }

  function currentBot() {
    return (window.ChatState && (window.ChatState.currentBotName || window.ChatState.currentBotId)) || window.__INITIAL_BOT_NAME__ || "default";
  }

  function currentSession() {
    return (window.ChatState && window.ChatState.currentSessionId) || "";
  }

  function currentModelInfo() {
    var picker = document.getElementById("modelPicker");
    if (!picker) return { label: "", value: "" };
    var opt = picker.options[picker.selectedIndex];
    return {
      label: (opt && (opt.textContent || opt.value)) || picker.value || "",
      value: (opt && opt.value) || picker.value || ""
    };
  }

  function connectionInfo() {
    var el = document.getElementById("connectionStatus");
    var cls = (el && el.className) || "", txt = el ? (el.querySelector(".connection-text") || el).textContent || "" : "";
    txt = txt.trim();
    if (/connected|online/i.test(cls) || /online/i.test(txt)) {
      return { key: "connected", label: txt || t("chat-online", "Online") };
    }
    if (/connecting|reconnect/i.test(cls) || /connect/i.test(txt)) {
      return { key: "connecting", label: txt || t("chat-connecting", "Connecting…") };
    }
    return { key: "offline", label: txt || t("chat-offline", "Offline") };
  }

  function turnInfo() {
    try {
      if (window.GBTurn && typeof window.GBTurn.state === "function") {
        var tabId = (window.GBMultiChat && window.GBMultiChat.activeId) ||
          (window.GBTabs && window.GBTabs.state && window.GBTabs.state.activeTabId) ||
          "tab-default";
        var st = window.GBTurn.state({ tabId: tabId });
        if (st && st !== "idle") {
          if (st === "streaming") return t("chat-status-streaming", "Streaming");
          if (st === "thinking" || st === "queued") return t("chat-status-thinking", "Thinking");
          if (st === "error") return t("chat-status-error", "Error");
          if (st === "cancelled" || st === "stopped") return t("chat-status-stopped", "Stopped");
          return st;
        }
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "turnInfo") : console.error("turnInfo", e); }
    return t("chat-status-idle", "Idle");
  }

  async function copySession() {
    var sid = currentSession();
    if (!sid) return;
    try {
      await gbCopyText(sid);
      var btn = document.getElementById("chatStatusCopySession");
      if (btn) {
        btn.dataset.copied = "1"; btn.title = t("chat-status-copied", "Copied");
        setTimeout(function () { btn.dataset.copied = ""; btn.title = t("chat-status-copy-session", "Copy session id"); }, 1200);
      }
      if (typeof window.showToast === "function") window.showToast(t("chat-status-copied", "Copied"), "success");
    } catch (e) { window.gbLogError ? gbLogError(e, "setTimeout") : console.error("setTimeout", e); }
  }

  function ensureStrip() {
    var wrapper = document.getElementById("chatContentWrapper");
    if (!wrapper || document.getElementById("chatEngineerStatus")) return document.getElementById("chatEngineerStatus");
    var strip = document.createElement("div");
    strip.id = "chatEngineerStatus"; strip.className = "gb-chat-engineer-status";
    strip.setAttribute("role", "status"); strip.setAttribute("aria-live", "polite");
    strip.innerHTML =
      '<span class="gb-chat-es-item gb-chat-es-conn" data-state="connecting">' +
        '<span class="gb-chat-es-dot" aria-hidden="true"></span>' +
        '<span id="chatStatusConnText" class="gb-chat-es-text"></span>' +
      '</span>' +
      '<span class="gb-chat-es-sep" aria-hidden="true">·</span>' +
      '<span class="gb-chat-es-item"><span class="gb-chat-es-label" data-i18n="chat-status-bot">Bot</span> <span id="chatStatusBot" class="gb-chat-es-value"></span></span>' +
      '<span class="gb-chat-es-sep" aria-hidden="true">·</span>' +
      '<span class="gb-chat-es-item"><span class="gb-chat-es-label" data-i18n="chat-status-session">Session</span> <span id="chatStatusSession" class="gb-chat-es-value gb-chat-es-mono"></span>' +
        '<button type="button" id="chatStatusCopySession" class="gb-chat-es-copy" aria-label="' + t("chat-status-copy-session", "Copy session id") + '" title="' + t("chat-status-copy-session", "Copy session id") + '">⧉</button>' +
      '</span>' +
      '<span class="gb-chat-es-sep" aria-hidden="true">·</span>' +
      '<span class="gb-chat-es-item gb-chat-es-model"><span class="gb-chat-es-label" data-i18n="chat-status-model">Model</span> ' +
        '<span id="chatStatusModelLogo" class="gb-chat-es-logo" aria-hidden="true"></span>' +
        '<span id="chatStatusModel" class="gb-chat-es-value"></span></span>' +
      '<span class="gb-chat-es-sep" aria-hidden="true">·</span>' +
      '<span class="gb-chat-es-item"><span class="gb-chat-es-label" data-i18n="chat-status-state">State</span> <span id="chatStatusTurn" class="gb-chat-es-value"></span></span>' +
      '<span id="chatStatusMcp" class="gb-chat-es-item" hidden></span>';

    var header = document.getElementById("chatConversationHeader") || document.getElementById("chatHeaderActions");
    wrapper.insertBefore(strip, header && header.parentNode === wrapper ? header.nextSibling : wrapper.firstChild);
    var copyBtn = document.getElementById("chatStatusCopySession");
    if (copyBtn) copyBtn.addEventListener("click", copySession);
    return strip;
  }

  function update() {
    var strip = ensureStrip();
    if (!strip) return;
    var conn = connectionInfo();
    var connItem = strip.querySelector(".gb-chat-es-conn");
    var bot = currentBot();
    var sid = currentSession();
    var shortSid = sid ? (sid.length > 12 ? sid.slice(0, 8) + "…" + sid.slice(-4) : sid) : t("chat-status-no-session", "—");
    var modelInfo = currentModelInfo();
    var model = modelInfo.label || "—";
    var turn = turnInfo();
    if (connItem) connItem.dataset.state = conn.key;
    text(document.getElementById("chatStatusConnText"), conn.label);
    text(document.getElementById("chatStatusBot"), bot);
    var sessEl = document.getElementById("chatStatusSession");
    text(sessEl, shortSid);
    if (sessEl) sessEl.title = sid || "";
    var copyBtn = document.getElementById("chatStatusCopySession");
    if (copyBtn) copyBtn.disabled = !sid;
    var logo = document.getElementById("chatStatusModelLogo");
    if (logo) {
      var P = window.GBChatAssistantParity;
      logo.innerHTML = P && typeof P.engineLogo === "function"
        ? P.engineLogo(modelInfo.value, modelInfo.label, "", "") : "";
    }
    text(document.getElementById("chatStatusModel"), model);
    text(document.getElementById("chatStatusTurn"), turn);
    var mcp = document.getElementById("chatStatusMcp");
    if (mcp) {
      var multi = window.GBMultiChat;
      var tabId = (multi && multi.activeId) || (window.GBTabs && window.GBTabs.state && window.GBTabs.state.activeTabId);
      var tab = multi && multi.tabs && multi.tabs[tabId];
      var botId = tabId && tabId !== "tab-default" && !(tab && tab.usesStockDom)
        ? tab && tab.botId : window.ChatState && window.ChatState.currentBotId;
      var palette = window.vibeMcpPalette;
      var summary = palette && typeof palette.status === "function" && palette.status(botId);
      mcp.hidden = !summary;
      text(mcp, summary ? "MCP · " + summary : "");
    }
  }

  var scheduled = false;
  function scheduleUpdate() {
    if (scheduled) return;
    scheduled = true;
    idle(function () { scheduled = false; update(); });
  }

  function bind() {
    idle(function () { ensureStrip(); update(); });
    var conn = document.getElementById("connectionStatus");
    if (conn && typeof MutationObserver !== "undefined") {
      try {
        new MutationObserver(scheduleUpdate).observe(conn, { attributes: true, childList: true, subtree: true, characterData: true });
      } catch (e) { window.gbLogError ? gbLogError(e, "bind") : console.error("bind", e); }
    }
    var picker = document.getElementById("modelPicker");
    if (picker) picker.addEventListener("change", scheduleUpdate);
    window.addEventListener("gb-chat-session-changed", scheduleUpdate);
    document.addEventListener("gb:vibe-mcp-status", scheduleUpdate);
    document.addEventListener("gb-chat-session-changed", scheduleUpdate);
    document.addEventListener("gb-chat-turn-state", scheduleUpdate);
    window.addEventListener("focus", scheduleUpdate);
    setInterval(scheduleUpdate, 2000);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
  window.gbUpdateEngineerStatus = update;
})();
