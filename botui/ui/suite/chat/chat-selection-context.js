"use strict";
/*
 * #3465 — Chat receives the suite's active selection.
 *
 * The line above the draft is the visible prefill: it is prepended/replaced in
 * place, so whatever the person had already typed stays below it untouched.
 * Nothing is sent: the message leaves only when the person presses Send, and
 * then the selection travels in the payload too. Removing the context chip
 * drops only the line this module inserted.
 */
(function (window, document) {
  var selection = window.GBSelection;
  if (!selection) return;
  if (window.__gbChatSelectionLoaded) {
    if (window.GBChatSelection) window.GBChatSelection.mount();
    return;
  }
  window.__gbChatSelectionLoaded = true;

  var inputEl = null;
  var chipEl = null;
  var chipLabel = null;
  var prefill = "";
  var bound = false;
  var retryTimer = 0;
  var consuming = false;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function composer() {
    if (inputEl && document.getElementById("messageInput") === inputEl) return inputEl;
    inputEl = document.getElementById("messageInput");
    return inputEl;
  }

  function announce(message) {
    if (!chipEl) return;
    var region = chipEl.querySelector(".chat-selection-announce");
    if (region) region.textContent = message || "";
  }

  function ensureChip(input) {
    if (chipEl && document.getElementById("chatSelectionContext") === chipEl) return chipEl;
    var stale = document.getElementById("chatSelectionContext");
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
    chipEl = null;
    chipLabel = null;
    var form = document.getElementById("chatForm") || input;
    var footer = document.querySelector("#chat-app footer") || (form && form.parentNode);
    if (!footer || !footer.insertBefore) return null;
    chipEl = document.createElement("div");
    chipEl.id = "chatSelectionContext";
    chipEl.className = "chat-selection-context";
    chipEl.hidden = true;
    var label = document.createElement("span");
    label.className = "chat-selection-label";
    chipLabel = label;
    var remove = document.createElement("button");
    remove.type = "button";
    remove.className = "chat-selection-remove";
    remove.textContent = "\u00d7";
    var removeLabel = t("selection-context-remove", "Remove context");
    remove.setAttribute("aria-label", removeLabel);
    remove.setAttribute("title", removeLabel);
    remove.addEventListener("click", drop);
    var region = document.createElement("span");
    region.className = "chat-selection-announce sr-only";
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    chipEl.appendChild(label);
    chipEl.appendChild(remove);
    chipEl.appendChild(region);
    if (form && form.parentNode === footer && form.nextSibling) footer.insertBefore(chipEl, form);
    else footer.insertBefore(chipEl, form || null);
    return chipEl;
  }

  function render(sel) {
    var input = composer();
    if (!input) return;
    ensureChip(input);
    if (!chipEl) return;
    chipEl.hidden = !sel;
    if (chipLabel) chipLabel.textContent = sel ? selection.describe(sel) : "";
    if (sel) chipEl.setAttribute("data-gb-selection", sel.id);
    else chipEl.removeAttribute("data-gb-selection");
  }

  function caretInto(input, previous, next) {
    var added = next.length - previous.length;
    if (document.activeElement !== input) return;
    var start = typeof input.selectionStart === "number" ? input.selectionStart : previous.length;
    var end = typeof input.selectionEnd === "number" ? input.selectionEnd : start;
    start = Math.max(0, Math.min(next.length, start + added));
    end = Math.max(0, Math.min(next.length, end + added));
    try {
      input.selectionStart = start;
      input.selectionEnd = start === end ? start : end;
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "GBChatSelection.caret");
    }
  }

  function apply(raw, opts) {
    var sel = raw ? selection.normalize(raw) : null;
    var input = composer();
    if (!input) {
      render(sel);
      return sel;
    }
    var previous = typeof input.value === "string" ? input.value : "";
    var line = sel ? selection.prefillLine(sel) : "";
    var next = sel
      ? selection.replacePrefill(previous, prefill, line)
      : (prefill ? selection.clearPrefill(previous, prefill) : previous);
    if (next !== previous) {
      input.value = next;
      caretInto(input, previous, next);
      try {
        input.dispatchEvent(new window.Event("input", { bubbles: true }));
      } catch (e) {
        /* older WebViews: the value is already set, autosize runs on next key */
      }
    }
    prefill = sel ? line : "";
    render(sel);
    if (!opts || opts.silent !== true) {
      announce(sel
        ? t("selection-context-announce", "Context added: {title}. Your draft was kept.", { title: sel.title })
        : t("selection-context-cleared", "Context removed."));
    }
    return sel;
  }

  function drop() {
    selection.clear();
    var input = composer();
    if (input && typeof input.focus === "function") input.focus({ preventScroll: true });
  }

  function mount() {
    var input = composer();
    if (!input) return false;
    apply(selection.get(), { silent: true });
    if (bound) return true;
    bound = true;
    document.addEventListener("gb:selection", function (event) {
      if (consuming || !composer()) return;
      apply(event.detail || null);
    });
    document.addEventListener("gb:deep-link", function (event) {
      var appId = String((event.detail && event.detail.appId) || "");
      if (appId.indexOf("chat") !== 0) return;
      if (!composer()) return;
      apply(selection.get());
    });
    window.addEventListener("gb-chat-message-sent", function () {
      if (!prefill) return;
      inputEl = composer();
      if (inputEl) inputEl.value = selection.clearPrefill(inputEl.value, prefill);
      prefill = "";
      if (chipEl) chipEl.hidden = true;
      if (chipLabel) chipLabel.textContent = "";
      consuming = true;
      selection.clear();
      consuming = false;
    });
    return true;
  }

  function boot() {
    if (mount()) {
      if (retryTimer) {
        window.clearInterval(retryTimer);
        retryTimer = 0;
      }
      return;
    }
    if (retryTimer) return;
    var tries = 0;
    retryTimer = window.setInterval(function () {
      if (mount() || ++tries > 25) {
        window.clearInterval(retryTimer);
        retryTimer = 0;
      }
    }, 120);
  }

  window.GBChatSelection = {
    apply: apply,
    mount: boot,
    currentPrefill: function () { return prefill; }
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window, document);
