"use strict";
/* #3709 — selection identity for the virtual editor. A caret is saved as
 * (model block, local offset) with the global offset only as a fallback: block
 * text lengths are recomputed from the mounted DOM on every remount, so a
 * global-only caret drifts whenever text above the viewport is re-serialized. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  var D = C.Dom;
  if (!M || !D) return;

  /* beforeinput/input are dispatched at the editing host (<article>) in real
   * browsers, not at the paragraph under the caret, so the edited block is
   * resolved from the target and from the live selection. */
  function blockFor(node) {
    if (!node) return null;
    if (node.closest) {
      var found = node.closest("[data-vblock]");
      if (found) return found;
    }
    var el = node.nodeType === 1 ? node : (node.parentElement || node.parentNode);
    return el && el.closest ? el.closest("[data-vblock]") : null;
  }
  D.blockFor = blockFor;

  function markBlockDirty(ctrl, index) {
    var el = ctrl && D.blockElement(ctrl.article, index);
    if (el) el.__virtualDirty = true;
    return el;
  }
  D.markBlockDirty = markBlockDirty;

  function markSelectionDirty(ctrl) {
    var selection = captureSelection(ctrl);
    if (!selection) return null;
    markBlockDirty(ctrl, selection.startBlock);
    markBlockDirty(ctrl, selection.endBlock);
    return selection;
  }
  D.markSelectionDirty = markSelectionDirty;

  function captureSelection(ctrl) {
    if (!ctrl || !ctrl.article) return null;
    var doc = ctrl.doc;
    var view = doc.defaultView || window;
    var sel = view && view.getSelection ? view.getSelection() : null;
    if (!sel || !sel.rangeCount) return null;
    var range = sel.getRangeAt(0);
    if (!range) return null;
    var article = ctrl.article;
    if (article.contains && (!article.contains(range.startContainer) ||
        !article.contains(range.endContainer))) return null;
    var anchor = D.pointFor(ctrl.model, doc, article, range.startContainer, range.startOffset);
    var focus = D.pointFor(ctrl.model, doc, article, range.endContainer, range.endOffset);
    if (!anchor || !focus) return null;
    var forward = anchor.global <= focus.global;
    var start = forward ? anchor : focus;
    var end = forward ? focus : anchor;
    return {
      anchorBlock: anchor.index, anchorLocal: anchor.local, anchorGlobal: anchor.global,
      focusBlock: focus.index, focusLocal: focus.local, focusGlobal: focus.global,
      startBlock: start.index, startLocal: start.local, startGlobal: start.global,
      endBlock: end.index, endLocal: end.local, endGlobal: end.global,
      backward: !forward
    };
  }
  D.captureSelection = captureSelection;

  /* The saved block may have left the mounted window (the reader scrolled, or a
   * save remounted a different page range). Remount around it instead of
   * silently dropping the caret, and keep the host scrolled to it. */
  function ensureMount(ctrl, index) {
    var article = ctrl.article;
    var found = D.blockElement(article, index);
    if (found || !ctrl.mountWindow || !ctrl.model) return found;
    var block = ctrl.model.blocks[index];
    if (!block) return null;
    var viewport = ctrl.host && ctrl.host.clientHeight ? ctrl.host.clientHeight : ctrl.model.pageH;
    ctrl.mountWindow(M.windowFor(ctrl.model, block.startY, viewport, {}));
    if (ctrl.host) {
      var target = Math.max(0, block.startY + D.articleOffset(article, ctrl.host));
      if (ctrl.host.scrollTo) ctrl.host.scrollTo({ top: target, behavior: "auto" });
      else ctrl.host.scrollTop = target;
      ctrl.lastScrollTop = ctrl.host.scrollTop;
    }
    return D.blockElement(article, index);
  }

  function savedPoint(model, saved, edge) {
    var index = saved[edge + "Block"];
    var local = saved[edge + "Local"];
    if (index == null) {
      var found = M.offsetToBlock(model, saved[edge + "Global"]);
      index = found.index;
      local = found.offset;
    }
    return D.pointAt(model, index, local);
  }
  D.savedPoint = savedPoint;

  /* remount:false is used by render(): scrolling must never be undone by a
   * selection saved on a page the reader just left. The caller keeps that
   * selection pending and restores it once its block is mounted again. */
  function restoreSelection(ctrl, saved, options) {
    if (!saved || !ctrl) return false;
    var opts = options || {};
    var doc = ctrl.doc;
    var article = ctrl.article;
    var view = doc.defaultView || window;
    var sel = view && view.getSelection ? view.getSelection() : null;
    if (!sel || !doc.createRange) return false;
    var start = savedPoint(ctrl.model, saved, "start");
    var end = savedPoint(ctrl.model, saved, "end");
    var startEl = D.blockElement(article, start.index);
    var endEl = D.blockElement(article, end.index);
    if ((!startEl || !endEl) && opts.remount === false) return false;
    if (!startEl) startEl = ensureMount(ctrl, start.index);
    if (!endEl) endEl = ensureMount(ctrl, end.index);
    startEl = D.blockElement(article, start.index);
    endEl = D.blockElement(article, end.index);
    if (!startEl || !endEl) return false;
    var a = D.localPoint(ctrl.model, doc, startEl, start.local);
    var b = D.localPoint(ctrl.model, doc, endEl, end.local);
    var range = doc.createRange();
    try {
      range.setStart(a.node, a.offset);
      range.setEnd(b.node, b.offset);
    } catch (error) { return false; }
    sel.removeAllRanges && sel.removeAllRanges();
    if (saved.backward && sel.collapse && sel.extend) {
      range.collapse(false);
      sel.addRange(range);
      sel.extend(a.node, a.offset);
    } else {
      sel.addRange(range);
    }
    return true;
  }
  D.restoreSelection = restoreSelection;

  C.captureSelection = captureSelection;
  C.restoreSelection = restoreSelection;
})(typeof window !== "undefined" ? window : globalThis);
