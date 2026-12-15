"use strict";

// #3865 — Enter and Shift+Enter are structural edits: the plain text can stay
// exactly the same ("ABCD" split into two blocks is still "ABCD"), so the
// text-length delta in 03_editor.js returned null and the peer kept one
// continuous paragraph. The author now emits a distinct `format: "paragraph"`
// or `format: "lineBreak"` event carrying the block(s) the key produced.
//
// Only the affected block(s) travel, never the whole document, so concurrent
// edits elsewhere survive. The snapshot keeps every attribute and every child
// node, which preserves inline marks, list nesting and inline comments.
// Applying the same event twice compares the peer's current block with the
// carried snapshot and is therefore a no-op.

var DOCS_STRUCTURE_BLOCK_TAGS = {
  P: true, H1: true, H2: true, H3: true, H4: true, H5: true, H6: true,
  LI: true, BLOCKQUOTE: true, PRE: true, DIV: true, TD: true, TH: true,
  FIGCAPTION: true, DT: true, DD: true
};

function docsStructureTextNodes(root) {
  var out = [];
  (function walk(node) {
    var children = node && node.childNodes ? node.childNodes : [];
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (child.nodeType === 3) out.push(child);
      else if (child.nodeType === 1) walk(child);
    }
  })(root);
  return out;
}

function docsStructureBlockOf(node, root) {
  var el = node && node.nodeType === 3 ? node.parentNode : node;
  while (el && el !== root) {
    if (el.nodeType === 1 && DOCS_STRUCTURE_BLOCK_TAGS[String(el.tagName || "").toUpperCase()]) {
      return el;
    }
    el = el.parentNode;
  }
  return null;
}

// `strict` selects the character at `offset`; otherwise a boundary offset
// belongs to the block that ends there. The two lookups disambiguate the two
// halves of a paragraph split at the same flat text offset.
function docsStructureBlockFor(root, offset, strict) {
  if (!root) return null;
  var nodes = docsStructureTextNodes(root);
  var seen = 0;
  var point = Math.max(0, offset | 0);
  for (var i = 0; i < nodes.length; i += 1) {
    var length = String(nodes[i].nodeValue || "").length;
    var inside = strict
      ? point < seen + length
      : (point < seen + length || (point === seen + length && length > 0));
    if (inside) return docsStructureBlockOf(nodes[i], root);
    seen += length;
  }
  return null;
}

function docsStructureSnapshot(el) {
  if (!el || el.nodeType !== 1) return null;
  var attrs = {};
  var source = el.attributes || {};
  Object.keys(source).forEach(function (name) {
    attrs[name] = String(source[name]);
  });
  return {
    tag: String(el.tagName || "").toLowerCase(),
    attrs: attrs,
    html: el.innerHTML || ""
  };
}

function docsStructureMatches(el, snapshot) {
  if (!el || el.nodeType !== 1 || !snapshot) return false;
  if (String(el.tagName || "").toLowerCase() !== snapshot.tag) return false;
  if ((el.innerHTML || "") !== (snapshot.html || "")) return false;
  var expected = snapshot.attrs || {};
  var actual = el.attributes || {};
  var expectedNames = Object.keys(expected);
  var actualNames = Object.keys(actual);
  if (expectedNames.length !== actualNames.length) return false;
  for (var i = 0; i < expectedNames.length; i += 1) {
    var name = expectedNames[i];
    if (String(actual[name] == null ? "" : actual[name]) !== expected[name]) return false;
  }
  return true;
}

function docsStructureBuild(ownerDocument, snapshot) {
  if (!ownerDocument || !snapshot || !snapshot.tag) return null;
  var el = ownerDocument.createElement(snapshot.tag);
  if (!el) return null;
  var attrs = snapshot.attrs || {};
  Object.keys(attrs).forEach(function (name) {
    try {
      el.setAttribute(name, attrs[name]);
    } catch (error) {
      window.gbLogError ? gbLogError(error, "docsStructureBuild") : console.error("docsStructureBuild", error);
    }
  });
  el.innerHTML = snapshot.html || "";
  return el;
}

function docsStructureReplace(oldEl, newEl) {
  if (!oldEl || !newEl || !oldEl.parentNode) return false;
  var parent = oldEl.parentNode;
  parent.insertBefore(newEl, oldEl);
  parent.removeChild(oldEl);
  return true;
}

