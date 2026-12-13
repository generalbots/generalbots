"use strict";

/* #3540 — inline find/replace for Notepad.
 *
 * Kept out of notepad.js so the editor file stays under the 450-line limit.
 * The editor owns the draft and persistence; this module only searches,
 * previews a replacement list, rewrites the textarea value and calls back
 * into `persist` and `mark`. The pre-find selection and scroll position are
 * kept here so closing the strip returns the writer to the exact place. */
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
    var scopeOf = ctx.scope || function () { return ""; };
    var noteOf = ctx.note || function () { return ""; };
    var findStrip = root.querySelector("#gb-notepad-find");
    var findInput = root.querySelector("#gb-notepad-find-input");
    var replaceInput = root.querySelector("#gb-notepad-replace-input");
    var findCount = root.querySelector("#gb-notepad-find-count");
    var findUndo = root.querySelector("#gb-notepad-replace-undo");
    var rewriteBtn = root.querySelector("#gb-notepad-rewrite");
    var reviewPanel = root.querySelector("#gb-notepad-replace-review");
    var reviewTitle = root.querySelector("#gb-notepad-review-title");
    var reviewList = root.querySelector("#gb-notepad-review-list");
    var reviewApply = root.querySelector("#gb-notepad-review-apply");
    var reviewCancel = root.querySelector("#gb-notepad-review-cancel");
    var rewritePanel = root.querySelector("#gb-notepad-rewrite-panel");
    var rewriteExcerpt = root.querySelector("#gb-notepad-rewrite-excerpt");
    var rewriteHost = root.querySelector("#gb-notepad-rewrite-host");
    var rewriteClose = root.querySelector("#gb-notepad-rewrite-close");
    var state = {
      positions: [],
      index: -1,
      savedRange: null,
      undo: null,
      review: null,
      chat: null,
      chatRef: null,
    };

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

    function clamp(value, max) {
      return Math.max(0, Math.min(max, value));
    }

    function currentRange() {
      return {
        start: typeof ta.selectionStart === "number" ? ta.selectionStart : 0,
        end: typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0,
        scrollTop: typeof ta.scrollTop === "number" ? ta.scrollTop : 0,
      };
    }

    function saveRange() {
      state.savedRange = currentRange();
    }

    function restoreRange(range) {
      if (!range) return;
      var length = ta.value.length;
      var start = clamp(range.start, length);
      var end = clamp(range.end, length);
      if (typeof ta.focus === "function") ta.focus();
      try { ta.setSelectionRange(start, end); } catch (e) { logError(e, "notepad-find-range"); }
      var scrollMax = typeof ta.scrollHeight === "number" ? ta.scrollHeight : length;
      ta.scrollTop = clamp(range.scrollTop || 0, scrollMax);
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

    function lineAt(value, index) {
      var line = 1;
      var at = 0;
      while (at < index) {
        if (value.charAt(at) === "\n") line += 1;
        at += 1;
      }
      return line;
    }

    function excerpt(value, start, end) {
      var text = value.slice(start, end).replace(/\r?\n/g, " \u21b5 ");
      if (text.length > 120) text = text.slice(0, 119) + "\u2026";
      return text || " ";
    }

    function updateCount() {
      if (!findCount) return;
      if (!findInput || !findInput.value) { findCount.textContent = ""; return; }
      if (!state.positions.length) {
        findCount.textContent = t("notepad-find-none", "No matches");
        return;
      }
      var index = state.index < 0 ? 0 : state.index;
      findCount.textContent = tpl("notepad-find-count", "{index} of {total}", {
        index: index + 1,
        total: state.positions.length,
      });
    }

    function recompute() {
      state.positions = matches(findInput ? findInput.value : "");
    }

    function selectMatch(index) {
      if (!state.positions.length) return;
      var count = state.positions.length;
      state.index = ((index % count) + count) % count;
      var match = state.positions[state.index];
      if (typeof ta.focus === "function") ta.focus();
      try { ta.setSelectionRange(match.start, match.end); } catch (e) { logError(e, "notepad-find-select"); }
      updateCount();
    }

    function indexAt(position) {
      if (!state.positions.length) { state.index = -1; updateCount(); return; }
      var index = 0;
      for (var i = 0; i < state.positions.length; i += 1) {
        if (state.positions[i].start >= position) { index = i; break; }
        index = i;
      }
      state.index = index;
      updateCount();
    }

    function search(resetIndex) {
      recompute();
      if (resetIndex) state.index = -1;
      if (!state.positions.length) { state.index = -1; updateCount(); return; }
      selectMatch(state.index < 0 ? 0 : state.index);
    }

    function hideReview() {
      state.review = null;
      if (reviewPanel) reviewPanel.hidden = true;
      if (reviewList) reviewList.textContent = "";
    }

    function openFind(focusReplace) {
      if (!findStrip) return;
      saveRange();
      hideReview();
      findStrip.hidden = false;
      var input = focusReplace && replaceInput ? replaceInput : findInput;
      if (input) {
        if (typeof input.focus === "function") input.focus();
        if (typeof input.select === "function") input.select();
      }
      search(true);
    }

    function closeFind(restore) {
      if (!findStrip) return;
      hideReview();
      findStrip.hidden = true;
      state.positions = [];
      state.index = -1;
      if (findCount) findCount.textContent = "";
      if (restore !== false) restoreRange(state.savedRange);
    }

    function snapshotForUndo(range) {
      state.undo = {
        value: ta.value,
        start: range ? range.start : (typeof ta.selectionStart === "number" ? ta.selectionStart : 0),
        end: range ? range.end : (typeof ta.selectionEnd === "number" ? ta.selectionEnd : 0),
        scrollTop: range ? range.scrollTop : (typeof ta.scrollTop === "number" ? ta.scrollTop : 0),
      };
    }

    function showUndo() {
      if (findUndo) findUndo.hidden = false;
    }

    function persistAndMark() {
      persist();
      mark(true);
    }

    function mapPosition(position, hits, queryLength, replacementLength) {
      var shift = 0;
      for (var i = 0; i < hits.length; i += 1) {
        var hit = hits[i];
        if (position >= hit.end) {
          shift += replacementLength - queryLength;
          continue;
        }
        if (position > hit.start) {
          return hit.start + shift + Math.min(position - hit.start, replacementLength);
        }
        break;
      }
      return position + shift;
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
      snapshotForUndo(currentRange());
      ta.value = ta.value.slice(0, start) + replacement + ta.value.slice(end);
      // The browser normalizes CRLF in a textarea, so only the matched span
      // changes; every other line ending in the document is left untouched.
      var caret = start + replacement.length;
      ta.setSelectionRange(caret, caret);
      persistAndMark();
      recompute();
      indexAt(caret);
      showUndo();
    }

    function renderReview(hits, replacement) {
      if (!reviewList) return;
      reviewList.textContent = "";
      hits.slice(0, 50).forEach(function (hit) {
        var row = document.createElement("li");
        row.className = "gb-notepad-review-row";
        var line = document.createElement("span");
        line.className = "gb-notepad-review-line";
        line.textContent = "#" + lineAt(state.review.value, hit.start);
        var diff = document.createElement("span");
        diff.className = "gb-notepad-review-diff";
        diff.textContent = excerpt(state.review.value, hit.start, hit.end) +
          " \u2192 " + excerpt(replacement, 0, replacement.length);
        row.appendChild(line);
        row.appendChild(diff);
        reviewList.appendChild(row);
      });
      if (hits.length > 50) {
        var more = document.createElement("li");
        more.className = "gb-notepad-review-more";
        more.textContent = "+" + (hits.length - 50);
        reviewList.appendChild(more);
      }
      if (reviewTitle) {
        reviewTitle.textContent = t("notepad-replace-all", "Replace all") + " \u00b7 " + hits.length;
      }
      if (reviewPanel) {
        reviewPanel.hidden = false;
        if (reviewApply && state.review && state.review.positions.length) reviewApply.focus();
      }
      updateCount();
    }

    function reviewAll() {
      var query = findInput ? findInput.value : "";
      if (!query) return;
      var replacement = replaceInput ? replaceInput.value : "";
      var hits = matches(query);
      if (!hits.length) { hideReview(); search(true); return; }
      state.review = {
        value: ta.value,
        query: query,
        replacement: replacement,
        positions: hits,
      };
      renderReview(hits, replacement);
    }

    function applyReview() {
      if (!state.review) return;
      // The preview is only a proposal: if the draft moved since it was
      // rendered, discard the proposal instead of replacing unseen text.
      if (ta.value !== state.review.value) { hideReview(); search(true); return; }
      var hits = state.review.positions;
      var query = state.review.query;
      var replacement = state.review.replacement;
      var range = currentRange();
      snapshotForUndo(range);
      var re = new RegExp(escapeRegExp(query), "gi");
      ta.value = ta.value.replace(re, function () { return replacement; });
      var length = ta.value.length;
      var start = mapPosition(range.start, hits, query.length, replacement.length);
      var end = mapPosition(range.end, hits, query.length, replacement.length);
      hideReview();
      ta.setSelectionRange(clamp(start, length), clamp(end, length));
      ta.scrollTop = range.scrollTop;
      persistAndMark();
      recompute();
      indexAt(start);
      showUndo();
    }

    function undoReplace() {
      if (!state.undo) return;
      var undo = state.undo;
      state.undo = null;
      ta.value = undo.value;
      restoreRange(undo);
      if (findUndo) findUndo.hidden = true;
      persistAndMark();
      recompute();
      indexAt(undo.start);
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

    function chatContext() {
      return state.chatRef
        ? tpl("notepad-rewrite-context", "Selection: {text}", { text: previewText(state.chatRef.text) })
        : "";
    }

    function chatAllowed() {
      var ref = state.chatRef;
      if (!ref || !root.isConnected) return { allowed: false };
      if (scopeOf() !== ref.scope || noteOf() !== ref.note) return { allowed: false };
      if (selectionExcerpt() !== ref.text) return { allowed: false };
      return { allowed: true };
    }

    function updateChatContext() {
      if (!state.chat) return;
      var ref = state.chatRef;
      var current = selectionExcerpt();
      var allowed = !!(ref && current === ref.text);
      state.chat.update({
        entity: { type: "app", id: "notepad", name: "Notepad" },
        context: allowed ? chatContext() : "",
      });
      if (rewriteExcerpt) {
        rewriteExcerpt.textContent = allowed
          ? chatContext()
          : t("entity-chat-context-unavailable",
            "This selection is no longer available. Choose it again to ask about it.");
      }
    }

    function openRewrite() {
      var excerpt = selectionExcerpt();
      if (!excerpt) return;
      if (!window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") {
        status.textContent = t("notepad-chat-unavailable",
          "Chat is not available here. Open Chat from the desktop to rewrite a selection.");
        return;
      }
      state.chatRef = { text: excerpt, scope: scopeOf(), note: noteOf() };
      if (rewriteExcerpt) {
        rewriteExcerpt.textContent = tpl("notepad-rewrite-context", "Selection: {text}", {
          text: previewText(excerpt),
        });
      }
      if (rewritePanel) rewritePanel.hidden = false;
      if (!state.chat) {
        state.chat = window.GBEntityChat.attach(rewriteHost, {
          id: "notepad",
          entity: { type: "app", id: "notepad", name: "Notepad" },
          context: chatContext(),
          question: t("notepad-rewrite-question",
            "Please rewrite this selection more clearly, keeping its meaning."),
          recheck: chatAllowed,
        });
      } else {
        state.chat.update({
          entity: { type: "app", id: "notepad", name: "Notepad" },
          context: chatContext(),
        });
      }
    }

    function closeChat(restore) {
      if (rewritePanel) rewritePanel.hidden = true;
      state.chatRef = null;
      if (restore !== false) restoreRange(state.savedRange);
    }

    function updateRewriteState() {
      if (rewriteBtn) rewriteBtn.disabled = !selectionExcerpt();
      updateChatContext();
    }

    function reset() {
      hideReview();
      closeChat(false);
      state.positions = [];
      state.index = -1;
      state.savedRange = null;
      state.undo = null;
      state.chat = null;
      state.chatRef = null;
      if (findUndo) findUndo.hidden = true;
      if (findCount) findCount.textContent = "";
      if (findStrip) findStrip.hidden = true;
      if (rewriteHost) rewriteHost.textContent = "";
      if (rewriteExcerpt) rewriteExcerpt.textContent = "";
    }

    var findOpen = root.querySelector("#gb-notepad-find-open");
    if (findOpen) findOpen.addEventListener("click", function () { openFind(false); });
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
      if (all) all.addEventListener("click", reviewAll);
      if (close) close.addEventListener("click", function () { closeFind(true); });
      if (findUndo) findUndo.addEventListener("click", undoReplace);
      if (reviewApply) reviewApply.addEventListener("click", applyReview);
      if (reviewCancel) reviewCancel.addEventListener("click", function () {
        hideReview();
        if (findInput) search(true);
      });
      if (findInput) findInput.addEventListener("input", function () { search(true); });
      if (findInput) {
        findInput.addEventListener("keydown", function (e) {
          if (e.key === "Enter") {
            e.preventDefault();
            if (e.shiftKey) selectMatch(state.index - 1);
            else if (state.positions.length) selectMatch(state.index + 1);
            else search(true);
          }
        });
      }
      if (replaceInput) {
        replaceInput.addEventListener("keydown", function (e) {
          if (e.key === "Enter") {
            e.preventDefault();
            replaceOne();
          }
        });
      }
    }
    if (rewriteBtn) rewriteBtn.addEventListener("click", openRewrite);
    if (rewriteClose) rewriteClose.addEventListener("click", function () { closeChat(true); });
    ["select", "keyup", "mouseup"].forEach(function (name) {
      ta.addEventListener(name, updateRewriteState);
    });
    document.addEventListener("keydown", function (e) {
      var active = document.activeElement;
      var inside = !!(active && root.contains && root.contains(active));
      if ((e.ctrlKey || e.metaKey) && (e.key === "f" || e.key === "F")) {
        if (!inside) return;
        e.preventDefault();
        openFind(false);
      } else if ((e.ctrlKey || e.metaKey) && (e.key === "h" || e.key === "H")) {
        if (!inside) return;
        e.preventDefault();
        openFind(true);
      } else if (e.key === "F3" && findStrip && !findStrip.hidden) {
        if (!inside) return;
        e.preventDefault();
        if (state.positions.length) selectMatch(state.index + (e.shiftKey ? -1 : 1));
      } else if (e.key === "Escape") {
        if (rewritePanel && !rewritePanel.hidden &&
            (inside || (rewritePanel.contains && rewritePanel.contains(active)))) {
          e.preventDefault();
          closeChat(true);
        } else if (findStrip && !findStrip.hidden) {
          e.preventDefault();
          closeFind(true);
        }
      }
    });
    updateRewriteState();

    return {
      open: openFind,
      close: closeFind,
      updateSelection: updateRewriteState,
      reset: reset,
      noteChanged: reset,
      reviewAll: reviewAll,
      applyReview: applyReview,
    };
  }

  window.GBNotepadFind = { init: init };
})(window);
