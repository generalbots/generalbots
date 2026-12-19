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

/* Selection helpers: double-click word, triple-click block and the
 * Ctrl/Cmd+A ladder word -> paragraph -> page/block -> document. */
function docsTextNodesIn(root) {
  var out = [];
  function walk(node) {
    if (node.nodeType === 3) { out.push(node); return; }
    var kids = node.childNodes || [];
    for (var i = 0; i < kids.length; i += 1) walk(kids[i]);
  }
  if (root) walk(root);
  return out;
}

function docsPointOffset(root, node, offset) {
  var total = 0;
  var found = false;
  function walk(n) {
    if (found) return;
    if (n === node && n.nodeType === 3) {
      total += Math.max(0, Math.min(Number(offset) || 0, String(n.nodeValue || "").length));
      found = true;
      return;
    }
    if (n.nodeType === 3) { total += String(n.nodeValue || "").length; return; }
    var kids = n.childNodes || [];
    for (var i = 0; i < kids.length; i += 1) {
      if (n === node && i === (Number(offset) || 0)) { found = true; return; }
      walk(kids[i]);
      if (found) return;
    }
    if (n === node) found = true;
  }
  walk(root);
  return total;
}

function docsPointAt(root, offset) {
  var target = Math.max(0, Number(offset) || 0);
  var seen = 0;
  var nodes = docsTextNodesIn(root);
  for (var i = 0; i < nodes.length; i += 1) {
    var len = String(nodes[i].nodeValue || "").length;
    if (target <= seen + len) return { node: nodes[i], offset: target - seen };
    seen += len;
  }
  if (nodes.length) {
    var last = nodes[nodes.length - 1];
    return { node: last, offset: String(last.nodeValue || "").length };
  }
  return { node: root, offset: root.childNodes ? root.childNodes.length : 0 };
}

function docsRangeOffsets(article, range) {
  if (range && range.startContainer && range.endContainer) {
    return {
      start: docsPointOffset(article, range.startContainer, range.startOffset),
      end: docsPointOffset(article, range.endContainer, range.endOffset)
    };
  }
  if (typeof getSelectionCharacterOffsets === "function") {
    try { return getSelectionCharacterOffsets(article, range); } catch (e) { /* fallback */ }
  }
  return { start: 0, end: 0 };
}

function docsSelectionOffsets(article) {
  var sel = null;
  try { sel = window.getSelection ? window.getSelection() : null; } catch (e) { sel = null; }
  if (!sel || !sel.rangeCount) return null;
  var range = null;
  try { range = sel.getRangeAt(0); } catch (e2) { return null; }
  if (!range) return null;
  function inside(node) {
    if (!node) return false;
    if (article.contains) return article.contains(node);
    for (var n = node; n; n = n.parentNode) if (n === article) return true;
    return false;
  }
  if (!inside(range.startContainer) || !inside(range.endContainer)) return null;
  var start = docsPointOffset(article, range.startContainer, range.startOffset);
  var end = docsPointOffset(article, range.endContainer, range.endOffset);
  var focus = end;
  var backward = false;
  if (sel.focusNode && inside(sel.focusNode)) focus = docsPointOffset(article, sel.focusNode, sel.focusOffset || 0);
  if (sel.anchorNode && inside(sel.anchorNode)) {
    backward = docsPointOffset(article, sel.anchorNode, sel.anchorOffset || 0) > focus;
  }
  return { start: Math.min(start, end), end: Math.max(start, end), focus: focus, backward: backward };
}

function docsBlockOf(article, node) {
  var el = node && node.nodeType === 1 ? node : (node ? node.parentNode : null);
  while (el && el !== article) {
    if (el.getAttribute && el.getAttribute("data-vblock") != null) return el;
    if (/^(P|H1|H2|H3|H4|H5|H6|BLOCKQUOTE|PRE|LI|TD|TH|FIGCAPTION|DT|DD)$/.test(el.tagName || "")) return el;
    el = el.parentNode;
  }
  return null;
}

function docsSpanOfNode(article, node) {
  if (!node) return { start: 0, end: (article.textContent || "").length };
  var start = docsPointOffset(article, node, 0);
  return { start: start, end: start + String(node.textContent || "").length };
}

function docsBlockSpan(article, offset) {
  var point = docsPointAt(article, offset);
  var block = docsBlockOf(article, point.node);
  if (block) return docsSpanOfNode(article, block);
  var kids = article.children || [];
  for (var i = 0; i < kids.length; i += 1) {
    var span = docsSpanOfNode(article, kids[i]);
    if (offset <= span.end) return span;
  }
  return { start: 0, end: (article.textContent || "").length };
}

