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
  var FORM_PATH = "/suite/slides/forms/ai";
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

  /* Focus moves inside as soon as the dialog opens (the close control is the
     only focusable until the form loads). The prompt takes focus when it
     arrives unless the user already moved to another control inside. */
  function focusReady(modal) {
    var field = promptField(modal);
    if (!field) return;
    var active = document.activeElement;
    var close = modal.querySelector("[data-slides-ai-close]");
    var settled = !active || active === modal || active === close;
    if (!settled) return;
    if (typeof field.focus === "function") field.focus();
    promptFocused = document.activeElement === field;
  }

  function attr(body, name) {
    return body && body.getAttribute ? body.getAttribute(name) || "" : "";
  }

  function requestForm(modal) {
    var body = modal && modal.querySelector ? modal.querySelector("#ai-modal-body") : null;
    var htmx = window.htmx;
    if (!body || !attached(body) || !htmx || typeof htmx.ajax !== "function") return false;
    var url = attr(body, "data-ai-form-url") || FORM_PATH;
    var values = { presentation_id: attr(body, "data-ai-presentation-id") };
    var index = attr(body, "data-ai-slide-index");
    if (index) values.slide_index = index;
    htmx.ajax("POST", url, { target: body, swap: "innerHTML", values: values });
    return true;
  }

  function showFailure(modal) {
    var body = modal && modal.querySelector ? modal.querySelector("#ai-modal-body") : null;
    if (!body || !attached(body) || !document.createElement) return false;
    /* The fragment owns the user-facing copy (pt-BR like the rest of this
       server-rendered dialog); the module only renders it. */
    var message = attr(body, "data-ai-error");
    var label = attr(body, "data-ai-retry");
    if (!message || !label) return false;
    var alert = document.createElement("p");
    alert.setAttribute("role", "alert");
    alert.style.margin = "0 0 12px";
    alert.textContent = message;
    var retry = document.createElement("button");
    retry.type = "button";
    retry.textContent = label;
    retry.style.cssText = "background:#6366f1;color:#fff;border:none;padding:10px 16px;border-radius:4px;cursor:pointer;font-weight:600;min-height:44px;";
    retry.addEventListener("click", function () {
      if (!scope || scope !== modal) return;
      body.textContent = "";
      requestForm(modal);
      focusReady(modal);
    });
    body.textContent = "";
    body.appendChild(alert);
    body.appendChild(retry);
    if (typeof retry.focus === "function") retry.focus();
    return true;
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
    /* A dialog opened on top of this one owns the key first. */
    var top = kb && typeof kb.topDialog === "function" ? kb.topDialog() : null;
    if (top && top !== scope) return;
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
    if (!promptFocused) focusReady(modal);
    return true;
  }

  function onRequestError(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== FORM_PATH) return;
    if (!scope || !attached(scope)) return;
    showFailure(scope);
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var detail = event && event.detail || {};
    var path = pathOf(detail);
    var target = detail.target || detail.elt || null;
    var inHost = target && target.id === HOST_ID;
    var inModal = target && target.closest && target.closest("#" + MODAL_ID);
    if (path !== MODAL_PATH && !inHost && !inModal) return;
    /* A late swap belonging to a dialog that was already dismissed never
       touches the dialog that is open now. */
    var owner = target && target.closest ? target.closest("#" + MODAL_ID) : null;
    if (owner && owner !== scope) return;
    sync();
  });
  ["htmx:responseError", "htmx:sendError", "htmx:timeout"].forEach(function (name) {
    document.addEventListener(name, onRequestError);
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
