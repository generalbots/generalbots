"use strict";

/*
 * #3884 — toolbar dialogs opened inside the Slides window were mounted on
 * document.body. A fullscreen window is position:fixed z-index 3000 (and, with
 * the Fullscreen API, it lives in the browser top layer), so a body-level
 * overlay at --z-modal-backdrop 1200 painted behind the canvas: the command
 * looked dead and the dialog could only be reached after leaving fullscreen.
 * The AI dialog works because htmx renders it into #slides-modal-container.
 *
 * This module is the one mount point for the toolbar dialogs (table & media,
 * object model, charts, masters). It appends the overlay to the same host the
 * AI dialog uses, keeps an ordered stack so Escape closes only the topmost
 * dialog, and dismisses the stack when the window leaves fullscreen so no
 * dialog is left stacked or orphaned afterwards.
 *
 * Dialog modules keep their own markup and Tab trap; they delegate mounting,
 * Escape ordering and exit cleanup here. Without this module (a bare partial
 * mounted outside slides.html) they fall back to their old body mount.
 */
(function (window, document) {
  var HOST_ID = "slides-modal-container";
  var APP_ID = "slides-app";
  var ACTIVE_CLASS = "window-fullscreen-active";
  var FALLBACK_CLASS = "window-fullscreen-fallback";

  var stack = [];
  var observer = null;
  var watchedWindow = null;
  var listening = false;

  function attached(el) {
    if (!el) return false;
    if (typeof el.isConnected === "boolean") return el.isConnected;
    if (document.documentElement && typeof document.documentElement.contains === "function") {
      return document.documentElement.contains(el);
    }
    return true;
  }

  function hasClass(el, name) {
    if (!el) return false;
    return (" " + String(el.className || "") + " ").indexOf(" " + name + " ") >= 0;
  }

  /* The AI dialog's host: inside the Slides window, so a fullscreen window
     carries it in the same top layer/stacking context. */
  function hostNode() {
    var container = document.getElementById ? document.getElementById(HOST_ID) : null;
    if (container) return container;
    var app = document.getElementById ? document.getElementById(APP_ID) : null;
    if (app) return app;
    return document.body || document.documentElement;
  }

  function windowNode() {
    var node = hostNode();
    while (node && node.nodeType === 1) {
      if (hasClass(node, "window-element-glass") || hasClass(node, "window-element")) return node;
      node = node.parentNode;
    }
    return null;
  }

  /* Both fullscreen implementations are visible here: the CSS fallback adds
     .window-fullscreen-active plus .window-fullscreen-fallback, and the API
     path also promotes the same element to document.fullscreenElement. */
  function fullscreenActive(el) {
    if (!el) return false;
    if (hasClass(el, FALLBACK_CLASS) || hasClass(el, ACTIVE_CLASS)) return true;
    var api = document.fullscreenElement;
    return !!(api && api === el);
  }

  function report(error) {
    if (window.gbLogError) {
      window.gbLogError(error, "GBSlidesDialogLayer");
      return;
    }
    if (window.console && typeof window.console.error === "function") {
      window.console.error("GBSlidesDialogLayer", error);
    }
  }

  function restoreFocus(entry) {
    var target = entry.lastFocus;
    if (!target || !attached(target) || typeof target.focus !== "function") return;
    try {
      target.focus();
    } catch (error) {
      report(error);
    }
  }

  function closeEntry(entry, reason, restore) {
    if (!entry || entry.closed) return false;
    entry.closed = true;
    var at = stack.indexOf(entry);
    if (at >= 0) stack.splice(at, 1);
    var overlay = entry.overlay;
    if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
    else if (typeof overlay.remove === "function") overlay.remove();
    var kb = window.GBKeyboard;
    if (kb && typeof kb.unregisterOverlay === "function") kb.unregisterOverlay(entry.dialog);
    if (typeof entry.onClose === "function") {
      try {
        entry.onClose(reason || "dismiss");
      } catch (error) {
        report(error);
      }
    }
    /* Leaving fullscreen closes the stack for cleanup; the window manager owns
       focus there, so do not pull it into a control that is being dismissed. */
    if (restore) restoreFocus(entry);
    return true;
  }

  function prune() {
    for (var i = stack.length - 1; i >= 0; i--) {
      if (!attached(stack[i].overlay)) closeEntry(stack[i], "detached", false);
    }
  }

  function topEntry() {
    prune();
    return stack.length ? stack[stack.length - 1] : null;
  }

  function closeAll(reason) {
    var entries = stack.slice();
    for (var i = entries.length - 1; i >= 0; i--) {
      /* An exit dismisses the dialogs that were opened on the fullscreen
         canvas; a windowed dialog opened before entering fullscreen stays. */
      if (reason === "fullscreen-exit" && !entries[i].fullscreen) continue;
      closeEntry(entries[i], reason, false);
    }
    return entries.length;
  }

  function isComposing(event) {
    if (!event) return false;
    if (event.isComposing === true || event.keyCode === 229 || event.which === 229) return true;
    var kb = window.GBKeyboard;
    return !!(kb && typeof kb.isComposing === "function" && kb.isComposing(event));
  }

  /*
   * Window capture runs before the shell handlers on document capture
   * (window-manager/08_fullscreen.js exits fullscreen on Escape, and
   * 04b_close_all.js closes the window). The topmost dialog owns the key; a
   * dialog above ours (the AI dialog) keeps it via GBKeyboard.topDialog().
   */
  function onKeyDown(event) {
    if (!event || event.key !== "Escape") return;
    var entry = topEntry();
    if (!entry) return;
    var kb = window.GBKeyboard;
    if (kb && typeof kb.topDialog === "function") {
      var top = kb.topDialog();
      if (top && top !== entry.dialog && top !== entry.overlay) return;
    }
    if (isComposing(event)) return;
    if (typeof event.preventDefault === "function") event.preventDefault();
    if (typeof event.stopImmediatePropagation === "function") event.stopImmediatePropagation();
    else if (typeof event.stopPropagation === "function") event.stopPropagation();
    closeEntry(entry, "escape", true);
  }

  function onFullscreenChange() {
    var target = watchedWindow || windowNode();
    if (!target) return;
    /* Another element being fullscreen (e.g. presenter mode) is not our exit.
       The API path ends with document.fullscreenElement null; the CSS/Tauri
       fallback keeps .window-fullscreen-fallback and ends on the class
       mutation below. A stale .window-fullscreen-active must not keep a
       dialog alive after a browser-initiated exit. */
    if (document.fullscreenElement) return;
    if (hasClass(target, FALLBACK_CLASS)) return;
    closeAll("fullscreen-exit");
  }

  function watch(el) {
    if (!el || watchedWindow === el) return;
    if (observer && typeof observer.disconnect === "function") observer.disconnect();
    observer = null;
    watchedWindow = el;
    var Mutation = window.MutationObserver;
    if (typeof Mutation !== "function") return;
    observer = new Mutation(function () {
      if (!watchedWindow || fullscreenActive(watchedWindow)) return;
      closeAll("fullscreen-exit");
    });
    observer.observe(el, { attributes: true, attributeFilter: ["class"] });
  }

  function listen() {
    if (listening) return;
    listening = true;
    if (typeof window.addEventListener === "function") {
      window.addEventListener("keydown", onKeyDown, true);
    }
    if (typeof document.addEventListener === "function") {
      document.addEventListener("fullscreenchange", onFullscreenChange);
      document.addEventListener("webkitfullscreenchange", onFullscreenChange);
    }
  }

  function open(options) {
    options = options || {};
    var overlay = options.overlay;
    if (!overlay) return null;
    var host = hostNode();
    var lastFocus = options.restoreFocus === false
      ? null
      : (document.activeElement || null);
    host.appendChild(overlay);
    var entry = {
      overlay: overlay,
      dialog: options.dialog || overlay,
      onClose: typeof options.onClose === "function" ? options.onClose : null,
      lastFocus: lastFocus,
      fullscreen: fullscreenActive(windowNode()),
      closed: false
    };
    stack.push(entry);
    var kb = window.GBKeyboard;
    if (kb && typeof kb.registerOverlay === "function") kb.registerOverlay(entry.dialog);
    watch(windowNode());
    listen();
    return {
      element: overlay,
      close: function (reason) {
        return closeEntry(entry, reason || "dismiss", true);
      },
      isOpen: function () { return !entry.closed; }
    };
  }

  window.GBSlidesDialogLayer = {
    open: open,
    host: hostNode,
    depth: function () { return stack.length; },
    isFullscreen: function () { return fullscreenActive(windowNode()); }
  };
})(window, document);