function docsWordBounds(text, offset) {
  var value = String(text || "");
  var n = value.length;
  var pos = Math.max(0, Math.min(Number(offset) || 0, n));
  function isWordChar(ch) {
    return !!ch && /[\w\u00C0-\u024F\u0370-\u03FF\u0400-\u04FF\u0590-\u05FF\u0600-\u06FF\u0900-\u097F\u3040-\u30FF\u4E00-\u9FFF]/.test(ch);
  }
  function isWordAt(i) {
    var ch = value.charAt(i);
    if (isWordChar(ch)) return true;
    return (ch === "'" || ch === "\u2019" || ch === "-") && i > 0 && i < n - 1 &&
      isWordChar(value.charAt(i - 1)) && isWordChar(value.charAt(i + 1));
  }
  var start = pos;
  var end = pos;
  function grow(from) {
    start = from; end = from;
    while (start > 0 && isWordAt(start - 1)) start -= 1;
    while (end < n && isWordAt(end)) end += 1;
  }
  if (pos > 0 && isWordAt(pos - 1)) grow(pos);
  else if (pos < n && isWordAt(pos)) grow(pos);
  else {
    var scan = pos;
    while (scan < n && /\s/.test(value.charAt(scan))) scan += 1;
    if (scan < n) {
      if (isWordAt(scan)) grow(scan);
      else {
        start = scan; end = scan;
        while (start > 0 && !/\s/.test(value.charAt(start - 1)) && !isWordAt(start - 1)) start -= 1;
        while (end < n && !/\s/.test(value.charAt(end)) && !isWordAt(end)) end += 1;
      }
    } else {
      var back = pos - 1;
      while (back >= 0 && /\s/.test(value.charAt(back))) back -= 1;
      if (back >= 0) {
        if (isWordAt(back)) grow(back);
        else {
          start = back; end = back + 1;
          while (start > 0 && !/\s/.test(value.charAt(start - 1)) && !isWordAt(start - 1)) start -= 1;
        }
      }
    }
  }
  if (start === end && start < n) end = Math.min(n, start + 1);
  return { start: start, end: end };
}

function docsWordSpan(article, offset) {
  var span = docsBlockSpan(article, offset);
  var point = docsPointAt(article, offset);
  var block = docsBlockOf(article, point.node);
  if (!block) return docsWordBounds(article.textContent || "", offset);
  var blockStart = docsPointOffset(article, block, 0);
  var bounds = docsWordBounds(block.textContent || "", offset - blockStart);
  return { start: blockStart + bounds.start, end: blockStart + bounds.end };
}

function docsIsPageBreakNode(node) {
  if (!node || node.nodeType !== 1) return false;
  var cls = " " + String(node.className || "") + " ";
  if (cls.indexOf(" docs-page-break ") >= 0 || cls.indexOf(" gb-doc-page-break ") >= 0) return true;
  if (node.getAttribute) {
    var flag = node.getAttribute("data-page-break");
    if (flag === "true" || flag === "1") return true;
    if (node.hasAttribute && node.hasAttribute("data-gb-page-break")) return true;
  }
  return false;
}

function docsTopChildOf(article, block) {
  var node = block;
  while (node && node.parentNode && node.parentNode !== article) node = node.parentNode;
  return node && node.parentNode === article ? node : null;
}

function docsPageSpanExact(article, offset) {
  var point = docsPointAt(article, offset);
  var block = docsBlockOf(article, point.node) || (article.children && article.children[0]);
  var target = docsTopChildOf(article, block);
  var siblings = Array.prototype.slice.call(article.children || []);
  if (!target) return docsBlockSpan(article, offset);
  var hasBreak = false;
  for (var b = 0; b < siblings.length; b += 1) {
    if (docsIsPageBreakNode(siblings[b])) { hasBreak = true; break; }
  }
  if (!hasBreak) return docsSpanOfNode(article, target);
  var index = siblings.indexOf(target);
  var first = index;
  var last = index;
  while (first > 0 && !docsIsPageBreakNode(siblings[first - 1])) first -= 1;
  while (last < siblings.length - 1 && !docsIsPageBreakNode(siblings[last + 1])) last += 1;
  var start = docsPointOffset(article, siblings[first], 0);
  var endNode = siblings[last];
  var end = docsPointOffset(article, endNode, endNode.childNodes ? endNode.childNodes.length : 0);
  return { start: start, end: end };
}
function docsLadderStageRange(article, stage, refOffset) {
  if (stage <= 1) return docsWordSpan(article, refOffset);
  if (stage === 2) return docsBlockSpan(article, refOffset);
  if (stage === 3) return docsPageSpanExact(article, refOffset);
  return { start: 0, end: (article.textContent || "").length };
}
function docsRememberSelection(article) {
  if (!article) return null;
  var snap = docsSnapshotSelection(article);
  if (snap) article.__docsLastSelection = snap;
  return snap;
}
function docsSavedSelection(article) {
  if (!article) return null;
  var live = docsSnapshotSelection(article);
  var remembered = article.__docsLastSelection || null;
  if (!live && remembered && (remembered.start !== remembered.end || remembered.virtual)) return remembered;
  return live || remembered;
}
function docsSelectionProtected(article, target) {
  var el = target && target.nodeType === 1 ? target : (target ? target.parentNode : null);
  while (el && el !== article) {
    if (el.getAttribute && el.getAttribute("contenteditable") === "true") return false;
    if (el.className && /(^|\s)docs-eq(\s|$)/.test(String(el.className))) return true;
    if (el.getAttribute && el.getAttribute("contenteditable") === "false") return true;
    el = el.parentNode;
  }
  return false;
}
