"use strict";
/*
 * #3610 — one precedence rule for suite keyboard handling.
 *
 * Order (highest wins):
 *   1. text composition (input method / IME) — Enter/Escape belong to the IME;
 *   2. the topmost modal dialog — it owns Enter/Escape until it closes;
 *   3. the active editor — it owns typing keys unless a handler opts in;
 *   4. global shortcuts — run only when nothing above claimed the key.
 *
 * The module tracks compositionstart/compositionend (plus the keyCode 229
 * marker some browsers emit) in the capture phase and swallows the command
 * keys for that one editable element, so an Enter that confirms an accented
 * or multistage character never becomes Send, Run, Save or Confirm.  After
 * compositionend the very next Enter is still swallowed once, because some
 * browsers deliver the confirming keydown after the composition has ended.
 *
 * Handlers call GBKeyboard.commandAllowed(event, options) instead of looking
 * at event.isComposing themselves:
 *   options.dialog  the handler belongs to the topmost dialog (or an overlay);
 *   options.editor  the handler intentionally runs inside a text editor.
 * Without the matching option the current layer keeps the key.
 *
 * #3862 — a fragment that renders its own overlay outside <dialog> can call
 * GBKeyboard.registerOverlay(element) to become the keyboard scope; the last
 * visible registration is the topmost layer. It must call unregisterOverlay()
 * when it closes, so the shell shortcuts come back. The DOM dialog scan stays
 * as the fallback for markup that already carries aria-modal.
 */
