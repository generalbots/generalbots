"use strict";

/* #3540 — contextual Chat handoff for a Notepad selection.
 *
 * The editor owns the draft. This module only offers the reviewed excerpt to
 * the shared handoff (entity-chat.js), which places a draft in Chat; nothing
 * is sent or applied automatically. Closing the panel returns focus and the
 * caret to where the writer left them. */
(function (window) {
  if (window.GBNotepadRewrite) return;

  function init(ctx) {
    var root = ctx.root;
    var ta = ctx.ta;
    var status = ctx.status;
    var t = ctx.t;
    var logError = ctx.logError;
    var scopeOf = ctx.scope || function () { return ""; };
    var noteOf = ctx.note || function () { return ""; };
    var button = root.querySelector("#gb-notepad-rewrite");
    var panel = root.querySelector("#gb-notepad-rewrite-panel");
    var excerptBox = root.querySelector("#gb-notepad-rewrite-excerpt");
    var host = root.querySelector("#gb-notepad-rewrite-host");
    var closeBtn = root.querySelector("#gb-notepad-rewrite-close");
    var state = { chat: null, ref: null, range: null };

    function tpl(key, fallback, params) {
      var text = t(key, fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    }

    function selectionExcerpt() {
      var start = typeof ta.selectionStart === "number" ? ta.selectionStart : 0;
      var end = typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0;
      if (end <= start) return "";
      return ta.value.slice(start, end);
    }

    function previewText(text) {
      return text.length > 400 ? text.slice(0, 400) + "\u2026" : text;
    }

    function captureRange() {
      return {
        start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
        end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
        scrollTop: typeof ta.scrollTop === "number" ? ta.scrollTop : 0,
      };
    }

    function restoreRange(range) {
      if (!range) return;
      var length = ta.value.length;
      var start = Math.max(0, Math.min(length, range.start));
      var end = Math.max(0, Math.min(length, range.end));
      if (typeof ta.focus === "function") ta.focus();
      try { ta.setSelectionRange(start, end); } catch (e) { logError(e, "notepad-rewrite-range"); }
      var scrollMax = typeof ta.scrollHeight === "number" ? ta.scrollHeight : length;
      ta.scrollTop = Math.max(0, Math.min(scrollMax, range.scrollTop || 0));
    }

    function contextLine(text) {
      return tpl("notepad-rewrite-context", "Selection: {text}", { text: previewText(text) });
    }

    function chatAllowed() {
      var ref = state.ref;
      if (!ref || root.isConnected === false) return { allowed: false };
      if (scopeOf() !== ref.scope || noteOf() !== ref.note) return { allowed: false };
      if (selectionExcerpt() !== ref.text) return { allowed: false };
      return { allowed: true };
    }

    function updateSelection() {
      if (button) button.disabled = !selectionExcerpt();
      if (!state.chat || !state.ref) return;
      var current = selectionExcerpt();
      var same = current === state.ref.text;
      state.chat.update({
        entity: { type: "app", id: "notepad", name: "Notepad" },
        context: same ? contextLine(state.ref.text) : "",
      });
      if (excerptBox) {
        excerptBox.textContent = same
          ? contextLine(state.ref.text)
          : t("entity-chat-context-unavailable",
            "This selection is no longer available. Choose it again to ask about it.");
      }
    }

    function open() {
      var text = selectionExcerpt();
      if (!text) return;
      if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
        status.textContent = t("notepad-chat-unavailable",
          "Chat is not available here. Open Chat from the desktop to rewrite a selection.");
        return;
      }
      state.range = captureRange();
      state.ref = { text: text, scope: scopeOf(), note: noteOf() };
      if (excerptBox) excerptBox.textContent = contextLine(text);
      if (panel) panel.hidden = false;
      if (!state.chat) {
        state.chat = window.GBEntityChat.attach(host, {
          id: "notepad",
          entity: { type: "app", id: "notepad", name: "Notepad" },
          context: contextLine(text),
          question: t("notepad-rewrite-question",
            "Please rewrite this selection more clearly, keeping its meaning."),
          recheck: chatAllowed,
        });
      } else {
        state.chat.update({
          entity: { type: "app", id: "notepad", name: "Notepad" },
          context: contextLine(text),
        });
      }
    }

    function close(restore) {
      if (panel) panel.hidden = true;
      state.ref = null;
      if (restore !== false) restoreRange(state.range);
      state.range = null;
    }

    function reset() {
      close(false);
      state.chat = null;
      if (button) button.disabled = true;
      if (host) host.textContent = "";
      if (excerptBox) excerptBox.textContent = "";
    }

    if (button) button.addEventListener("click", open);
    if (closeBtn) closeBtn.addEventListener("click", function () { close(true); });
    ["select", "keyup", "mouseup", "input"].forEach(function (name) {
      ta.addEventListener(name, updateSelection);
    });
    document.addEventListener("keydown", function (e) {
      if (e.key !== "Escape" || !panel || panel.hidden) return;
      var active = document.activeElement;
      var inside = !!(active && root.contains && root.contains(active));
      var inPanel = !!(active && panel.contains && panel.contains(active));
      if (!inside && !inPanel) return;
      e.preventDefault();
      close(true);
    });
    updateSelection();

    return { open: open, close: close, reset: reset, updateSelection: updateSelection };
  }

  window.GBNotepadRewrite = { init: init };
})(window);
