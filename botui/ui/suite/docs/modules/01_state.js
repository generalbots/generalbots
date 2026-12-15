"use strict";

var SIDEBAR_TAB_KEY = "docs_sidebar_tab";
var SAVE_DEBOUNCE_MS = 1500;
// #3725 — reading scrollHeight/getBoundingClientRect forces layout. Coalesce a
// typing burst into one measurement after the keys settle, never per keystroke.
var DOCS_MEASURE_DEBOUNCE_MS = 140;
var TITLE_BG = "var(--id-paper)";
var TITLE_COLOR = "var(--id-ink)";
var TITLE_BORDER = "var(--id-line)";
var SAVE_OK_COLOR = "var(--id-muted)";
var SAVE_ERR_COLOR = "var(--id-danger-text)";

function getCaretCharacterOffsetWithin(element) {
  var caretOffset = 0;
  var doc = element.ownerDocument || element.document;
  var win = doc.defaultView || doc.parentWindow;
  if (win && win.getSelection) {
    var sel = win.getSelection();
    if (sel.rangeCount > 0) {
      var range = sel.getRangeAt(0);
      var preCaretRange = range.cloneRange();
      preCaretRange.selectNodeContents(element);
      preCaretRange.setEnd(range.startContainer, range.startOffset);
      caretOffset = preCaretRange.toString().length;
    }
  }
  return caretOffset;
}

function getPlainTextLength(root) {
  return (root.textContent || "").length;
}

function getSelectionCharacterOffsets(element, target) {
  var doc = element.ownerDocument || document;
  var win = doc.defaultView || doc.parentWindow;
  var range = null;
  var pre = null;
  if (target && element.contains(target.startContainer) && element.contains(target.endContainer)) {
    range = target;
    pre = doc.createRange();
  } else if (win && win.getSelection) {
    var sel = win.getSelection();
    if (sel && sel.rangeCount > 0) {
      range = sel.getRangeAt(0);
      pre = range.cloneRange();
    }
  }
  if (!pre) return { start: 0, end: 0 };
  pre.selectNodeContents(element);
  pre.setEnd(range.startContainer, range.startOffset);
  var start = pre.toString().length;
  pre.setEnd(range.endContainer, range.endOffset);
  return { start: start, end: pre.toString().length };
}

function applyDeltaEdit(article, position, content, removeLength) {
  var doc = article.ownerDocument || article.document;
  if (!doc) return;
  var remove = Math.max(0, removeLength || 0);
  var insert = content == null ? "" : String(content);
  var walker = doc.createTreeWalker(article, NodeFilter.SHOW_TEXT, null);
  var range = doc.createRange();
  var remaining = position;
  var startNode = null;
  var startOffset = 0;
  while (walker.nextNode()) {
    var node = walker.currentNode;
    var len = node.textContent.length;
    if (remaining <= len) {
      startNode = node;
      startOffset = remaining;
      break;
    }
    remaining -= len;
  }
  if (!startNode) {
    startNode = article;
    startOffset = article.childNodes.length;
  }
  range.setStart(startNode, startOffset);
  var endNode = startNode;
  var endOffset = startOffset;
  var toRemove = remove;
  if (toRemove > 0) {
    var walker2 = doc.createTreeWalker(article, NodeFilter.SHOW_TEXT, null);
    var collected = 0;
    var lastNode = null;
    var lastOffset = 0;
    while (walker2.nextNode()) {
      var node2 = walker2.currentNode;
      var len2 = node2.textContent.length;
      if (collected + len2 > position) {
        lastNode = node2;
        lastOffset = position - collected;
        collected = position + (len2 - lastOffset);
        break;
      }
      collected += len2;
      lastNode = node2;
      lastOffset = len2;
    }
    var remainingRemove = toRemove;
    var cursor = lastNode;
    var cursorOffset = lastOffset || 0;
    while (remainingRemove > 0 && cursor) {
      var len3 = (cursor.textContent || "").length;
      var take = Math.min(len3 - cursorOffset, remainingRemove);
      if (take < len3 - cursorOffset) {
        cursor = cursor.splitText(cursorOffset + take);
        cursorOffset = 0;
      } else {
        var next = walker2.nextNode();
        cursor.deleteData(cursorOffset, len3 - cursorOffset);
        cursor = next;
        cursorOffset = 0;
      }
      remainingRemove -= take;
    }
    endNode = cursor || lastNode;
    endOffset = cursorOffset;
  }
  range.setEnd(endNode, endOffset);
  var frag = doc.createDocumentFragment();
  if (insert.length > 0) {
    frag.appendChild(doc.createTextNode(insert));
  }
  range.deleteContents();
  if (insert.length > 0) range.insertNode(frag);
  // #3724 — an applied delta mutates the article outside the input path, so the
  // cached plain-text length must move with it before the next paste derives
  // its pre-edit offsets.
  if (typeof docsNoteTextLength === "function") docsNoteTextLength(article, article.textContent.length);
}

function setCaretPosition(element, offset) {
  var doc = element.ownerDocument || element.document;
  var win = doc.defaultView || doc.parentWindow;
  if (win && win.getSelection) {
    var sel = win.getSelection();
    var range = doc.createRange();
    var currentOffset = 0;
    var nodeToSelect = null;
    var offsetWithinNode = 0;
    function traverse(node) {
      if (nodeToSelect) return;
      if (node.nodeType === 3) {
        var length = node.textContent.length;
        if (currentOffset + length >= offset) {
          nodeToSelect = node;
          offsetWithinNode = offset - currentOffset;
        } else {
          currentOffset += length;
        }
      } else {
        for (var i = 0; i < node.childNodes.length; i++) {
          traverse(node.childNodes[i]);
        }
      }
    }
    traverse(element);
    if (nodeToSelect) {
      range.setStart(nodeToSelect, offsetWithinNode);
      range.collapse(true);
      sel.removeAllRanges();
      sel.addRange(range);
    }
  }
}

function docsMintDocId() {
  if (typeof crypto !== "undefined" && crypto && typeof crypto.randomUUID === "function") {
    try { return crypto.randomUUID(); } catch (e) { window.gbLogError ? gbLogError(e, "docsMintDocId") : console.error("docsMintDocId", e); }
  }
  return "doc-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
}

function docsMarkBlankDocUnsaved(article) {
  if (!article || !article.dataset) return;
  article.dataset.docsUnsaved = "1";
}
function docsIsBlankDocUnsaved(article) {
  return !!(article && article.dataset && article.dataset.docsUnsaved === "1");
}
function docsClearBlankDocUnsaved(article) {
  if (!docsIsBlankDocUnsaved(article)) return false;
  delete article.dataset.docsUnsaved;
  return true;
}

function docsEnsureArticleDocId(article) {
  if (!article || !article.dataset) return "";
  var id = article.dataset.docId || "";
  if (!id || id === "current") {
    id = docsMintDocId();
    article.dataset.docId = id;
    docsMarkBlankDocUnsaved(article);
  }
  return id;
}

function $(s, r) { return (r || document).querySelector(s); }
function $$(s, r) { return Array.from((r || document).querySelectorAll(s)); }
