"use strict";
// ensureDocArticle in 03a_article.js publishes data-gb-field-alias", "document body".
function getActiveArticle() {
  return document.querySelector("article[contenteditable]");
}
function updatePageCount(measuredHeight) {
  var el = document.getElementById("pageCount");
  if (!el) return;
  var article = getActiveArticle();
  if (!article) {
    el.textContent = docsT("docs-page-count", "1 page", { count: 1 });
    return;
  }
  // #3709 — a virtualized article only holds a bounded window, so its DOM
  // height is not the document height. The model already paginated every page.
  var virtual = article.__docsVirtualCtrl;
  if (virtual && virtual.model && virtual.model.pageCount) {
    var pages = Math.max(1, virtual.model.pageCount);
    el.textContent = docsT(
      "docs-page-count",
      pages + " page" + (pages !== 1 ? "s" : ""),
      { count: pages },
    );
    return;
  }
  // #3725 — the shared measurement tick reads scrollHeight once and hands the
  // same number to the counter and to the page guides. Direct callers still pass
  // no height and keep their own read.
  var h = typeof measuredHeight === "number" && isFinite(measuredHeight)
    ? measuredHeight
    : article.scrollHeight;
  var pageH = parseInt(article.dataset.pageH, 10) || 1123;
  var count = Math.max(1, Math.ceil(h / pageH));
  el.textContent = docsT(
    "docs-page-count",
    count + " page" + (count !== 1 ? "s" : ""),
    { count: count },
  );
}

// #3725 — a full article.textContent read is O(document) per keystroke, so the
// plain-text length is cached and moved with each collaboration edit. A changed
// first/last child means a structural replacement (innerHTML fill, undo, another
// editor), and only then, or on the deferred measurement tick below, is the DOM
// text re-read.
function docsTextFingerprint(article) {
  return {
    first: article.firstChild || null,
    last: article.lastChild || null,
    count: article.childNodes ? article.childNodes.length : -1
  };
}
function docsSameTextFingerprint(a, b) {
  return !!a && !!b && a.first === b.first && a.last === b.last && a.count === b.count;
}
function docsRefreshTextLength(article) {
  if (!article) return 0;
  article.__docsTextLength = getPlainTextLength(article);
  article.__docsTextFingerprint = docsTextFingerprint(article);
  article.__docsTextLengthStale = false;
  return article.__docsTextLength;
}
function docsCachedTextLength(article) {
  if (!article) return 0;
  if (typeof article.__docsTextLength !== "number" ||
      !docsSameTextFingerprint(article.__docsTextFingerprint, docsTextFingerprint(article))) {
    return docsRefreshTextLength(article);
  }
  return article.__docsTextLength;
}
// The input handler runs after the browser mutation, so a changed fingerprint
// there is the edit itself, not an external replacement. The programmatic
// fallback keeps the last known length and derives the delta from the new text.
function docsStoredTextLength(article) {
  if (!article) return 0;
  if (typeof article.__docsTextLength !== "number") return docsRefreshTextLength(article);
  return article.__docsTextLength;
}
function docsNoteTextLength(article, length) {
  if (!article || typeof length !== "number" || !isFinite(length) || length < 0) return;
  article.__docsTextLength = length;
  article.__docsTextFingerprint = docsTextFingerprint(article);
  article.__docsTextLengthStale = false;
}
function docsMarkTextLengthStale(article) {
  if (article) article.__docsTextLengthStale = true;
}
function docsRefreshStaleTextLength(article) {
  if (article && article.__docsTextLengthStale === true) docsRefreshTextLength(article);
}

