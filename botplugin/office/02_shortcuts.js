/*
 * Clipboard and keyboard shortcut layer for Docs/Sheets/Slides (#4800).
 * Native Ctrl/Cmd+C/V/X and editing shortcuts pass through untouched by default.
 * Clipboard events are handled only for an explicitly armed BotPlugin action;
 * no passive selection reads, no broad clipboard permission, no logging.
 */
(function (global) {
  "use strict";

  var core = global.GBOffice;
  if (!core) return;

  var SHORTCUT_NAMES = [
    "copy", "cut", "paste", "selectAll", "undo", "redo", "save", "find"
  ];
  var MAX_BRIDGE_TEXT = 4000;
  var GESTURE_WINDOW_MS = 2500;
  var DEFAULT_TTL_MS = 5000;
  var BRIDGE_ACTIONS = {
    open: true,
    clipboard: true
  };

  function classifyKeyEvent(event) {
    if (!event || event.isComposing || event.keyCode === 229) return null;
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return null;
    var letter = "";
    if (typeof event.key === "string" && event.key.length === 1) {
      letter = event.key.toLowerCase();
    }
    if (!/[a-z]/.test(letter) && typeof event.code === "string") {
      var match = /^Key([A-Z])$/.exec(event.code);
      if (match) letter = match[1].toLowerCase();
    }
    if (!/[a-z]/.test(letter)) return null;
    var shift = Boolean(event.shiftKey);
    if (letter === "c" && !shift) return "copy";
    if (letter === "x" && !shift) return "cut";
    if (letter === "v" && !shift) return "paste";
    if (letter === "a" && !shift) return "selectAll";
    if (letter === "s" && !shift) return "save";
    if (letter === "f" && !shift) return "find";
    if (letter === "z") return shift ? "redo" : "undo";
    if (letter === "y" && !shift) return "redo";
    return null;
  }

  function isOwnUi(node) {
    if (!node) return false;
    if (global.GBOfficePage && typeof global.GBOfficePage.insideOwnUi === "function") {
      return global.GBOfficePage.insideOwnUi(node);
    }
    var element = node.nodeType === 3 ? node.parentNode : node;
    if (!element || !element.closest) return false;
    return Boolean(element.closest("#gb-office-root"));
  }

  function hasBlockedControlChars(value) {
    return /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/.test(value);
  }

  function buildHandshake() {
    if (typeof core.buildHandshake === "function") return core.buildHandshake();
    return {
      type: "GB_BOTPLUGIN_READY",
      version: 1,
      apps: core.APPS ? core.APPS.slice() : [],
      capabilities: ["selection-transform", "clipboard-copy", "clipboard-cut",
        "clipboard-paste", "shortcuts"],
      shortcuts: SHORTCUT_NAMES.slice()
    };
  }

  function validateBridgeRequest(data, meta) {
    var info = meta || {};
    if (!data || typeof data !== "object") return "invalid_request";
    if (data.type !== "GB_BOTPLUGIN_REQUEST") return "invalid_request";
    if (!info.expectedOrigin || info.origin !== info.expectedOrigin) {
      return "invalid_origin";
    }
    if (info.sourceMatches !== true) return "invalid_source";
    if (info.userActivated !== true) return "not_user_initiated";
    var action = typeof data.action === "string" ? data.action : "";
    if (!BRIDGE_ACTIONS[action]) return "unsupported_action";
    if (action === "open") return "";
    var operation = typeof data.operation === "string" ? data.operation : "";
    if (operation !== "copy" && operation !== "cut" && operation !== "paste") {
      return "unsupported_action";
    }
    if (operation === "copy" || operation === "cut") {
      if (typeof data.text !== "string") return "invalid_request";
      if (data.text.length > MAX_BRIDGE_TEXT) return "too_long";
      if (hasBlockedControlChars(data.text)) return "invalid_request";
    }
    if (operation === "paste" && data.text != null && data.text !== "") {
      return "invalid_request";
    }
    return "";
  }

  function targetHasSelection(target) {
    if (!target) return false;
    if (target.kind === "field") {
      return typeof target.start === "number" &&
        typeof target.end === "number" && target.start !== target.end;
    }
    if (target.kind === "range") {
      return Boolean(target.range && target.range.collapsed === false);
    }
    return false;
  }

  function create(hooks) {
    var callbacks = hooks || {};
    var pending = null;
    var attached = null;
    var lastGestureAt = -Infinity;

    function nowMs() { return Date.now(); }

    function notify(key, kind) {
      if (key && typeof callbacks.onStatus === "function") {
        callbacks.onStatus(key, kind || "info");
      }
    }

    function arm(action, options) {
      if (SHORTCUT_NAMES.indexOf(action) < 0) return false;
      var cfg = options || {};
      var ttl = Number(cfg.ttlMs);
      if (!isFinite(ttl) || ttl <= 0) ttl = DEFAULT_TTL_MS;
      ttl = Math.min(ttl, 30000);
      pending = {
        action: action,
        text: typeof cfg.text === "string" ? cfg.text : null,
        target: cfg.target || null,
        preventDefault: cfg.preventDefault === true,
        expiresAt: nowMs() + ttl
      };
      return true;
    }

    function disarm() { pending = null; }

    function pendingAction() {
      if (!pending) return null;
      if (pending.expiresAt <= nowMs()) {
        pending = null;
        return null;
      }
      return pending.action;
    }

    function consume(action) {
      if (!pending) return null;
      if (pending.expiresAt <= nowMs()) {
        pending = null;
        return null;
      }
      if (action && pending.action !== action) return null;
      var current = pending;
      pending = null;
      return current;
    }

    function captureTarget() {
      var page = global.GBOfficePage;
      if (!page || typeof page.capture !== "function") return null;
      try {
        var captured = page.capture({ allowCollapsed: true });
        return captured && captured.target ? captured.target : null;
      } catch (error) {
        return null;
      }
    }

    function applyTarget(target, text) {
      var page = global.GBOfficePage;
      if (!target || !page || typeof page.apply !== "function") return false;
      try {
        return Boolean(page.apply(target, text));
      } catch (error) {
        return false;
      }
    }

    function setClipboardData(event, text) {
      if (!event || !event.clipboardData ||
          typeof event.clipboardData.setData !== "function") {
        return false;
      }
      try {
        event.clipboardData.setData("text/plain", String(text));
        return true;
      } catch (error) {
        return false;
      }
    }

    function readClipboardData(event) {
      if (!event || !event.clipboardData ||
          typeof event.clipboardData.getData !== "function") {
        return null;
      }
      try {
        var value = event.clipboardData.getData("text/plain");
        return typeof value === "string" ? value : null;
      } catch (error) {
        return null;
      }
    }

    function handleKeydown(event) {
      var shortcut = classifyKeyEvent(event);
      if (!shortcut) return null;
      var current = pending;
      if (!current || current.expiresAt <= nowMs()) {
        if (current) pending = null;
        return shortcut;
      }
      if (current.action !== shortcut) return shortcut;
      if (shortcut === "copy" || shortcut === "cut" || shortcut === "paste") {
        return shortcut;
      }
      if (!current.preventDefault) return shortcut;
      if (typeof event.preventDefault === "function") event.preventDefault();
      if (typeof event.stopPropagation === "function") event.stopPropagation();
      var consumed = consume(shortcut);
      if (consumed && typeof callbacks.onShortcut === "function") {
        callbacks.onShortcut(shortcut, consumed);
      }
      return shortcut;
    }

    function handleCopy(event) {
      var action = pendingAction();
      if (action !== "copy") return false;
      var current = consume("copy");
      if (!current || typeof current.text !== "string") return false;
      if (!setClipboardData(event, current.text)) {
        notify("office-status-copy-failed", "error");
        return false;
      }
      if (typeof event.preventDefault === "function") event.preventDefault();
      notify("office-status-copied", "success");
      return true;
    }

    function handleCut(event) {
      var action = pendingAction();
      if (action !== "cut") return false;
      var current = consume("cut");
      if (!current || typeof current.text !== "string") return false;
      var target = current.target || captureTarget();
      if (!target || !targetHasSelection(target)) {
        notify("office-status-apply-failed", "error");
        return false;
      }
      if (!setClipboardData(event, current.text)) {
        var clip = global.navigator && global.navigator.clipboard;
        if (!clip || typeof clip.writeText !== "function") {
          notify("office-status-copy-failed", "error");
          return false;
        }
        try {
          var written = clip.writeText(String(current.text));
          if (written && typeof written.catch === "function") {
            written.catch(function () { notify("office-status-copy-failed", "error"); });
          }
        } catch (error) {
          notify("office-status-copy-failed", "error");
          return false;
        }
      }
      if (!applyTarget(target, "")) {
        notify("office-status-apply-failed", "error");
        return false;
      }
      if (typeof event.preventDefault === "function") event.preventDefault();
      notify("office-status-cut", "success");
      return true;
    }

    function handlePaste(event) {
      var action = pendingAction();
      if (action !== "paste") return false;
      var current = consume("paste");
      if (!current) return false;
      var text = readClipboardData(event);
      if (!text) {
        notify("office-status-paste-failed", "error");
        return false;
      }
      var target = current.target || captureTarget();
      if (!target || !applyTarget(target, text)) {
        notify("office-status-paste-failed", "error");
        return false;
      }
      if (typeof event.preventDefault === "function") event.preventDefault();
      notify("office-status-pasted", "success");
      return true;
    }

    function legacyCopy(text) {
      disarm();
      arm("copy", { text: String(text == null ? "" : text) });
      var ok = false;
      try {
        ok = Boolean(global.document &&
          typeof global.document.execCommand === "function" &&
          global.document.execCommand("copy"));
      } catch (error) {
        ok = false;
      }
      if (pending && pending.action === "copy") disarm();
      return ok;
    }

    function legacyCut(text) {
      disarm();
      arm("cut", { text: String(text == null ? "" : text) });
      var ok = false;
      try {
        ok = Boolean(global.document &&
          typeof global.document.execCommand === "function" &&
          global.document.execCommand("cut"));
      } catch (error) {
        ok = false;
      }
      if (pending && pending.action === "cut") disarm();
      if (!ok) notify("office-status-shortcut-unavailable", "error");
      return ok;
    }

    function onGesture(event) {
      if (event && event.isTrusted) lastGestureAt = nowMs();
    }

    function hasUserActivation(now) {
      var stamp = typeof now === "number" ? now : nowMs();
      try {
        var activation = global.navigator && global.navigator.userActivation;
        if (activation && activation.isActive) return true;
      } catch (error) {
        // navigator.userActivation is optional
      }
      return stamp - lastGestureAt >= 0 &&
        stamp - lastGestureAt <= GESTURE_WINDOW_MS;
    }

    function attach(targetDocument, targetWindow) {
      var doc = targetDocument || global.document;
      var view = targetWindow || global;
      if (!doc || typeof doc.addEventListener !== "function") return false;
      if (attached && attached.doc === doc) return true;
      if (attached) destroy();
      doc.addEventListener("keydown", handleKeydown, true);
      doc.addEventListener("copy", handleCopy, true);
      doc.addEventListener("cut", handleCut, true);
      doc.addEventListener("paste", handlePaste, true);
      if (view && typeof view.addEventListener === "function") {
        view.addEventListener("pointerdown", onGesture, true);
        view.addEventListener("keydown", onGesture, true);
        view.addEventListener("touchstart", onGesture, true);
        view.addEventListener("click", onGesture, true);
      }
      attached = { doc: doc, view: view };
      return true;
    }

    function destroy() {
      if (!attached) return;
      var doc = attached.doc;
      var view = attached.view;
      if (doc && typeof doc.removeEventListener === "function") {
        doc.removeEventListener("keydown", handleKeydown, true);
        doc.removeEventListener("copy", handleCopy, true);
        doc.removeEventListener("cut", handleCut, true);
        doc.removeEventListener("paste", handlePaste, true);
      }
      if (view && typeof view.removeEventListener === "function") {
        view.removeEventListener("pointerdown", onGesture, true);
        view.removeEventListener("keydown", onGesture, true);
        view.removeEventListener("touchstart", onGesture, true);
        view.removeEventListener("click", onGesture, true);
      }
      attached = null;
      pending = null;
      lastGestureAt = -Infinity;
    }

    function handleBridgeRequest(data, meta) {
      var invalid = validateBridgeRequest(data, meta);
      if (invalid) return { success: false, error: invalid };
      if (data.action === "open") {
        if (typeof callbacks.onOpen !== "function") {
          return { success: false, error: "unsupported_action" };
        }
        var opened = callbacks.onOpen();
        return opened === false
          ? { success: false, error: "unsupported_app" }
          : { success: true };
      }
      if (data.operation === "copy") {
        var copied = legacyCopy(data.text);
        if (!copied) notify("office-status-copy-failed", "error");
        return copied
          ? { success: true }
          : { success: false, error: "clipboard_unavailable" };
      }
      if (data.operation === "cut") {
        var cut = legacyCut(data.text);
        return cut
          ? { success: true }
          : { success: false, error: "clipboard_unavailable" };
      }
      arm("paste", { ttlMs: 10000 });
      return { success: true, armed: true };
    }

    return {
      arm: arm,
      disarm: disarm,
      pendingAction: pendingAction,
      classifyKeyEvent: classifyKeyEvent,
      handleKeydown: handleKeydown,
      handleCopy: handleCopy,
      handleCut: handleCut,
      handlePaste: handlePaste,
      legacyCopy: legacyCopy,
      legacyCut: legacyCut,
      hasUserActivation: hasUserActivation,
      attach: attach,
      destroy: destroy,
      handleBridgeRequest: handleBridgeRequest,
      buildHandshake: buildHandshake
    };
  }

  global.GBOfficeShortcuts = {
    SHORTCUT_NAMES: SHORTCUT_NAMES,
    MAX_BRIDGE_TEXT: MAX_BRIDGE_TEXT,
    classifyKeyEvent: classifyKeyEvent,
    classifyShortcut: classifyKeyEvent,
    validateBridgeRequest: validateBridgeRequest,
    buildHandshake: buildHandshake,
    create: create
  };
})(globalThis);