// Author side: turn the structural input types into one event. Returns null
// for ordinary text edits and for a structural key that produced no block
// change, so the text-delta path keeps owning everything else.
function docsCollabStructurePayload(article, pendingEdit) {
  if (!article || !pendingEdit) return null;
  var inputType = pendingEdit.inputType || "";
  var format = inputType === "insertParagraph"
    ? "paragraph"
    : (inputType === "insertLineBreak" ? "lineBreak" : "");
  if (!format) return null;
  var text = article.textContent || "";
  var position = typeof pendingEdit.selectionStart === "number"
    ? pendingEdit.selectionStart
    : (typeof pendingEdit.selectionEnd === "number" ? pendingEdit.selectionEnd : 0);
  position = Math.max(0, Math.min(position, text.length));
  if (format === "lineBreak") {
    var block = docsStructureBlockFor(article, Math.min(position, Math.max(0, text.length - 1)), false);
    if (!block) return null;
    return {
      position: position,
      content: JSON.stringify({ block: docsStructureSnapshot(block) }),
      length: 0,
      removeLength: 0,
      format: format
    };
  }
  var second = position < text.length ? docsStructureBlockFor(article, position, true) : null;
  var first = position > 0 ? docsStructureBlockFor(article, position - 1, false) : null;
  if (!first && second) first = second.previousElementSibling;
  if (!second && first) second = first.nextElementSibling;
  if (!first || !second || first === second) return null;
  return {
    position: position,
    content: JSON.stringify({
      first: docsStructureSnapshot(first),
      second: docsStructureSnapshot(second)
    }),
    length: 0,
    removeLength: 0,
    format: format
  };
}

// Peer side: apply the block(s) the author captured. The position points into
// the peer's pre-edit text, so locate the same block there, install the exact
// snapshot(s) and prove idempotence by comparing the current DOM first.
function docsApplyStructureEdit(article, msg) {
  if (!article || !msg || typeof msg.content !== "string") return false;
  var payload = null;
  try {
    payload = JSON.parse(msg.content);
  } catch (error) {
    payload = null;
  }
  if (!payload) return false;
  var text = article.textContent || "";
  var position = Math.max(0, msg.position | 0);
  var ownerDocument = article.ownerDocument || document;
  if (msg.format === "lineBreak") {
    var block = docsStructureBlockFor(article, Math.min(position, Math.max(0, text.length - 1)), false);
    if (!block) return false;
    if (docsStructureMatches(block, payload.block)) return true;
    var freshBlock = docsStructureBuild(ownerDocument, payload.block);
    if (!freshBlock) return false;
    docsStructureReplace(block, freshBlock);
    return true;
  }
  if (msg.format !== "paragraph") return false;
  var target = docsStructureBlockFor(article, Math.min(position, Math.max(0, text.length - 1)), false);
  if (!target) return false;
  var next = target.nextElementSibling;
  var prev = target.previousElementSibling;
  if (docsStructureMatches(target, payload.first) &&
      (!payload.second || docsStructureMatches(next, payload.second))) return true;
  if (payload.second && docsStructureMatches(target, payload.second) &&
      docsStructureMatches(prev, payload.first)) return true;
  var firstEl = docsStructureBuild(ownerDocument, payload.first);
  var secondEl = payload.second ? docsStructureBuild(ownerDocument, payload.second) : null;
  if (!firstEl || (payload.second && !secondEl)) return false;
  if (payload.second && docsStructureMatches(target, payload.second)) {
    // A split at the start of the block leaves the peer on the second half.
    if (prev) {
      docsStructureReplace(prev, firstEl);
    } else if (target.parentNode) {
      target.parentNode.insertBefore(firstEl, target);
    }
    docsStructureReplace(target, secondEl);
    return true;
  }
  docsStructureReplace(target, firstEl);
  if (secondEl && firstEl.parentNode) {
    firstEl.parentNode.insertBefore(secondEl, firstEl.nextSibling);
  }
  return true;
}

window.docsCollabStructurePayload = docsCollabStructurePayload;
window.docsApplyStructureEdit = docsApplyStructureEdit;