// #3725 — one coalesced measurement per typing burst. The input handler only
// schedules; the timer, and then an idle slot when the browser has one, performs
// the reads. The height is read once and passed to both consumers so the page
// counter and the guides agree. Reads never move the caret.
var docsMeasureTimer = null;
function docsMeasureNow() {
  docsMeasureTimer = null;
  var article = getActiveArticle();
  if (!article) return;
  docsRefreshStaleTextLength(article);
  if (typeof window.docsPrepareMeasurement === "function") {
    window.docsPrepareMeasurement(article);
  }
  var measuredHeight = article.scrollHeight;
  updatePageCount(measuredHeight);
  if (window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.updateStats) {
    window.DocsLarge.Virtual.updateStats(article);
  }
  if (typeof window.docsMeasurePageLayout === "function") {
    window.docsMeasurePageLayout(article, measuredHeight);
  }
}
function scheduleDocsMeasure() {
  if (typeof setTimeout !== "function") return;
  if (docsMeasureTimer !== null) clearTimeout(docsMeasureTimer);
  docsMeasureTimer = setTimeout(function () {
    if (typeof window.requestIdleCallback === "function") {
      window.requestIdleCallback(docsMeasureNow, { timeout: 300 });
    } else if (typeof window.requestAnimationFrame === "function") {
      window.requestAnimationFrame(docsMeasureNow);
    } else {
      docsMeasureNow();
    }
  }, typeof DOCS_MEASURE_DEBOUNCE_MS === "number" ? DOCS_MEASURE_DEBOUNCE_MS : 140);
}
window.scheduleDocsMeasure = scheduleDocsMeasure;
// The input listener may be exercised in stripped harnesses that provide only
// scheduleSave; the provider still keeps the innerHTML read out of the keystroke.
function docsQueueArticleSave(article) {
  if (!article) return;
  if (typeof scheduleSaveArticle === "function") {
    scheduleSaveArticle(article);
    return;
  }
  scheduleSave(article.dataset ? article.dataset.docId : null, function () {
    return article.innerHTML;
  });
}
// #3867 — formatting commands mutate markup, not text. The delta builder used
// to see the selected text unchanged and emit it as a replacement of itself,
// which made the peer drop the mark. Carry the mark and its range instead.
function docsCollabFormatMark(inputType) {
  if (inputType === "formatBold") return "bold";
  if (inputType === "formatItalic") return "italic";
  if (inputType === "formatUnderline") return "underline";
  return "";
}

function docsCollabEditPayload(article, pendingEdit, lastTextLength) {
  var text = article.textContent || "";
  var newLength = text.length;
  var edit = pendingEdit || {};
  var oldLength = typeof edit.textLength === "number" ? edit.textLength : lastTextLength;
  var start = typeof edit.selectionStart === "number" ? edit.selectionStart : null;
  var end = typeof edit.selectionEnd === "number" ? edit.selectionEnd : null;
  var inputType = edit.inputType || "";

  // #3867 — a format command changes markup only. When the mark path above did
  // not claim it, never replay the untouched selection as a text replacement.
  if (inputType.indexOf("format") === 0 && newLength === oldLength) return null;

  if (start !== null && end !== null) {
    start = Math.max(0, Math.min(start, oldLength));
    end = Math.max(start, Math.min(end, oldLength));
    // #3724 — a collapsed deletion is the one case where the post-edit caret
    // is the useful anchor: Backspace leaves it before the removed run and
    // Delete leaves it after the same run. Keep the length-delta branch.
    if (start === end && newLength < oldLength && inputType.indexOf("delete") >= 0) {
      return { position: getCaretCharacterOffsetWithin(article), content: "", removeLength: oldLength - newLength };
    }
    // The selection was [start, end) before the mutation, so applyDeltaEdit
    // must remove exactly that span at preStart. The inserted text is the
    // slice that makes old[:start] + inserted + old[end:] equal the new text.
    var removeLength = end - start;
    var insertedEnd = newLength - oldLength + end;
    var content = insertedEnd > start ? text.substring(start, insertedEnd) : "";
    if (content.length > 0 || removeLength > 0) {
      return { position: start, content: content, removeLength: removeLength };
    }
  }

  // Some browsers omit beforeinput. For an insertion the new caret follows
  // the inserted text, so the length delta extends backward from that caret.
  var pos = getCaretCharacterOffsetWithin(article);
  var delta = newLength - oldLength;
  if (delta > 0) {
    if (pos < delta) return null;
    return { position: pos - delta, content: text.slice(pos - delta, pos), removeLength: 0 };
  }
  if (delta < 0) return { position: pos, content: "", removeLength: -delta };
  return null;
}

