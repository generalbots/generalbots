"use strict";

/*
 * #3707 — response-options state.
 *
 * The chat controls keep one preference record per bot/session. This module
 * owns reading and writing that record; the popup module renders it. Keeping
 * the state separate lets the popup stay small and keeps the existing
 * window.GBChatControls API for chat-send and agent-parity callers.
 */
(function () {
  var DEFAULTS = {
    web: true,
    mediaType: "auto",
    agent: true,
    appAutomation: true,
  };

  var MEDIA_TYPES = [
    ["auto", "Auto"],
    ["app-inline", "Inline: app-inline (HTML/HTMX)"],
    ["markdown", "Inline: markdown/rich text"],
    ["svg-inline", "Inline: SVG"],
    ["docx", "Document: .docx"],
    ["xlsx", "Document: .xlsx"],
    ["pptx", "Document: .pptx"],
    ["pdf", "Document: .pdf"],
    ["csv", "Document: .csv"],
    ["md", "Document: .md/.txt"],
    ["html", "Document: .html"],
    ["png", "Image: .png"],
    ["jpg", "Image: .jpg/.jpeg"],
    ["svg", "Image: .svg (file)"],
    ["webp", "Image: .webp"],
    ["mp3", "Audio/Music: .mp3"],
    ["wav", "Audio/Music: .wav"],
    ["mp4", "Video: .mp4"],
    ["ocr-json", "Analysis: OCR/JSON"],
    ["qr-barcode", "Analysis: QR/barcode result"],
    ["image-description", "Analysis: image/video description"],
  ];

  function t(key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    try {
      if (typeof window.gbT === "function") text = window.gbT(key, text, params);
    } catch (e) { /* the fallback is still usable */ }
    if (params && text) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function storageKey() {
    try {
      var bot = (window.ChatState && ChatState.currentBotId) || (window.__BOT_NAME__) || "default";
      var sid = (window.ChatState && ChatState.currentSessionId) || "global";
      return "gb-chat-controls:" + bot + ":" + sid;
    } catch (e) {
      return "gb-chat-controls:default:global";
    }
  }

  function read() {
    try {
      var raw = localStorage.getItem(storageKey());
      if (!raw) {
        var webDefault = DEFAULTS.web;
        try {
          if (window.ChatWebSearch && typeof window.ChatWebSearch.isEnabled === "function") {
            webDefault = !!window.ChatWebSearch.isEnabled();
          }
        } catch (e2) { window.gbLogError ? gbLogError(e2, "read") : console.error("read", e2); }
        return Object.assign({}, DEFAULTS, { web: webDefault });
      }
      var parsed = JSON.parse(raw);
      var agent = typeof parsed.agent === "boolean" ? parsed.agent : DEFAULTS.agent;
      // #4332 — Live generation (ui_plan/UI hints) is independent of the
      // Agent (VM) switch. appAutomationWanted is kept only to read older
      // records that stored both fields; neither toggle gates the other.
      var appAutomation = typeof parsed.appAutomationWanted === "boolean"
        ? parsed.appAutomationWanted
        : (typeof parsed.appAutomation === "boolean" ? parsed.appAutomation : DEFAULTS.appAutomation);
      return {
        web: typeof parsed.web === "boolean" ? parsed.web : DEFAULTS.web,
        mediaType: typeof parsed.mediaType === "string" ? parsed.mediaType : DEFAULTS.mediaType,
        agent: agent,
        appAutomationWanted: appAutomation,
        appAutomation: appAutomation,
      };
    } catch (e) {
      return Object.assign({}, DEFAULTS);
    }
  }

  function write(next) {
    try { localStorage.setItem(storageKey(), JSON.stringify(next)); } catch (e) { window.gbLogError ? gbLogError(e, "write") : console.error("write", e); }
  }

  var state = read();

  function syncWebToggle() {
    try {
      if (window.ChatWebSearch && typeof window.ChatWebSearch.setEnabled === "function") {
        if (window.ChatWebSearch.isEnabled() !== state.web) {
          window.ChatWebSearch.setEnabled(state.web);
        }
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "syncWebToggle") : console.error("syncWebToggle", e); }
  }

  function getState() {
    try {
      if (window.ChatWebSearch && typeof window.ChatWebSearch.isEnabled === "function") {
        state.web = !!window.ChatWebSearch.isEnabled();
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "getState") : console.error("getState", e); }
    var agent = !!state.agent;
    var appAutomation = state.appAutomationWanted !== undefined
      ? !!state.appAutomationWanted
      : !!state.appAutomation;
    return {
      web: !!state.web,
      mediaType: state.mediaType || "auto",
      agent: agent,
      appAutomation: appAutomation,
    };
  }

  function render() {
    if (window.GBChatControlsPanel && typeof window.GBChatControlsPanel.render === "function") {
      window.GBChatControlsPanel.render();
    }
  }

  function setState(patch) {
    var next = Object.assign({}, patch || {});
    if (typeof next.appAutomation === "boolean") {
      next.appAutomationWanted = next.appAutomation;
    }
    var before = JSON.stringify(state);
    state = Object.assign({}, state, next);
    if (typeof state.appAutomationWanted !== "boolean") {
      state.appAutomationWanted = !!state.appAutomation;
    }
    // #4332 — toggling Agent never resets Live generation and toggling Live
    // generation never changes Agent; both are independent persisted values.
    state.appAutomation = !!state.appAutomationWanted;
    if (JSON.stringify(state) !== before) write(state);
    syncWebToggle();
    render();
  }

  function reload() {
    state = read();
    render();
    return state;
  }

  function localize(node, key, fallback) {
    if (!node) return;
    node.setAttribute("data-cc-i18n", key);
    node.setAttribute("data-cc-i18n-fallback", fallback);
    node.textContent = t(key, fallback);
  }

  function refreshLocalized(root) {
    if (!root || !root.querySelectorAll) return;
    Array.prototype.forEach.call(root.querySelectorAll("[data-cc-i18n]"), function (node) {
      var key = node.getAttribute("data-cc-i18n");
      var fallback = node.getAttribute("data-cc-i18n-fallback") || "";
      if (key) node.textContent = t(key, fallback);
    });
  }

  function panelOpen(panel) {
    return !!panel && panel.hidden !== true;
  }

  function isSheet() {
    try {
      if (typeof window.matchMedia === "function") {
        return !!window.matchMedia("(max-width: 768px)").matches;
      }
    } catch (e) { /* fall through to the width check */ }
    return typeof window.innerWidth === "number" && window.innerWidth > 0 && window.innerWidth <= 768;
  }

  function focusable(panel) {
    if (!panel || !panel.querySelectorAll) return [];
    return Array.prototype.filter.call(panel.querySelectorAll(
      "button, input, select, textarea, a[href], [tabindex]"), function (node) {
      if (!node || node.disabled || node.hidden) return false;
      if (String(node.type || "").toLowerCase() === "hidden") return false;
      if (node.style && node.style.display === "none") return false;
      return true;
    });
  }

  function focusCurrent(panel) {
    var boxes = panel.querySelectorAll('input[type="checkbox"]');
    for (var i = 0; i < boxes.length; i += 1) {
      if (boxes[i].checked && !boxes[i].disabled) {
        boxes[i].focus({ preventScroll: true });
        return;
      }
    }
    var target = panel.querySelector("#cc-media") || panel.querySelector("#cc-model-change") || focusable(panel)[0];
    if (target) target.focus({ preventScroll: true });
  }

  function nestedOverlay(target) {
    if (!target || typeof target.closest !== "function") return false;
    try {
      return !!(target.closest("#gbParityUsageDrawer") ||
        target.closest(".gb-parity-model-menu") ||
        target.closest("[aria-modal='true']"));
    } catch (e) { return false; }
  }

  window.GBChatControlsCore = {
    t: t,
    read: read,
    write: write,
    getState: getState,
    setState: setState,
    reload: reload,
    localize: localize,
    refreshLocalized: refreshLocalized,
    panelOpen: panelOpen,
    isSheet: isSheet,
    focusable: focusable,
    focusCurrent: focusCurrent,
    nestedOverlay: nestedOverlay,
    MEDIA_TYPES: MEDIA_TYPES,
    DEFAULTS: DEFAULTS,
  };

  window.GBChatControls = {
    getState: getState,
    setState: setState,
    refresh: reload,
    isOpen: function () {
      return !!(window.GBChatControlsPanel && window.GBChatControlsPanel.isOpen &&
        window.GBChatControlsPanel.isOpen());
    },
    close: function (returnFocus) {
      if (window.GBChatControlsPanel && typeof window.GBChatControlsPanel.close === "function") {
        window.GBChatControlsPanel.close(returnFocus);
      }
    },
  };
})();