(function (win, doc) {
  "use strict";

  if (!win || !doc || win.GBKeyboard) return;

  var EDITABLE_SELECTOR =
    "input, textarea, select, .monaco-editor, .xterm, .ace_editor, " +
    "[contenteditable]:not([contenteditable='false'])";
  var DIALOG_SELECTOR =
    "[aria-modal='true'], dialog[open], [role='dialog'][aria-modal='true']";
  var GRACE_MS = 350;

  var composing = false;
  var compositionTarget = null;
  var lastCompositionEnd = 0;
  var armedEnter = false;
  var graceTimer = null;
  var overlays = [];

  function now() {
    return Date.now ? Date.now() : new Date().getTime();
  }

  function isEditable(node) {
    if (!node || node.nodeType !== 1) return false;
    if (node.isContentEditable === true) return true;
    var tag = String(node.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    if (typeof node.closest === "function") {
      try {
        if (node.closest(EDITABLE_SELECTOR)) return true;
      } catch (e) {
        return false;
      }
    }
    if (typeof node.getAttribute === "function") {
      var editable = node.getAttribute("contenteditable");
      if (editable !== null && editable !== "false") return true;
    }
    return false;
  }

  function isVisible(el) {
    if (!el) return false;
    if (el.hidden === true) return false;
    if (el.getAttribute && el.getAttribute("aria-hidden") === "true") return false;
    if (el.style && el.style.display === "none") return false;
    return true;
  }

  function isAttached(el) {
    if (!el) return false;
    if (typeof el.isConnected === "boolean") return el.isConnected;
    if (doc.documentElement && typeof doc.documentElement.contains === "function") {
      return doc.documentElement.contains(el);
    }
    return true;
  }

  function topOverlay() {
    for (var i = overlays.length - 1; i >= 0; i--) {
      var el = overlays[i];
      if (!el || !isAttached(el)) {
        overlays.splice(i, 1);
        continue;
      }
      if (isVisible(el)) return el;
    }
    return null;
  }

  function registerOverlay(el) {
    if (!el || el.nodeType !== 1) return false;
    unregisterOverlay(el);
    overlays.push(el);
    return true;
  }

  function unregisterOverlay(el) {
    for (var i = overlays.length - 1; i >= 0; i--) {
      if (overlays[i] === el) {
        overlays.splice(i, 1);
        return true;
      }
    }
    return false;
  }

  function isOverlayRegistered(el) {
    for (var i = 0; i < overlays.length; i++) {
      if (overlays[i] === el) return true;
    }
    return false;
  }

  function topDialog() {
    var overlay = topOverlay();
    if (overlay) return overlay;
    if (!doc.querySelectorAll) return null;
    var list;
    try {
      list = doc.querySelectorAll(DIALOG_SELECTOR);
    } catch (e) {
      return null;
    }
    var top = null;
    for (var i = 0; i < list.length; i++) {
      if (isVisible(list[i])) top = list[i];
    }
    return top;
  }

  function isComposingEvent(event) {
    if (!event) return false;
    if (event.isComposing === true) return true;
    if (event.keyCode === 229 || event.which === 229) return true;
    if (composing) return true;
    if (armedEnter && event.key === "Enter" && now() - lastCompositionEnd <= GRACE_MS) {
      return true;
    }
    return false;
  }

  function classify(event) {
    if (isComposingEvent(event)) return "composition";
    if (topDialog()) return "dialog";
    if (event && isEditable(event.target)) return "editor";
    return "shortcut";
  }

  function commandAllowed(event, options) {
    if (!event) return false;
    var opts = options || {};
    if (isComposingEvent(event)) return false;
    var top = topDialog();
    if (top) {
      if (opts.dialog !== true) return false;
      /* A lower dialog never steals keys from the modal above it. */
      if (event.target && typeof top.contains === "function" && !top.contains(event.target)) {
        return false;
      }
    }
    if (isEditable(event.target) && opts.editor !== true) return false;
    return true;
  }

  function clearArmedEnter() {
    armedEnter = false;
    if (graceTimer && win.clearTimeout) {
      win.clearTimeout(graceTimer);
    }
    graceTimer = null;
  }

  function armEnter() {
    clearArmedEnter();
    armedEnter = true;
    if (win.setTimeout) {
      graceTimer = win.setTimeout(clearArmedEnter, GRACE_MS);
    }
  }

  function onCompositionStart(event) {
    composing = true;
    compositionTarget = (event && event.target) || doc.activeElement || null;
    clearArmedEnter();
  }

  function onCompositionEnd() {
    composing = false;
    compositionTarget = null;
    lastCompositionEnd = now();
    armEnter();
  }

  function reset() {
    composing = false;
    compositionTarget = null;
    clearArmedEnter();
  }

  function stopCommandKey(event, preventDefault) {
    event.__gbCompositionKey = true;
    if (preventDefault && typeof event.preventDefault === "function") {
      event.preventDefault();
    }
    if (typeof event.stopImmediatePropagation === "function") {
      event.stopImmediatePropagation();
    } else if (typeof event.stopPropagation === "function") {
      event.stopPropagation();
    }
  }

  function onKeyDownCapture(event) {
    if (!event || event.defaultPrevented) return;
    if (event.isComposing === true || event.keyCode === 229 || event.which === 229) {
      composing = true;
    }
    var key = String(event.key || "");
    if (key !== "Enter" && key !== "Escape") return;

    var target = event.target || doc.activeElement;
    if (!isEditable(target)) return;

    if (composing) {
      /* The IME keeps the key; app command handlers never see it. */
      stopCommandKey(event, false);
      return;
    }
    if (armedEnter && key === "Enter" && now() - lastCompositionEnd <= GRACE_MS) {
      /* The confirming keydown arrived after compositionend: the text is
         already committed, so swallow the command (and the stray newline). */
      clearArmedEnter();
      stopCommandKey(event, true);
    }
  }

  function onFocusOut(event) {
    if (!composing) return;
    if (!compositionTarget || event.target === compositionTarget) reset();
  }

  win.addEventListener("compositionstart", onCompositionStart, true);
  win.addEventListener("compositionend", onCompositionEnd, true);
  win.addEventListener("keydown", onKeyDownCapture, true);
  win.addEventListener("blur", reset, false);
  win.addEventListener("pagehide", reset, false);
  if (doc.addEventListener) doc.addEventListener("focusout", onFocusOut, true);

  win.GBKeyboard = {
    version: "3610",
    isEditable: isEditable,
    isComposing: isComposingEvent,
    isTrackedComposing: function () { return composing; },
    topDialog: topDialog,
    classify: classify,
    commandAllowed: commandAllowed,
    registerOverlay: registerOverlay,
    unregisterOverlay: unregisterOverlay,
    isOverlayRegistered: isOverlayRegistered,
    reset: reset
  };
})(window, document);
