"use strict";

// #4286 — Chromium's removeFormat clears bold/italic/underline but leaves the
// CSS vertical-align produced by the Superscript/Subscript buttons (and can
// leave equivalent <sup>/<sub> markup). Clear the vertical formatting over
// the same text range explicitly, then let docsSyncFormatState read the
// resulting effective selection instead of trusting queryCommandState alone.
(function (window) {
  var clearUndoStack = [];
  var clearRedoStack = [];
  var clearRestoring = false;
  var clearUndoHookInstalled = false;

  function docOf(node) {
    return (node && (node.ownerDocument || node.document)) || document;
  }

  function textWalker(root) {
    var doc = docOf(root);
    var what = typeof NodeFilter !== "undefined" && NodeFilter.SHOW_TEXT ? NodeFilter.SHOW_TEXT : 4;
    return doc.createTreeWalker(root, what, null);
  }

  function contains(root, node) {
    if (!root || !node) return false;
    if (root === node) return true;
    if (root.contains) return root.contains(node);
    for (var n = node; n; n = n.parentNode) if (n === root) return true;
    return false;
  }

  function protectedElement(el) {
    if (!el || el.nodeType !== 1) return false;
    if (el.getAttribute && el.getAttribute("contenteditable") === "false") return true;
    var cls = " " + String(el.className || "") + " ";
    return cls.indexOf(" docs-eq ") >= 0;
  }

  function unwrap(el) {
    var parent = el && el.parentNode;
    if (!parent) return;
    while (el.firstChild) parent.insertBefore(el.firstChild, el);
    parent.removeChild(el);
  }

  function hasAttributes(el) {
    if (!el) return false;
    if (el.attributes && typeof el.attributes.length === "number") return el.attributes.length > 0;
    if (typeof el.getAttributeNames === "function") return el.getAttributeNames().length > 0;
    return !!(el.getAttribute && (el.getAttribute("style") || el.getAttribute("class") ||
      el.getAttribute("id") || el.getAttribute("href")));
  }

  function removeVerticalStyle(el) {
    if (!el || !el.style) return;
    var style = el.style;
    var changed = false;
    try {
      var inline = style.getPropertyValue ? style.getPropertyValue("vertical-align") : "";
      if ((inline && String(inline).trim()) || String(style.verticalAlign || "").trim()) {
        if (style.removeProperty) style.removeProperty("vertical-align");
        else style.verticalAlign = "";
        changed = true;
      }
    } catch (error) {
      if (style.verticalAlign) {
        style.verticalAlign = "";
        changed = true;
      }
    }
    var attr = el.getAttribute ? el.getAttribute("style") : null;
    if (attr && /vertical-align/i.test(String(attr))) {
      var cleaned = String(attr).replace(/(?:^|;)\s*vertical-align\s*:[^;]*;?/gi, function (match) {
        return match.charAt(0) === ";" ? ";" : "";
      });
      cleaned = cleaned.replace(/^\s*;\s*/, "").replace(/;\s*;+/g, ";").replace(/;\s*$/, "").trim();
      if (cleaned) el.setAttribute("style", cleaned);
      else el.removeAttribute("style");
    } else if (attr != null && !String(attr).trim()) {
      el.removeAttribute("style");
    }
    if (changed && el.getAttribute) {
      var rest = el.getAttribute("style");
      if (rest != null && !String(rest).trim()) el.removeAttribute("style");
    }
  }

  function hasVerticalFormatting(el) {
    if (!el || el.nodeType !== 1) return false;
    var tag = String(el.tagName || "").toUpperCase();
    if (tag === "SUP" || tag === "SUB") return true;
    if (el.style && String(el.style.verticalAlign || "").trim()) return true;
    var attr = el.getAttribute ? el.getAttribute("style") : null;
    return !!(attr && /vertical-align\s*:/i.test(String(attr)));
  }

  function offsetsOf(article) {
    if (!article) return null;
    try {
      if (typeof docsSelectionOffsets === "function") {
        var offs = docsSelectionOffsets(article);
        if (offs) {
          var a = Math.min(offs.start, offs.end);
          var b = Math.max(offs.start, offs.end);
          return { start: a, end: b, backward: !!offs.backward };
        }
      }
    } catch (error) { /* fall through */ }
    try {
      if (typeof getSelectionCharacterOffsets === "function") {
        var range = getSelectionCharacterOffsets(article);
        if (range) {
          var start = Math.min(range.start, range.end);
          var end = Math.max(range.start, range.end);
          return { start: start, end: end, backward: range.start > range.end };
        }
      }
    } catch (error2) { /* no selection */ }
    return null;
  }

  function blockOf(article, node) {
    var el = node && node.nodeType === 1 ? node : (node ? node.parentNode : null);
    while (el && el !== article) {
      if (protectedElement(el)) return null;
      if (el.getAttribute && el.getAttribute("data-vblock") != null) return el;
      if (/^(P|H1|H2|H3|H4|H5|H6|BLOCKQUOTE|PRE|LI|TD|TH|FIGCAPTION|DT|DD|DIV)$/.test(String(el.tagName || "").toUpperCase())) {
        return el;
      }
      if (el.parentNode === article) return el;
      el = el.parentNode;
    }
    return article;
  }

  // Split the text node and every inline wrapper on the path to the block so a
  // selection boundary never shares an element with the unselected text. The
  // clones keep the wrapper's styles/attributes; only the selected clones are
  // cleared below, leaving adjacent runs and links untouched.
  function splitInlineAt(article, offset) {
    if (typeof docsPointAt !== "function") return false;
    var point = docsPointAt(article, offset);
    if (!point || !point.node || point.node.nodeType !== 3) return false;
    var node = point.node;
    var len = String(node.nodeValue || "").length;
    var off = Math.max(0, Math.min(Number(point.offset) || 0, len));
    var block = blockOf(article, node);
    if (!block) return false;
    var child = node;
    var beforeChild = off === 0;
    if (off > 0 && off < len) {
      child = node.splitText(off);
      beforeChild = true;
    } else if (off >= len) {
      beforeChild = false;
    }
    var parent = child.parentNode;
    while (parent && parent !== block && parent !== article) {
      var kids = Array.prototype.slice.call(parent.childNodes || []);
      var index = kids.indexOf(child);
      if (index < 0) break;
      var splitIndex = beforeChild ? index : index + 1;
      if (splitIndex <= 0) {
        child = parent;
        beforeChild = true;
      } else if (splitIndex >= kids.length) {
        child = parent;
        beforeChild = false;
      } else {
        var clone = parent.cloneNode(false);
        for (var i = splitIndex; i < kids.length; i += 1) clone.appendChild(kids[i]);
        parent.parentNode.insertBefore(clone, parent.nextSibling);
        child = clone;
        beforeChild = true;
      }
      parent = child.parentNode;
    }
    return true;
  }

  function clearTextNode(article, textNode) {
    var block = blockOf(article, textNode);
    if (!block) return false;
    var changed = false;
    var node = textNode;
    while (node && node.parentNode && node.parentNode !== block && node.parentNode !== article) {
      var parent = node.parentNode;
      if (protectedElement(parent)) break;
      var tag = String(parent.tagName || "").toUpperCase();
      if (tag === "SUP" || tag === "SUB") {
        unwrap(parent);
        changed = true;
        continue;
      }
      if (hasVerticalFormatting(parent)) {
        removeVerticalStyle(parent);
        changed = true;
        if (tag === "SPAN" && !hasAttributes(parent)) {
          unwrap(parent);
          continue;
        }
      }
      node = parent;
    }
    return changed;
  }

  function clearFormatting(article) {
    if (!article) return false;
    var offs = offsetsOf(article);
    if (!offs || offs.end <= offs.start) return false;
    var start = offs.start;
    var end = offs.end;
    var changed = false;
    if (!article.__docsVirtualCtrl) article.__docsClearSuppressInput = true;
    if (typeof document.execCommand === "function") {
      try {
        if (document.execCommand("removeFormat", false, null)) changed = true;
      } catch (error) { /* the explicit cleanup below still runs */ }
    }
    splitInlineAt(article, start);
    splitInlineAt(article, end);
    var walker = textWalker(article);
    var node;
    var total = 0;
    var targets = [];
    while ((node = walker.nextNode())) {
      var len = String(node.nodeValue || "").length;
      var nodeStart = total;
      total += len;
      if (len > 0 && nodeStart >= start && total <= end) targets.push(node);
    }
    for (var i = 0; i < targets.length; i += 1) {
      if (clearTextNode(article, targets[i])) changed = true;
    }
    return changed;
  }

  function verticalKind(article, node) {
    var el = node && node.nodeType === 1 ? node : (node ? node.parentNode : null);
    while (el && el !== article) {
      var tag = String(el.tagName || "").toUpperCase();
      if (tag === "SUP") return "super";
      if (tag === "SUB") return "sub";
      var value = "";
      try { value = String((el.style && el.style.verticalAlign) || ""); } catch (error) { value = ""; }
      if (!value && el.getAttribute) {
        var match = /vertical-align\s*:\s*([^;]+)/i.exec(String(el.getAttribute("style") || ""));
        if (match) value = match[1];
      }
      value = String(value || "").trim().toLowerCase();
      if (value === "super") return "super";
      if (value === "sub") return "sub";
      if (!value && typeof window.getComputedStyle === "function") {
        try {
          var computed = window.getComputedStyle(el);
          value = String((computed && computed.verticalAlign) || "").trim().toLowerCase();
          if (value === "super") return "super";
          if (value === "sub") return "sub";
        } catch (error2) { /* no computed style */ }
      }
      el = el.parentNode;
    }
    return "baseline";
  }

  function selectedTextNodes(article) {
    var sel = null;
    try { sel = window.getSelection ? window.getSelection() : null; } catch (error) { sel = null; }
    if (!sel || !sel.rangeCount) return [];
    var range = null;
    try { range = sel.getRangeAt(0); } catch (error2) { return []; }
    if (!range || !contains(article, range.startContainer) || !contains(article, range.endContainer)) return [];
    if (range.collapsed) {
      var startNode = range.startContainer;
      if (startNode && startNode.nodeType === 3) return [startNode];
      if (startNode && startNode.nodeType === 1) {
        var child = startNode.childNodes && startNode.childNodes[range.startOffset];
        if (child && child.nodeType === 3) return [child];
        return [startNode];
      }
      return [];
    }
    var out = [];
    var walker = textWalker(article);
    var node;
    while ((node = walker.nextNode())) {
      if (!String(node.nodeValue || "").length) continue;
      try {
        if (typeof range.intersectsNode === "function") {
          if (range.intersectsNode(node)) out.push(node);
        } else {
          out.push(node);
        }
      } catch (error3) {
        out.push(node);
      }
    }
    if (!out.length) {
      var offs = offsetsOf(article);
      if (offs && offs.end > offs.start) {
        walker = textWalker(article);
        var total = 0;
        while ((node = walker.nextNode())) {
          var len = String(node.nodeValue || "").length;
          if (len > 0 && total < offs.end && total + len > offs.start) out.push(node);
          total += len;
        }
      }
    }
    return out;
  }

  function effectiveCommandState(article, command) {
    if (command !== "superscript" && command !== "subscript") return null;
    if (!article) return false;
    var want = command === "superscript" ? "super" : "sub";
    var nodes = selectedTextNodes(article);
    if (!nodes.length) return false;
    for (var i = 0; i < nodes.length; i += 1) {
      if (verticalKind(article, nodes[i]) !== want) return false;
    }
    return true;
  }

  function snapshotFormatting(article) {
    if (!article || article.__docsVirtualCtrl) return null;
    var offs = offsetsOf(article) || { start: 0, end: 0, backward: false };
    article.__docsClearSuppressInput = true;
    return {
      article: article,
      html: article.innerHTML,
      start: offs.start,
      end: offs.end,
      backward: !!offs.backward
    };
  }

  function installUndoHook() {
    if (clearUndoHookInstalled || typeof window.gbFormat !== "function") return;
    clearUndoHookInstalled = true;
    var original = window.gbFormat;
    window.gbFormat = function (command) {
      if (command === "undo" || command === "redo") {
        var handled = applyHistory(command);
        if (handled !== null) return handled;
      }
      return original.apply(this, arguments);
    };
    if (typeof document.addEventListener === "function") {
      document.addEventListener("input", function (event) {
        if (clearRestoring) return;
        var target = event && event.target;
        var article = null;
        if (target && target.nodeType === 1) {
          if (target.tagName === "ARTICLE") article = target;
          else if (target.closest) article = target.closest("article[contenteditable]");
          else {
            for (var el = target.parentNode; el; el = el.parentNode) {
              if (el.tagName === "ARTICLE") { article = el; break; }
            }
          }
        }
        if (article && article.__docsClearSuppressInput) return;
        clearUndoStack.length = 0;
        clearRedoStack.length = 0;
      }, true);
    }
  }

  function applyHistory(command) {
    var from = command === "undo" ? clearUndoStack : clearRedoStack;
    var to = command === "undo" ? clearRedoStack : clearUndoStack;
    if (!from.length) return null;
    var entry = from[from.length - 1];
    var active = typeof getActiveArticle === "function" ? getActiveArticle() : null;
    if (!entry || !entry.article || (active && entry.article !== active) ||
        entry.article.isConnected === false) return null;
    from.pop();
    var article = entry.article;
    var html = command === "undo" ? entry.before : entry.after;
    var selection = command === "undo" ? entry.selectionBefore : entry.selectionAfter;
    clearRestoring = true;
    try {
      article.innerHTML = html;
      if (selection && typeof docsApplyRangeOffsets === "function") {
        docsApplyRangeOffsets(article, selection.start, selection.end, !!selection.backward);
      } else if (selection && typeof docsRestoreSelection === "function") {
        docsRestoreSelection(article, { start: selection.start, end: selection.end, backward: !!selection.backward }, false);
      }
      if (typeof Event === "function" && article.dispatchEvent) {
        try { article.dispatchEvent(new Event("input", { bubbles: true })); } catch (error) { /* save hook optional */ }
      }
    } finally {
      clearRestoring = false;
    }
    to.push(entry);
    if (typeof docsSyncFormatState === "function") docsSyncFormatState();
    return true;
  }

  function commitFormatting(article, before, applied) {
    if (article && article.__docsClearSuppressInput) article.__docsClearSuppressInput = false;
    if (!article || !before || article.__docsVirtualCtrl) return false;
    if (applied === false) return false;
    var afterHtml;
    try { afterHtml = article.innerHTML; } catch (error) { return false; }
    if (before.html === afterHtml) return false;
    var offs = offsetsOf(article) || { start: before.start, end: before.end, backward: before.backward };
    installUndoHook();
    clearUndoStack.push({
      article: article,
      before: before.html,
      after: afterHtml,
      selectionBefore: { start: before.start, end: before.end, backward: !!before.backward },
      selectionAfter: { start: offs.start, end: offs.end, backward: !!offs.backward }
    });
    if (clearUndoStack.length > 30) clearUndoStack.shift();
    clearRedoStack.length = 0;
    return true;
  }

  window.docsClearFormatting = clearFormatting;
  window.docsClearFormatSnapshot = snapshotFormatting;
  window.docsClearFormatCommit = commitFormatting;
  window.docsEffectiveCommandState = effectiveCommandState;
})(window);
