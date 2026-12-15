"use strict";

// #3862 — the AI dialog used to be a bare overlay: GBKeyboard never saw it,
// so the shell's close shortcut still ran while the prompt was open and the
// presenter lost the whole window (and the typed prompt) instead of closing
// the dialog. The fragment now carries dialog semantics in its markup; this
// module also registers it as the GBKeyboard overlay, traps the shell close
// shortcuts, closes on Escape, traps Tab inside the dialog and unregisters
// everything on close so the shell shortcuts come back.
(function (window, document) {
  var MODAL_ID = "ai-modal";
  var HOST_ID = "slides-modal-container";
  var MODAL_PATH = "/suite/slides/modals/ai";
  var FOCUSABLE = "button, input, textarea, select, a[href], [tabindex]";

  var scope = null;
  var lastFocus = null;
  var observer = null;
  var promptFocused = false;

  function keyboard() {
    return window.GBKeyboard || null;
  }

  function host() {
    return document.getElementById ? document.getElementById(HOST_ID) : null;
  }

  function attached(el) {
    if (!el) return false;
    if (typeof el.isConnected === "boolean") return el.isConnected;
    if (document.documentElement && typeof document.documentElement.contains === "function") {
      return document.documentElement.contains(el);
    }
    return true;
  }

  function findModal() {
    var container = host();
    var modal = container && container.querySelector
      ? container.querySelector("#" + MODAL_ID)
      : null;
    if (!modal && document.getElementById) modal = document.getElementById(MODAL_ID);
    return modal || null;
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function promptField(modal) {
    if (!modal || !modal.querySelector) return null;
    return modal.querySelector("textarea[name='prompt'], input[name='prompt']");
  }

  function focusables(modal) {
    if (!modal || !modal.querySelectorAll) return [];
    var list = modal.querySelectorAll(FOCUSABLE);
    var out = [];
    for (var i = 0; i < list.length; i++) {
      var el = list[i];
      if (el.disabled === true) continue;
      if (el.getAttribute && el.getAttribute("tabindex") === "-1") continue;
      if (el.getAttribute && el.getAttribute("aria-hidden") === "true") continue;
      out.push(el);
    }
    return out;
  }

  function focusPrompt(modal) {
    var field = promptField(modal);
    var target = field || modal.querySelector("[data-slides-ai-close]") || modal;
    if (target && typeof target.focus === "function") target.focus();
  }

  /*
   * Close/shell shortcuts claimed while the dialog owns the keyboard:
   *   Escape       the shell closes the active window (09x window shortcuts);
   *   Alt+Shift+W  the shell's close-all (window-manager/04b_close_all.js)
   *                runs in the capture phase without asking GBKeyboard.
   * The listener sits on window capture, so it runs before the shell handler
   * even when the fragment is open with no focus in the prompt.
   */
  function shellShortcut(event) {
    var key = String(event.key || "");
    if (key === "Escape") return "escape";
    if (event.altKey && event.shiftKey && key.toLowerCase() === "w") return "close-all";
    return "";
  }

  function stop(event) {
    if (typeof event.preventDefault === "function") event.preventDefault();
    if (typeof event.stopImmediatePropagation === "function") {
      event.stopImmediatePropagation();
    } else if (typeof event.stopPropagation === "function") {
      event.stopPropagation();
    }
  }

  function onScopeKeyDown(event) {
    if (!scope || !event) return;
    var kind = shellShortcut(event);
    if (!kind) return;
    var kb = keyboard();
    /* During IME composition Escape belongs to the input method, not to us. */
    if (kb && typeof kb.isComposing === "function" ? kb.isComposing(event)
        : (event.isComposing === true || event.keyCode === 229)) {
      return;
    }
    stop(event);
    if (kind === "escape") close();
  }

  function onModalKeyDown(event) {
    if (!scope || !event || event.key !== "Tab") return;
    var items = focusables(scope);
    if (!items.length) {
      stop(event);
      if (typeof scope.focus === "function") scope.focus();
      return;
    }
    var first = items[0];
    var last = items[items.length - 1];
    var active = document.activeElement;
    var inside = active && typeof scope.contains === "function" ? scope.contains(active) : false;
    if (event.shiftKey && (active === first || !inside)) {
      stop(event);
      if (typeof last.focus === "function") last.focus();
    } else if (!event.shiftKey && (active === last || !inside)) {
      stop(event);
      if (typeof first.focus === "function") first.focus();
    }
  }

  function onModalClick(event) {
    if (!scope || !event) return;
    if (event.target === scope) {
      close();
      return;
    }
    var trigger = event.target && event.target.closest
      ? event.target.closest("[data-slides-ai-close]")
      : null;
    if (trigger && scope.contains && scope.contains(trigger)) {
      stop(event);
      close();
    }
  }

  function watch(modal) {
    if (observer) {
      observer.disconnect();
      observer = null;
    }
    if (!modal) return;
    var Mutation = window.MutationObserver;
    var root = modal.parentNode;
    if (typeof Mutation !== "function" || !root) return;
    observer = new Mutation(function () {
      if (scope !== modal) return;
      if (!attached(modal) || modal.parentNode !== root) release(modal);
    });
    observer.observe(root, { childList: true });
  }

  function release(modal) {
    if (!modal) return;
    promptFocused = false;
    var kb = keyboard();
    if (kb && typeof kb.unregisterOverlay === "function") kb.unregisterOverlay(modal);
    if (typeof window.removeEventListener === "function") {
      window.removeEventListener("keydown", onScopeKeyDown, true);
    }
    if (typeof modal.removeEventListener === "function") {
      modal.removeEventListener("keydown", onModalKeyDown);
      modal.removeEventListener("click", onModalClick);
    }
    if (observer) {
      observer.disconnect();
      observer = null;
    }
    if (scope === modal) scope = null;
    var previous = lastFocus;
    lastFocus = null;
    if (previous && attached(previous) && typeof previous.focus === "function") {
      try { previous.focus(); } catch (error) { /* focus restoration is best effort */ }
    }
  }

  function activate(modal) {
    if (!modal || scope === modal) return;
    if (scope) release(scope);
    scope = modal;
    lastFocus = document.activeElement || null;
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    if (!modal.getAttribute("tabindex")) modal.setAttribute("tabindex", "-1");
    var kb = keyboard();
    if (kb && typeof kb.registerOverlay === "function") kb.registerOverlay(modal);
    if (typeof window.addEventListener === "function") {
      window.addEventListener("keydown", onScopeKeyDown, true);
    }
    if (typeof modal.addEventListener === "function") {
      modal.addEventListener("keydown", onModalKeyDown);
      modal.addEventListener("click", onModalClick);
    }
    watch(modal);
    focusPrompt(modal);
    promptFocused = !!promptField(modal) && document.activeElement === promptField(modal);
  }

  function close() {
    var modal = scope || findModal();
    if (!modal) return false;
    var root = modal.parentNode;
    if (root) root.removeChild(modal);
    else if (typeof modal.remove === "function") modal.remove();
    release(modal);
    return true;
  }

  /*
   * The fragment arrives through htmx (and the form body through a second
   * swap), so sync() is the single entry point: activate when #ai-modal is
   * present, release when it left the DOM, and keep focus in the prompt once
   * the second swap has rendered it.
   */
  function sync() {
    var modal = findModal();
    if (!modal) {
      if (scope) release(scope);
      return false;
    }
    if (scope !== modal) {
      activate(modal);
      return true;
    }
    /* The form body arrives in a second swap: move focus into the prompt
       once, without stealing it back after the user started navigating. */
    if (!promptFocused && promptField(modal)) {
      focusPrompt(modal);
      promptFocused = document.activeElement === promptField(modal);
    }
    return true;
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var detail = event && event.detail || {};
    var path = pathOf(detail);
    var target = detail.target || detail.elt || null;
    var inHost = target && target.id === HOST_ID;
    var inModal = target && target.closest && target.closest("#" + MODAL_ID);
    if (path !== MODAL_PATH && !inHost && !inModal) return;
    sync();
  });

  function boot() {
    sync();
  }

  if (document.readyState === "loading" && typeof document.addEventListener === "function") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }

  window.GBSlidesAiDialog = {
    sync: sync,
    close: close,
    isOpen: function () { return !!scope; },
    scope: function () { return scope; }
  };
})(window, document);