function attachEditorHandlers(host) {
  if (!host) return;
  var article = host.querySelector("article[contenteditable]");
  if (!article || article.__docsBound) return;
  article.__docsBound = true;
  bindDocsClose(article);
  if (typeof docsAttachSelection === "function") docsAttachSelection(article);
  article.addEventListener("keydown", function (event) {
    if (window.GBBotPlugin) window.GBBotPlugin.onClipboardShortcut(event, { app: "docs", surface: article });
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "s") return;
    event.preventDefault();
    scheduleSave(article.dataset.docId, article.innerHTML);
    flushDocSave(article.dataset.docId);
  });
  // Seed the cache once; every later keystroke moves it from the edit delta.
  docsRefreshTextLength(article);
  var pendingEdit = null;
  article.addEventListener("beforeinput", function (e) {
    // #3724 — the mutation has not happened yet, so this is the only place
    // where the real pre-edit selection is still readable. The old code read
    // the caret during "input" (after the browser moved it) and sliced forward,
    // which turned "paste XY at 3" into "insert de at 5" for peers.
    var targets = e.getTargetRanges ? e.getTargetRanges() : [];
    // An IME or spellchecker can replace a span even when the caret is collapsed.
    var selection = getSelectionCharacterOffsets(article, targets.length === 1 ? targets[0] : null);
    // A collaborator that connects mid-burst inherits a length the non-collab
    // keystrokes left stale; re-read once on that transition, never per key.
    var collabLive = !!(window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected());
    if (collabLive && article.__docsTextLengthTracked !== true) docsRefreshTextLength(article);
    article.__docsTextLengthTracked = collabLive;
    pendingEdit = {
      inputType: e.inputType,
      selectionStart: selection.start,
      selectionEnd: selection.end,
      textLength: docsCachedTextLength(article)
    };
  });
  article.addEventListener("input", function (e) {
    docsQueueArticleSave(article);
    scheduleDocsMeasure();
    // #3855 — a whole-document replacement (translation) knows both its
    // pre-image and its result, so it must travel as one complete replace
    // transaction. Consume that intent before the caret/length fallback can
    // turn it into a partial insertion or a no-op.
    var replacement = article.__docsPendingReplace || null;
    article.__docsPendingReplace = null;
    // #3867 — docsFormat records the mark and the pre-command range; a native
    // Ctrl+B reaches this handler through beforeinput's format inputType.
    var format = article.__docsPendingFormat || null;
    article.__docsPendingFormat = null;
    var formatMark = format && format.mark ? format.mark : docsCollabFormatMark(pendingEdit && pendingEdit.inputType);
    var formatRange = format && format.length > 0
      ? { position: format.position, length: format.length }
      : (pendingEdit && pendingEdit.selectionEnd > pendingEdit.selectionStart
        ? { position: pendingEdit.selectionStart, length: pendingEdit.selectionEnd - pendingEdit.selectionStart }
        : null);
    var nextLength = null;
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      var preEditLength = pendingEdit && typeof pendingEdit.textLength === "number"
        ? pendingEdit.textLength
        : docsStoredTextLength(article);
      if (formatMark && formatRange && formatRange.length > 0) {
        var active = true;
        if (typeof docsInlineMarkState === "function") {
          active = docsInlineMarkState(article, formatRange.position, formatRange.position + formatRange.length, formatMark);
        }
        window.GBCollab.debouncedTypingStart(formatRange.position);
        window.GBCollab.sendEdit({ position: formatRange.position, content: "", length: formatRange.length, removeLength: 0, format: formatMark, active: active });
        // A mark never changes the plain-text length.
        nextLength = preEditLength;
      } else if (replacement) {
        window.GBCollab.debouncedTypingStart(replacement.position);
        // #3855 — carry the complete formatted body, not its flattened text:
        // a plain-text replace drops block boundaries and inline marks, so the
        // peer's replay could never equal the autosaved HTML.
        window.GBCollab.sendEdit({
          position: replacement.position,
          content: replacement.html,
          length: replacement.html.length,
          removeLength: replacement.removeLength,
          format: "html"
        });
        // The cached length tracks plain text, not the HTML payload.
        nextLength = typeof replacement.textLength === "number"
          ? replacement.textLength
          : (article.textContent || "").length;
      } else {
        // #3865 — Enter/Shift+Enter are structural: the flat text may not change
        // at all, so the length delta below returns null. Carry the resulting
        // block(s) as a distinct paragraph/line-break operation instead.
        var structure = typeof docsCollabStructurePayload === "function"
          ? docsCollabStructurePayload(article, pendingEdit)
          : null;
        if (structure) {
          window.GBCollab.debouncedTypingStart(structure.position);
          window.GBCollab.sendEdit(structure);
          nextLength = (article.textContent || "").length;
        } else {
          var edit = docsCollabEditPayload(article, pendingEdit, preEditLength);
          if (edit) {
            window.GBCollab.debouncedTypingStart(edit.position);
            window.GBCollab.sendEdit({ position: edit.position, content: edit.content, length: edit.content.length, removeLength: edit.removeLength });
            nextLength = preEditLength + edit.content.length - edit.removeLength;
          }
        }
      }
    }
    if (nextLength === null) docsMarkTextLengthStale(article);
    else docsNoteTextLength(article, nextLength);
    pendingEdit = null;
  });
  article.addEventListener("blur", function () {
    flushDocSave(article.dataset.docId);
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      window.GBCollab.sendTypingStop();
    }
  });
  article.addEventListener("keyup", function () {
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      var offs = getSelectionCharacterOffsets(article);
      if (offs.start !== offs.end) window.GBCollab.sendSelection(offs.start, offs.end);
    }
  });
  article.addEventListener("click", function () {
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      var clickOffsets = getSelectionCharacterOffsets(article);
      if (clickOffsets.start !== clickOffsets.end) window.GBCollab.sendSelection(clickOffsets.start, clickOffsets.end);
      else window.GBCollab.sendCursor(clickOffsets.start || getCaretCharacterOffsetWithin(article));
    }
  });
  updatePageCount();
}
function docsApplyRangeOffsets(article, start, end, backward) {
  var doc = (article && article.ownerDocument) || document;
  var sel = null;
  try { sel = window.getSelection ? window.getSelection() : null; } catch (e) { sel = null; }
  if (!sel || typeof doc.createRange !== "function") return false;
  var a = docsPointAt(article, Math.min(start, end));
  var b = docsPointAt(article, Math.max(start, end));
  var range = doc.createRange();
  try { range.setStart(a.node, a.offset); range.setEnd(b.node, b.offset); } catch (e2) { return false; }
  try {
    if (sel.removeAllRanges) sel.removeAllRanges();
    if (backward && sel.setBaseAndExtent) sel.setBaseAndExtent(b.node, b.offset, a.node, a.offset);
    else if (backward && sel.extend) {
      var ar = doc.createRange();
      ar.setStart(b.node, b.offset); ar.collapse(true); sel.addRange(ar); sel.extend(a.node, a.offset);
    } else if (sel.addRange) sel.addRange(range);
    else return false;
    return true;
  } catch (e3) { return false; }
}
function docsSnapshotSelection(article) {
  if (!article) return null;
  var offs = docsSelectionOffsets(article);
  if (!offs) return null;
  var snap = { start: offs.start, end: offs.end, backward: !!offs.backward, collapsed: offs.start === offs.end };
  try {
    if (article.__docsVirtualCtrl && article.__docsVirtualCtrl.captureSelection) {
      var virtual = article.__docsVirtualCtrl.captureSelection();
      if (virtual) snap.virtual = virtual;
    }
  } catch (e) { /* DOM snapshot still applies */ }
  return snap;
}
function docsRestoreSelection(article, snap, focus) {
  if (!article || !snap) return false;
  var ok = false;
  try {
    if (snap.virtual && article.__docsVirtualCtrl && article.__docsVirtualCtrl.restoreSelection) {
      ok = !!article.__docsVirtualCtrl.restoreSelection(snap.virtual);
    }
    if (!ok && typeof snap.start === "number" && typeof snap.end === "number") {
      ok = docsApplyRangeOffsets(article, snap.start, snap.end, !!snap.backward);
    }
    if (focus && typeof article.focus === "function") article.focus();
  } catch (e) { return false; }
  return ok;
}
function docsProgressiveSelectAll(article, event) {
  var offs = docsSelectionOffsets(article);
  if (!offs) return false;
  var state = article.__docsSelectLadder;
  var cont = state && state.article === article && state.stage >= 1 &&
    Math.abs(state.start - offs.start) < 1 && Math.abs(state.end - offs.end) < 1;
  var stage = cont ? (state.stage >= 4 ? 4 : state.stage + 1) : 1;
  var ref = cont && typeof state.ref === "number" ? state.ref : offs.focus;
  var span = stage === 4 ? { start: 0, end: (article.textContent || "").length } :
    docsLadderStageRange(article, stage, ref);
  var backward = cont && state.backward ? true : (stage === 1 ? !!offs.backward : false);
  docsApplyRangeOffsets(article, span.start, span.end, backward);
  article.__docsSelectLadder = {
    article: article, stage: stage, start: span.start, end: span.end, ref: ref, backward: backward
  };
  if (event) {
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
  }
  return true;
}
function docsSelectWordAtSelection(article, event) {
  if (!event || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return false;
  if (docsSelectionProtected(article, event.target)) return false;
  var offs = docsSelectionOffsets(article);
  var span = docsWordSpan(article, offs ? offs.focus : 0);
  docsApplyRangeOffsets(article, span.start, span.end, false);
  article.__docsSelectLadder = null;
  if (event.preventDefault) event.preventDefault();
  return true;
}
function docsSelectBlockAtSelection(article, event) {
  if (!event || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return false;
  if (docsSelectionProtected(article, event.target)) return false;
  var offs = docsSelectionOffsets(article);
  var span = docsBlockSpan(article, offs ? offs.focus : 0);
  docsApplyRangeOffsets(article, span.start, span.end, false);
  article.__docsSelectLadder = null;
  if (event.preventDefault) event.preventDefault();
  return true;
}
function docsAttachSelection(article) {
  if (!article || article.__docsSelectionBound) return;
  article.__docsSelectionBound = true;
  article.addEventListener("mousedown", function (event) {
    article.__docsSelectLadder = null;
    if (event && event.detail >= 3) docsSelectBlockAtSelection(article, event);
  });
  article.addEventListener("keydown", function (event) {
    if (!event || article.__docsVirtualCtrl) return;
    var mod = event.ctrlKey || event.metaKey;
    var key = String(event.key || "").toLowerCase();
    if (mod && !event.altKey && !event.shiftKey && (key === "a" || event.code === "KeyA")) {
      if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { editor: true })) return;
      if (docsProgressiveSelectAll(article, event)) return;
    }
    article.__docsSelectLadder = null;
  });
  article.addEventListener("dblclick", function (event) { docsSelectWordAtSelection(article, event); });
  article.addEventListener("click", function (event) {
    if (!event || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.detail === 2) docsSelectWordAtSelection(article, event);
    else if (event.detail >= 3) docsSelectBlockAtSelection(article, event);
  });
}
window.DocsSelection = {
  attach: docsAttachSelection, offsets: docsSelectionOffsets, snapshot: docsSnapshotSelection,
  restore: docsRestoreSelection, remember: docsRememberSelection, saved: docsSavedSelection,
  wordBounds: docsWordBounds, wordSpan: docsWordSpan, blockSpan: docsBlockSpan,
  pageSpan: docsPageSpanExact, stageRange: docsLadderStageRange,
  selectRange: function (article, start, end, backward) { return docsApplyRangeOffsets(article, start, end, !!backward); },
  progressiveSelectAll: docsProgressiveSelectAll,
  selectWordAtSelection: docsSelectWordAtSelection,
  selectBlockAtSelection: docsSelectBlockAtSelection
};
window.docsSelection = window.DocsSelection;
