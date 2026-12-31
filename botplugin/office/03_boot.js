/*
 * Docs, Sheets and Slides content script bootstrap (#4798).
 * User-initiated actions only: no clipboard reads, no passive selection send,
 * no token or document text logging.
 */
(function () {
  "use strict";

  var core = globalThis.GBOffice;
  var page = globalThis.GBOfficePage;
  var uiFactory = globalThis.GBOfficeUI;
  var shortcutFactory = globalThis.GBOfficeShortcuts;
  if (!core || !page || !uiFactory || globalThis.__gbOfficeBooted) return;
  globalThis.__gbOfficeBooted = true;
  var app = page.app;
  var shortcuts = null;

  var DEFAULTS = {
    officeAssistantEnabled: true,
    officeDocsEnabled: true,
    officeSheetsEnabled: true,
    officeSlidesEnabled: true,
    officeTargetLanguage: "English"
  };

  var settings = Object.assign({}, DEFAULTS);
  var ui = null;
  var currentContext = null;
  var currentTarget = null;
  var lastResult = "";
  var lastAction = null;

  function locale() {
    return (typeof navigator !== "undefined" && navigator.language) || "en";
  }

  function configure() {
    if (!ui) return;
    ui.configure(Object.assign({}, settings, { locale: locale() }));
  }

  function loadSettings(callback) {
    if (!chrome.storage || !chrome.storage.sync) {
      callback(settings);
      return;
    }
    var finished = false;
    function done(items) {
      if (finished) return;
      finished = true;
      settings = Object.assign({}, DEFAULTS, items || {});
      callback(settings);
    }
    try {
      var maybe = chrome.storage.sync.get(DEFAULTS, done);
      if (maybe && typeof maybe.then === "function") {
        maybe.then(done).catch(function () { done(settings); });
      }
    } catch (error) {
      done(settings);
    }
  }

  async function captureContext() {
    var captured = typeof page.captureAsync === "function"
      ? await page.captureAsync()
      : page.capture();
    currentContext = captured.context;
    currentTarget = captured.target;
    return currentContext;
  }

  function hasContent() {
    if (!currentContext) return false;
    if (currentContext.text && currentContext.text.trim()) return true;
    if (app === "sheets") {
      return Boolean(currentContext.sheetSelection || currentContext.activeCell);
    }
    if (app === "slides") {
      return Boolean((currentContext.slideTitle && currentContext.slideTitle.trim()) ||
        (currentContext.slideContent && currentContext.slideContent.trim()));
    }
    return false;
  }

  function mapErrorToStatus(error) {
    if (core.statusKeyForError) return core.statusKeyForError(error);
    if (error === "csrf_required" || error === "csrf_validation_failed") {
      return "office-status-csrf-required";
    }
    if (error === "too_long") return "office-status-too-long";
    if (error === "empty") return "office-status-no-selection";
    if (error === "selection_unavailable") return "office-status-selection-unreadable";
    if (error === "ai_unavailable") return "office-status-ai-unavailable";
    if (error === "auth_required" || error === "http_401" || error === "http_403") {
      return "office-status-auth-required";
    }
    return "office-status-error";
  }

  function selectionStatus() {
    if (currentContext && currentContext.selectionUnavailable) {
      return ["office-status-selection-unreadable", "error"];
    }
    return ["office-status-no-selection", "error"];
  }

  function sendOfficeRequest(actionId, context) {
    return new Promise(function (resolve) {
      try {
        chrome.runtime.sendMessage({
          action: "officeTransform",
          app: app,
          actionId: actionId,
          context: context,
          targetLanguage: ui.getState().language
        }, function (response) {
          if (chrome.runtime.lastError) {
            resolve({ success: false, error: "network_error" });
            return;
          }
          resolve(response || { success: false, error: "network_error" });
        });
      } catch (error) {
        resolve({ success: false, error: "network_error" });
      }
    });
  }

  async function runAction(actionId) {
    if (!ui.getState().enabled) {
      ui.setStatus("office-status-app-disabled", "error");
      return;
    }
    if (!currentContext ||
        (!hasContent() && !currentContext.selectionUnavailable)) {
      await captureContext();
    }
    var built = core.buildRequest(app, actionId, currentContext || {}, {
      targetLanguage: ui.getState().language
    });
    if (!built.ok) {
      ui.setStatus(mapErrorToStatus(built.error), "error");
      return;
    }
    lastAction = actionId;
    ui.setBusy(true);
    ui.setStatus("office-status-busy", "info");
    var response = await sendOfficeRequest(actionId, currentContext);
    ui.setBusy(false);
    if (!response.success || !response.text) {
      ui.setStatus(mapErrorToStatus(response.error), "error");
      return;
    }
    lastResult = response.text;
    var def = core.actionDefinition(actionId);
    var canApply = Boolean(currentTarget && def && def.replace &&
      currentContext && currentContext.editable);
    currentTarget = canApply ? currentTarget : null;
    ui.showResult({ text: lastResult, actionId: actionId, canApply: canApply });
  }

  async function applyResult() {
    if (!lastResult || !currentTarget) {
      ui.setStatus("office-status-apply-failed", "error");
      return;
    }
    var result = typeof page.applyDetailed === "function"
      ? page.applyDetailed(currentTarget, lastResult)
      : { ok: page.apply(currentTarget, lastResult) };
    if (!result.ok) {
      currentTarget = null;
      ui.showResult({
        text: lastResult,
        actionId: lastAction,
        canApply: false,
        statusKey: result.reason === "non_undoable"
          ? "office-status-apply-non-undoable"
          : "office-status-apply-failed",
        statusKind: "error"
      });
      return;
    }
    currentTarget = null;
    currentContext = null;
    ui.showResult({
      text: lastResult,
      actionId: lastAction,
      canApply: false,
      statusKey: "office-status-applied",
      statusKind: "success"
    });
  }

  async function copyResult() {
    if (!lastResult) return;
    try {
      if (!navigator.clipboard || typeof navigator.clipboard.writeText !== "function") {
        throw new Error("clipboard unavailable");
      }
      await navigator.clipboard.writeText(lastResult);
      ui.setStatus("office-status-copied", "success");
    } catch (error) {
      if (shortcuts && shortcuts.legacyCopy(lastResult)) {
        ui.setStatus("office-status-copied", "success");
      } else {
        ui.setStatus("office-status-copy-failed", "error");
      }
    }
  }

  function saveLanguage(language) {
    settings.officeTargetLanguage = language || "English";
    try {
      chrome.storage.sync.set({ officeTargetLanguage: settings.officeTargetLanguage });
    } catch (error) {
      // keep the current session value only
    }
  }

  function setupUi() {
    ui = uiFactory.create({
      onToggle: function () {
        if (ui.isOpen()) {
          ui.closePanel();
          return;
        }
        captureContext().then(function () {
          ui.openPanel();
          if (!hasContent()) {
            var status = selectionStatus();
            ui.setStatus(status[0], currentContext && currentContext.selectionUnavailable
              ? status[1] : "info");
          }
        });
      },
      onOpenFromSelection: function () {
        captureContext().then(function () {
          ui.openPanel();
          if (hasContent()) ui.setStatus("office-status-idle", "info");
          else {
            var status = selectionStatus();
            ui.setStatus(status[0], status[1]);
          }
        });
      },
      onClose: function () { ui.closePanel(); },
      onLanguage: function (language) {
        ui.setLanguage(language);
        saveLanguage(language);
      },
      onAction: function (actionId) { runAction(actionId); },
      onApply: function () { applyResult(); },
      onCopy: function () { copyResult(); }
    });
    ui.setApp(app);
    configure();
  }

  function setupShortcuts() {
    if (!shortcutFactory || typeof shortcutFactory.create !== "function") return;
    shortcuts = shortcutFactory.create({
      onStatus: function (key, kind) {
        if (ui) ui.setStatus(key, kind);
      },
      onOpen: function () {
        if (!ui || !ui.getState().enabled) return false;
        captureContext().then(function () {
          ui.openPanel();
          if (hasContent()) ui.setStatus("office-status-idle", "info");
          else {
            var status = selectionStatus();
            ui.setStatus(status[0], status[1]);
          }
        });
        return true;
      },
      onShortcut: function () { /* explicit shortcut consumed */ }
    });
    shortcuts.attach(document, window);
  }

  function updateSelectionChip() {
    if (!ui || !ui.getState().enabled) return;
    if (ui.isOpen()) {
      ui.hideChip();
      return;
    }
    var target = document.activeElement;
    if (target && page.insideOwnUi(target)) {
      ui.hideChip();
      return;
    }
    var selection = null;
    try { selection = window.getSelection(); } catch (error) { selection = null; }
    if (!selection || !selection.rangeCount || selection.isCollapsed) {
      ui.hideChip();
      return;
    }
    var range = selection.getRangeAt(0);
    if (page.insideOwnUi(range.commonAncestorContainer)) {
      ui.hideChip();
      return;
    }
    var rect = null;
    try { rect = range.getBoundingClientRect(); } catch (error) { rect = null; }
    ui.showChip(rect);
  }

  function installHandshake() {
    document.documentElement.setAttribute("data-gb-botplugin", "present");
    var marker = document.getElementById("gb-botplugin-marker");
    if (!marker) {
      marker = document.createElement("meta");
      marker.id = "gb-botplugin-marker";
      marker.name = "gb-botplugin";
      marker.content = "present";
      (document.head || document.documentElement).appendChild(marker);
    }
    try { window.postMessage(core.buildHandshake(), location.origin); } catch (error) { /* ignore */ }
    window.addEventListener("message", function (event) {
      if (event.origin !== location.origin || event.source !== window) return;
      var data = event.data;
      if (!data || typeof data !== "object") return;
      if (data.type === "GB_BOTPLUGIN_PING") {
        try { window.postMessage(core.buildHandshake(), location.origin); } catch (error) { /* ignore */ }
        return;
      }
      if (data.type !== "GB_BOTPLUGIN_REQUEST" || !shortcuts) return;
      var response = shortcuts.handleBridgeRequest(data, {
        origin: event.origin,
        expectedOrigin: location.origin,
        sourceMatches: event.source === window,
        userActivated: shortcuts.hasUserActivation(),
        now: Date.now()
      });
      if (!response) return;
      var reply = {
        type: "GB_BOTPLUGIN_RESPONSE",
        requestId: typeof data.requestId === "string" ? data.requestId.slice(0, 64) : "",
        success: Boolean(response.success)
      };
      if (response.error) reply.error = String(response.error).slice(0, 64);
      if (response.armed) reply.armed = true;
      try { window.postMessage(reply, location.origin); } catch (error) { /* ignore */ }
    });
  }

  function installRuntimeListener() {
    if (!chrome.runtime || !chrome.runtime.onMessage) return;
    chrome.runtime.onMessage.addListener(function (message, sender, sendResponse) {
      if (!message || typeof message !== "object") return false;
      if (message.action === "gbOfficeShowResult") {
        captureContext().then(function () {
          ui.openPanel();
          lastAction = message.actionId || null;
          lastResult = typeof message.text === "string" ? message.text : "";
          var def = lastAction ? core.actionDefinition(lastAction) : null;
          var canApply = Boolean(lastResult && currentTarget && def && def.replace &&
            currentContext.editable);
          currentTarget = canApply ? currentTarget : null;
          if (lastResult) {
            ui.showResult({ text: lastResult, actionId: lastAction, canApply: canApply });
          } else {
            ui.setStatus("office-status-error", "error");
          }
          sendResponse({ success: true });
        });
        return true;
      }
      if (message.action === "gbOfficeShowError") {
        ui.openPanel();
        ui.setStatus(message.key || "office-status-error", "error");
        sendResponse({ success: true });
        return false;
      }
      if (message.action === "gbOfficeGetCsrfToken") {
        var transport = globalThis.GBOfficeTransport;
        var token = transport && typeof transport.readCsrfToken === "function"
          ? transport.readCsrfToken()
          : "";
        sendResponse(token ? { success: true, token: token } : { success: false });
        return false;
      }
      return false;
    });
  }

  function installStorageListener() {
    if (!chrome.storage || !chrome.storage.onChanged) return;
    chrome.storage.onChanged.addListener(function (changes, area) {
      if (area !== "sync") return;
      var touched = false;
      Object.keys(DEFAULTS).forEach(function (key) {
        if (changes[key]) {
          settings[key] = changes[key].newValue;
          touched = true;
        }
      });
      if (touched) configure();
    });
  }

  function boot() {
    setupUi();
    setupShortcuts();
    installHandshake();
    installRuntimeListener();
    installStorageListener();
    document.addEventListener("mouseup", function (event) {
      if (event.target && page.insideOwnUi(event.target)) return;
      updateSelectionChip();
    });
    document.addEventListener("keyup", function (event) {
      if (event.target && page.insideOwnUi(event.target)) return;
      if (event.shiftKey || event.key === "Shift") updateSelectionChip();
    });
    document.addEventListener("selectionchange", function () {
      var selection = null;
      try { selection = window.getSelection(); } catch (error) { selection = null; }
      if (!selection || !selection.rangeCount || selection.isCollapsed) {
        if (ui) ui.hideChip();
      }
    });
    window.addEventListener("scroll", function () { if (ui) ui.hideChip(); }, true);
  }

  loadSettings(function () {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", boot);
    } else {
      boot();
    }
  });
})();
