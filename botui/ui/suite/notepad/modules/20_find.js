"use strict";

/* #3540 — inline find/replace for Notepad.
 *
 * Kept out of notepad.js so the editor file stays under the 450-line limit.
 * The editor owns the draft and persistence; this module only searches,
 * selects and rewrites the textarea value, then calls back into `persist`
 * and `mark`. */
(function (window) {
  if (window.GBNotepadFind) return;

  function init(ctx) {
    var root = ctx.root;
    var ta = ctx.ta;
    var status = ctx.status;
    var persist = ctx.persist;
    var mark = ctx.mark;
    var t = ctx.t;
    var logError = ctx.logError;
    var findStrip = root.querySelector("#gb-notepad-find");
    var findInput = root.querySelector("#gb-notepad-find-input");
    var replaceInput = root.querySelector("#gb-notepad-replace-input");
    var findCount = root.querySelector("#gb-notepad-find-count");
    var findUndo = root.querySelector("#gb-notepad-replace-undo");
    var rewriteBtn = root.querySelector("#gb-notepad-rewrite");
    var state = { positions: [], index: -1, savedRange: null, undo: null };

    function tpl(key, fallback, params) {
      var text = t(key, fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    }

    function escapeRegExp(value) {
      return String(value).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    }

    function saveRange() {
      if (document.activeElement === ta || findStrip.hidden) {
        state.savedRange = {
          start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
          end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
        };
      }
    }

    function restoreRange() {
      var range = state.savedRange;
      if (!range) return;
      var length = ta.value.length;
      var start = Math.max(0, Math.min(length, range.start));
      var end = Math.max(0, Math.min(length, range.end));
      ta.focus();
      try { ta.setSelectionRange(start, end); } catch (e) { logError(e, "notepad-find-range"); }
    }

    function matches(query) {
      var found = [];
      var haystack = ta.value.toLowerCase();
      var needle = String(query || "").toLowerCase();
      if (!needle) return found;
      var at = haystack.indexOf(needle);
      while (at !== -1) {
        found.push({ start: at, end: at + needle.length });
        at = haystack.indexOf(needle, at + Math.max(1, needle.length));
      }
      return found;
    }

    function selectMatch(index) {
      if (!state.positions.length) return;
      var count = state.positions.length;
      state.index = ((index % count) + count) % count;
      var match = state.positions[state.index];
      ta.focus();
      try { ta.setSelectionRange(match.start, match.end); } catch (e) { logError(e, "notepad-find-select"); }
      if (findCount) {
        findCount.textContent = tpl("notepad-find-count", "{index} of {total}", {
          index: state.index + 1,
          total: count,
        });
      }
    }

    function search(resetIndex) {
      state.positions = matches(findInput ? findInput.value : "");
      if (resetIndex) state.index = -1;
      if (!state.positions.length) {
        if (findCount) {
          findCount.textContent = findInput && findInput.value
            ? t("notepad-find-none", "No matches")
            : "";
        }
        return;
      }
      selectMatch(state.index < 0 ? 0 : state.index);
    }

    function openFind() {
      if (!findStrip) return;
      saveRange();
      findStrip.hidden = false;
      if (findInput) {
        findInput.focus();
        findInput.select();
      }
      search(true);
    }

    function closeFind(restore) {
      if (!findStrip) return;
      findStrip.hidden = true;
      state.positions = [];
      state.index = -1;
      if (findCount) findCount.textContent = "";
      if (restore !== false) restoreRange();
    }

    function snapshotForUndo() {
      state.undo = {
        value: ta.value,
        start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
        end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
      };
    }

    function replaceOne() {
      var query = findInput ? findInput.value : "";
      if (!query) return;
      var replacement = replaceInput ? replaceInput.value : "";
      var start = ta.selectionStart;
      var end = ta.selectionEnd;
      var selected = ta.value.slice(start, end);
      if (selected.toLowerCase() !== query.toLowerCase()) {
        search(true);
        return;
      }
      snapshotForUndo();
      ta.value = ta.value.slice(0, start) + replacement + ta.value.slice(end);
      // The browser normalizes CRLF in a textarea, so the replaced value keeps
      // the document's own line endings; only the query span changes.
      ta.setSelectionRange(start + replacement.length, start + replacement.length);
      persist();
      mark(true);
      search(true);
      if (findUndo) findUndo.hidden = false;
    }

    function replaceAll() {
      var query = findInput ? findInput.value : "";
      if (!query) return;
      var replacement = replaceInput ? replaceInput.value : "";
      var re = new RegExp(escapeRegExp(query), "gi");
      var hits = (ta.value.match(re) || []).length;
      if (!hits) {
        search(true);
        return;
      }
      snapshotForUndo();
      ta.value = ta.value.replace(re, function () { return replacement; });
      persist();
      mark(true);
      search(true);
      if (findUndo) findUndo.hidden = false;
      if (findCount) {
        findCount.textContent = tpl("notepad-replaced-count", "Replaced {count}", { count: hits });
      }
    }

    function undoReplace() {
      if (!state.undo) return;
      ta.value = state.undo.value;
      ta.setSelectionRange(state.undo.start, state.undo.end);
      state.undo = null;
      if (findUndo) findUndo.hidden = true;
      persist();
      mark(true);
      search(true);
    }

    function selectionExcerpt() {
      var start = typeof ta.selectionStart === "number" ? ta.selectionStart : 0;
      var end = typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0;
      if (end <= start) return "";
      return ta.value.slice(start, end);
    }

    function updateRewriteState() {
      if (rewriteBtn) rewriteBtn.disabled = !selectionExcerpt();
    }

    function openRewrite() {
      var excerpt = selectionExcerpt();
      if (!excerpt) return;
      if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
        status.textContent = t("notepad-chat-unavailable",
          "Chat is not available here. Open Chat from the desktop to rewrite a selection.");
        return;
      }
      // Only the reviewed excerpt leaves Notepad; the rest of the note stays.
      var preview = excerpt.length > 400 ? excerpt.slice(0, 400) + "…" : excerpt;
      window.GBEntityChat.open({
        app: "notepad",
        title: t("notepad-rewrite-title", "Rewrite this selection"),
        question: t("notepad-rewrite-question", "Please rewrite this selection more clearly, keeping its meaning."),
        context: { label: t("notepad-rewrite-context", "Selection: {text}", { text: preview }) },
        resolve: function () {
          return { allowed: !!root.isConnected && selectionExcerpt() === excerpt };
        }
      });
    }

    var findOpen = root.querySelector("#gb-notepad-find-open");
    if (findOpen) findOpen.addEventListener("click", openFind);
    if (findStrip) {
      var prev = root.querySelector("#gb-notepad-find-prev");
      var next = root.querySelector("#gb-notepad-find-next");
      var close = root.querySelector("#gb-notepad-find-close");
      var one = root.querySelector("#gb-notepad-replace-one");
      var all = root.querySelector("#gb-notepad-replace-all");
      if (prev) prev.addEventListener("click", function () {
        if (state.positions.length) selectMatch(state.index - 1);
      });
      if (next) next.addEventListener("click", function () {
        if (state.positions.length) selectMatch(state.index + 1);
      });
      if (one) one.addEventListener("click", replaceOne);
      if (all) all.addEventListener("click", replaceAll);
      if (close) close.addEventListener("click", function () { closeFind(true); });
      if (findUndo) findUndo.addEventListener("click", undoReplace);
      if (findInput) findInput.addEventListener("input", function () { search(true); });
      if (findInput) {
        findInput.addEventListener("keydown", function (e) {
          if (e.key === "Enter") {
            e.preventDefault();
            if (e.shiftKey) selectMatch(state.index - 1);
            else if (state.positions.length) selectMatch(state.index + 1);
            else search(true);
          } else if (e.key === "Escape") {
            e.preventDefault();
            closeFind(true);
          }
        });
      }
    }
    if (rewriteBtn) rewriteBtn.addEventListener("click", openRewrite);
    ["select", "keyup", "mouseup"].forEach(function (name) {
      ta.addEventListener(name, updateRewriteState);
    });
    document.addEventListener("keydown", function (e) {
      if (!findStrip) return;
      if ((e.ctrlKey || e.metaKey) && (e.key === "f" || e.key === "F")) {
        if (!document.activeElement || !root.contains(document.activeElement)) return;
        e.preventDefault();
        openFind();
      } else if (e.key === "Escape" && !findStrip.hidden) {
        e.preventDefault();
        closeFind(true);
      }
    });
    updateRewriteState();

    return { open: openFind, close: closeFind, updateSelection: updateRewriteState };
  }

  window.GBNotepadFind = { init: init };
})(window);
