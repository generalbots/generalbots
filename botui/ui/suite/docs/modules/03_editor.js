"use strict";

function getActiveArticle() {
  return document.querySelector("article[contenteditable]");
}

function docsEscapeHtml(s) {
  return String(s == null ? "" : s)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function docsRenderInline(text) {
  var out = docsEscapeHtml(text);
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>");
  out = out.replace(/`([^`]+)`/g, "<code>$1</code>");
  return out;
}

function docsRenderBlocks(text) {
  var html = [];
  var listTag = "";
  function closeList() {
    if (listTag) {
      html.push("</" + listTag + ">");
      listTag = "";
    }
  }
  String(text == null ? "" : text)
    .split(/\r?\n/)
    .forEach(function (line) {
      var t = line.replace(/\s+$/, "");
      var heading = /^(#{1,6})\s+(.*)$/.exec(t);
      if (heading) {
        closeList();
        var level = heading[1].length;
        html.push("<h" + level + ">" + docsRenderInline(heading[2]) + "</h" + level + ">");
        return;
      }
      var bullet = /^\s*[-*]\s+(.*)$/.exec(t);
      if (bullet) {
        if (listTag !== "ul") { closeList(); listTag = "ul"; html.push("<ul>"); }
        html.push("<li>" + docsRenderInline(bullet[1]) + "</li>");
        return;
      }
      var numbered = /^\s*\d+[.)]\s+(.*)$/.exec(t);
      if (numbered) {
        if (listTag !== "ol") { closeList(); listTag = "ol"; html.push("<ol>"); }
        html.push("<li>" + docsRenderInline(numbered[1]) + "</li>");
        return;
      }
      if (!t.trim()) {
        closeList();
        return;
      }
      closeList();
      html.push("<p>" + docsRenderInline(t) + "</p>");
    });
  closeList();
  return html.join("");
}

function ensureDocArticle() {
  var host = document.getElementById("docs-content");
  if (!host) return null;
  var article = host.querySelector("article[contenteditable]");
  if (!article) {
    article = document.createElement("article");
    article.className = "docs-doc-view";
    article.id = "doc-content";
    article.setAttribute("contenteditable", "true");
    host.appendChild(article);
    if (typeof attachEditorHandlers === "function") attachEditorHandlers(host);
  }
  article.setAttribute("data-gb-field", "body");
  article.setAttribute("data-gb-field-alias", "document body");
  if (!article.getAttribute("aria-label")) article.setAttribute("aria-label", (typeof window.gbT === "function" ? window.gbT("docs-article-aria-label", "document body") : "document body"));
  if (typeof docsEnsureArticleDocId === "function") {
    docsEnsureArticleDocId(article);
  } else if (article.dataset && (!article.dataset.docId || article.dataset.docId === "current")) {
    article.dataset.docId = typeof crypto !== "undefined" && crypto && crypto.randomUUID
      ? crypto.randomUUID()
      : "doc-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }
  if (!article.__gbFill) {
    article.__gbFill = function (value) {
      article.innerHTML = docsRenderBlocks(value);
      var titleEl = document.getElementById("docTitle");
      var heading = /^\s*#\s+(.+)$/m.exec(String(value || ""));
      if (titleEl && heading && /^untitled/i.test(titleEl.value || "")) {
        titleEl.value = heading[1].trim();
      }
      article.dispatchEvent(new Event("input", { bubbles: true }));
      if (typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
      if (typeof updatePageCount === "function") updatePageCount();
    };
  }
  return article;
}

window.GBDocsEnsureArticle = ensureDocArticle;
window.GBDocsRenderBlocks = docsRenderBlocks;

function updatePageCount() {
  var el = document.getElementById("pageCount");
  if (!el) return;
  var article = getActiveArticle();
  if (!article) {
    el.textContent = docsT("docs-page-count", "1 page", { count: 1 });
    return;
  }
  var h = article.scrollHeight;
  var pageH = parseInt(article.dataset.pageH, 10) || 1123;
  var count = Math.max(1, Math.ceil(h / pageH));
  el.textContent = docsT(
    "docs-page-count",
    count + " page" + (count !== 1 ? "s" : ""),
    { count: count },
  );
}

// #3725 — one coalesced measurement per typing burst. The input handler only
// schedules; the timer, and then an idle slot when the browser has one, performs
// the scrollHeight/getBoundingClientRect reads. Reads never move the caret.
var docsMeasureTimer = null;
function docsMeasureNow() {
  docsMeasureTimer = null;
  var article = getActiveArticle();
  if (!article) return;
  updatePageCount();
  if (typeof window.docsMeasurePageLayout === "function") {
    window.docsMeasurePageLayout(article);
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

function docsCollabEditPayload(article, pendingEdit, lastTextLength) {
  var text = article.textContent || "";
  var newLength = text.length;
  var edit = pendingEdit || {};
  var oldLength = typeof edit.textLength === "number" ? edit.textLength : lastTextLength;
  var start = typeof edit.selectionStart === "number" ? edit.selectionStart : null;
  var end = typeof edit.selectionEnd === "number" ? edit.selectionEnd : null;
  var inputType = edit.inputType || "";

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

  // Programmatic fills, undo/redo and browsers without "beforeinput" have no
  // pre-edit selection; keep the previous post-caret delta fallback.
  var pos = getCaretCharacterOffsetWithin(article);
  var delta = newLength - oldLength;
  if (delta > 0) {
    var fallback = text.substring(pos, pos + delta);
    return fallback.length > 0 ? { position: pos, content: fallback, removeLength: 0 } : null;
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
  article.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "s") return;
    event.preventDefault();
    scheduleSave(article.dataset.docId, article.innerHTML);
    flushDocSave(article.dataset.docId);
  });
  var lastTextLength = getPlainTextLength(article);
  var pendingEdit = null;
  article.addEventListener("beforeinput", function (e) {
    // #3724 — the mutation has not happened yet, so this is the only place
    // where the real pre-edit selection is still readable. The old code read
    // the caret during "input" (after the browser moved it) and sliced forward,
    // which turned "paste XY at 3" into "insert de at 5" for peers.
    var selection = getSelectionCharacterOffsets(article);
    pendingEdit = {
      inputType: e.inputType,
      data: e.data,
      targetRanges: e.getTargetRanges ? e.getTargetRanges() : [],
      selectionStart: selection.start,
      selectionEnd: selection.end,
      textLength: getPlainTextLength(article)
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
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      if (replacement) {
        window.GBCollab.debouncedTypingStart(replacement.position);
        window.GBCollab.sendEdit({ position: replacement.position, content: replacement.content, length: replacement.content.length, removeLength: replacement.removeLength });
      } else {
        var edit = docsCollabEditPayload(article, pendingEdit, lastTextLength);
        if (edit) {
          window.GBCollab.debouncedTypingStart(edit.position);
          window.GBCollab.sendEdit({ position: edit.position, content: edit.content, length: edit.content.length, removeLength: edit.removeLength });
        }
      }
    }
    lastTextLength = getPlainTextLength(article);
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
      window.GBCollab.sendCursor(getCaretCharacterOffsetWithin(article));
    }
  });
  updatePageCount();
}
