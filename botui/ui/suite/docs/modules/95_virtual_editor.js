"use strict";
/* #3709 — bounds the real contenteditable article to a page/node window.
 * Full-document state lives in the model (94_virtual_model.js); the DOM only
 * carries the visible window plus measured spacers. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  if (!M) return;
  var C = (V.Editor = V.Editor || {});

  var D = C.Dom;
  if (!D) return;
  var readHtml = D.readHtml;
  var pageHeight = D.pageHeight;
  var shouldVirtualize = D.shouldVirtualize;
  var getHost = D.getHost;
  var spacer = D.spacer;
  var defaultNode = D.defaultNode;
  var articleOffset = D.articleOffset;
  var pointFor = D.pointFor;
  var localPoint = D.localPoint;

  function attach(article, options) {
    if (!article) return null;
    if (article.__docsVirtualCtrl) return article.__docsVirtualCtrl;
    var opts = options || {};
    var doc = article.ownerDocument || document;
    var source = typeof opts.html === "string" ? opts.html : readHtml(article);
    var model = opts.model || M.build(source, { pageH: pageHeight(article) });
    if (!opts.force && !shouldVirtualize(model)) return null;

    var ctrl = {
      article: article,
      doc: doc,
      model: model,
      host: getHost(article, opts),
      window: null,
      pending: null,
      composing: false,
      undoStack: [],
      redoStack: [],
      lastScrollTop: 0,
      createBlockNode: opts.createBlockNode || defaultNode,
      now: opts.now || function () { return Date.now(); }
    };

    function syncMounted() {
      var mountedNow = D.readMounted(article, model);
      var entries = mountedNow.entries;
      if (mountedNow.start < 0 || !entries.length) return false;
      var start = mountedNow.start;
      var htmls = entries.map(function (entry) { return entry.html; });
      var changed = !ctrl.window || ctrl.window.start !== start ||
        ctrl.window.end !== start + entries.length;
      if (!changed) {
        for (var j = 0; j < htmls.length; j += 1) {
          if (!model.blocks[start + j] || model.blocks[start + j].html !== htmls[j]) {
            changed = true;
            break;
          }
        }
      }
      entries.forEach(function (entry) { entry.node.__virtualDirty = false; });
      if (!changed) return false;
      var cursor = D.replaceMounted(model, start, mountedNow.tagged, entries, htmls);
      if (ctrl.window) ctrl.window.end = cursor;
      return true;
    }
    ctrl.syncMounted = syncMounted;

    function mountWindow(win) {
      article.textContent = "";
      if (win.startY > 0) article.appendChild(spacer(doc, win.startY, "before"));
      for (var i = win.start; i < win.end; i += 1) {
        var block = model.blocks[i];
        var node = ctrl.createBlockNode(doc, block.html, block, i);
        if (!node || node.nodeType === 3) {
          var wrapper = doc.createElement("span");
          wrapper.setAttribute("data-vwrap", "1");
          wrapper.textContent = node && node.textContent != null ? node.textContent : M.textOf(block.html);
          node = wrapper;
        }
        node.setAttribute("data-vblock", String(i));
        node.setAttribute("data-vid", block.id);
        node.setAttribute("data-vpage", String(block.page));
        node.__virtualSource = block.html;
        node.__virtualDirty = false;
        article.appendChild(node);
      }
      var tail = model.totalHeight - win.endY;
      if (tail > 0) article.appendChild(spacer(doc, tail, "after"));
      ctrl.window = win;
      if (article.dataset) {
        article.dataset.docsVirtual = "true";
        article.dataset.docsVirtualPages = String(model.pageCount);
        article.dataset.docsVirtualBlocks = String(model.blocks.length);
      }
    }
    ctrl.mountWindow = mountWindow;

    function captureSelection() {
      var view = doc.defaultView || window;
      var sel = view && view.getSelection ? view.getSelection() : null;
      if (!sel || !sel.rangeCount) return null;
      var range = sel.getRangeAt(0);
      if (!article.contains(range.startContainer) || !article.contains(range.endContainer)) return null;
      var anchor = pointFor(model, doc, article, range.startContainer, range.startOffset);
      var focus = pointFor(model, doc, article, range.endContainer, range.endOffset);
      if (!anchor || !focus) return null;
      return {
        anchorGlobal: anchor.global,
        focusGlobal: focus.global,
        startGlobal: Math.min(anchor.global, focus.global),
        endGlobal: Math.max(anchor.global, focus.global),
        backward: anchor.global > focus.global
      };
    }
    ctrl.captureSelection = captureSelection;

    function restoreSelection(saved) {
      if (!saved) return false;
      var view = doc.defaultView || window;
      var sel = view && view.getSelection ? view.getSelection() : null;
      if (!sel || !doc.createRange) return false;
      var startBlock = M.offsetToBlock(model, saved.startGlobal);
      var endBlock = M.offsetToBlock(model, saved.endGlobal);
      var startEl = article.querySelector('[data-vblock="' + startBlock.index + '"]');
      var endEl = article.querySelector('[data-vblock="' + endBlock.index + '"]');
      if (!startEl || !endEl) return false;
      var a = localPoint(model, doc, startEl, startBlock.offset);
      var b = localPoint(model, doc, endEl, endBlock.offset);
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
    ctrl.restoreSelection = restoreSelection;

    function settleScroll(anchor, keepHostTop) {
      if (!ctrl.host) return;
      var target = keepHostTop != null
        ? keepHostTop
        : M.scrollForAnchor(model, anchor) + articleOffset(article, ctrl.host);
      if (ctrl.host.scrollTo) ctrl.host.scrollTo({ top: Math.max(0, target), behavior: "auto" });
      else ctrl.host.scrollTop = Math.max(0, target);
      ctrl.lastScrollTop = ctrl.host.scrollTop;
    }

    function render(scrollTop, renderOpts) {
      var opts2 = renderOpts || {};
      var hostTop = scrollTop != null ? scrollTop : (ctrl.host ? ctrl.host.scrollTop : 0);
      var contentTop = Math.max(0, hostTop - articleOffset(article, ctrl.host));
      var anchor = opts2.anchor === false ? null : M.anchorFor(model, contentTop);
      var selection = captureSelection();
      if (ctrl.skipSyncOnce) ctrl.skipSyncOnce = false;
      else syncMounted();
      var viewport = ctrl.host && ctrl.host.clientHeight ? ctrl.host.clientHeight : model.pageH;
      var win = M.windowFor(model, contentTop, viewport, opts2);
      mountWindow(win);
      if (opts2.keepScroll) settleScroll(null, hostTop);
      else settleScroll(anchor);
      if (selection && !restoreSelection(selection)) ctrl.selectionLost = true;
      return win;
    }
    ctrl.render = render;

    function applyBlockHtml(index, html) {
      if (!model.blocks[index]) return;
      var block = M.build(html).blocks[0];
      block.id = model.blocks[index].id || ("vb-" + index);
      model.blocks[index] = block;
      M.reindex(model);
      ctrl.skipSyncOnce = true;
      render(model.blocks[index] ? model.blocks[index].startY : 0, { anchor: false });
    }
    ctrl.applyBlockHtml = applyBlockHtml;

    function applyRange(start, htmls, removeCount) {
      var replacement = htmls.map(function (html, j) {
        var block = M.build(html).blocks[0];
        block.id = "vb-" + (start + j);
        return block;
      });
      /* Undoing a structural edit removes the blocks the other side added, so
       * the delete count is that side's length, not this snapshot's. */
      var count = removeCount == null ? htmls.length : Math.max(0, Number(removeCount) || 0);
      model.blocks.splice.apply(model.blocks, [start, count].concat(replacement));
      M.reindex(model);
      ctrl.skipSyncOnce = true;
      render(model.blocks[start] ? model.blocks[start].startY : 0, { anchor: false });
    }

    function snapshotRange() {
      var win = ctrl.window || M.windowFor(model, 0, model.pageH, {});
      return {
        start: win.start,
        htmls: model.blocks.slice(win.start, win.end).map(function (block) { return block.html; })
      };
    }

    function markMountedDirty() {
      var children = article.children || article.childNodes || [];
      for (var i = 0; i < children.length; i += 1) {
        if (children[i].getAttribute && children[i].getAttribute("data-vblock") != null) {
          children[i].__virtualDirty = true;
        }
      }
    }
    ctrl.markMountedDirty = markMountedDirty;

    function beginInput(inputType, node) {
      if (ctrl.composing) return;
      syncMounted();
      var blockEl = node && node.closest ? node.closest("[data-vblock]") : null;
      var index = blockEl ? Number(blockEl.getAttribute("data-vblock")) : -1;
      if (index < 0) {
        var sel = captureSelection();
        if (sel) index = M.offsetToBlock(model, sel.startGlobal).index;
      }
      if (index < 0 || !model.blocks[index]) { ctrl.pending = null; return; }
      if (blockEl) blockEl.__virtualDirty = true;
      ctrl.pending = {
        index: index,
        before: model.blocks[index].html,
        range: snapshotRange(),
        selection: captureSelection(),
        inputType: inputType || "insertText",
        time: ctrl.now()
      };
    }
    ctrl.beginInput = beginInput;

    function commitInput() {
      var pending = ctrl.pending;
      if (!pending) return false;
      ctrl.pending = null;
      syncMounted();
      /* Enter/Backspace can split or merge top-level blocks, which changes the
       * window shape instead of one block. Record that as a range transaction. */
      var afterRange = snapshotRange();
      if (pending.range && (afterRange.start !== pending.range.start ||
          afterRange.htmls.length !== pending.range.htmls.length)) {
        return pushRangeEntry(pending.range, afterRange, pending.selection, captureSelection());
      }
      var block = model.blocks[pending.index];
      if (!block || block.html === pending.before) return false;
      var entry = {
        blockIndex: pending.index,
        before: pending.before,
        after: block.html,
        selectionBefore: pending.selection,
        selectionAfter: captureSelection(),
        time: pending.time,
        coalesce: /insert|delete|composition/i.test(pending.inputType)
      };
      var top = ctrl.undoStack[ctrl.undoStack.length - 1];
      if (top && entry.coalesce && top.coalesce && top.blockIndex === entry.blockIndex &&
          entry.time - top.time < 900) {
        top.after = entry.after;
        top.selectionAfter = entry.selectionAfter;
        top.time = entry.time;
      } else {
        ctrl.undoStack.push(entry);
        if (ctrl.undoStack.length > 30) ctrl.undoStack.shift();
      }
      ctrl.redoStack.length = 0;
      return true;
    }
    ctrl.commitInput = commitInput;

    function pushRangeEntry(before, after, selBefore, selAfter) {
      if (!before || !after || before.htmls.join("\u0000") === after.htmls.join("\u0000")) return false;
      ctrl.undoStack.push({ rangeStart: before.start,
        before: before.htmls, after: after.htmls,
        selectionBefore: selBefore, selectionAfter: selAfter, coalesce: false });
      if (ctrl.undoStack.length > 30) ctrl.undoStack.shift();
      ctrl.redoStack.length = 0;
      return true;
    }

    function formatTransaction(fn) {
      syncMounted();
      var before = snapshotRange();
      var selBefore = captureSelection();
      var result = fn();
      markMountedDirty();
      syncMounted();
      pushRangeEntry(before, snapshotRange(), selBefore, captureSelection());
      return result;
    }
    ctrl.formatTransaction = formatTransaction;

    function applyEntry(entry, key) {
      if (!entry) return false;
      var selection = key === "before" ? entry.selectionBefore : entry.selectionAfter;
      if (entry.rangeStart != null) {
        var other = key === "before" ? entry.after : entry.before;
        applyRange(entry.rangeStart, entry[key], other ? other.length : null);
      } else {
        applyBlockHtml(entry.blockIndex, entry[key]);
      }
      restoreSelection(selection);
      return true;
    }

    function undo() {
      commitInput();
      var entry = ctrl.undoStack.pop();
      if (!entry) return false;
      ctrl.redoStack.push(entry);
      return applyEntry(entry, "before");
    }
    ctrl.undo = undo;

    function redo() {
      var entry = ctrl.redoStack.pop();
      if (!entry) return false;
      ctrl.undoStack.push(entry);
      return applyEntry(entry, "after");
    }
    ctrl.redo = redo;
    ctrl.canUndo = function () { return ctrl.undoStack.length > 0; };
    ctrl.canRedo = function () { return ctrl.redoStack.length > 0; };

    function replaceFromHtml(html) {
      var top = ctrl.host ? ctrl.host.scrollTop : 0;
      var anchor = M.anchorFor(model, Math.max(0, top - articleOffset(article, ctrl.host)));
      var selection = captureSelection();
      model = M.build(String(html == null ? "" : html), { pageH: pageHeight(article) });
      ctrl.model = model;
      ctrl.undoStack.length = 0;
      ctrl.redoStack.length = 0;
      mountWindow(M.windowFor(model, M.scrollForAnchor(model, anchor),
        ctrl.host && ctrl.host.clientHeight ? ctrl.host.clientHeight : model.pageH, {}));
      settleScroll(anchor);
      restoreSelection(selection);
    }
    ctrl.replaceFromHtml = replaceFromHtml;

    function serialize() {
      syncMounted();
      return M.serialize(model);
    }
    ctrl.serialize = serialize;

    try {
      Object.defineProperty(article, "innerHTML", {
        configurable: true,
        enumerable: false,
        get: function () { return serialize(); },
        set: function (value) { replaceFromHtml(value); }
      });
    } catch (error) {
      article.__docsVirtualSerialize = serialize;
    }
    article.__docsVirtualCtrl = ctrl;

    if (article.addEventListener) {
      article.addEventListener("beforeinput", function (event) {
        beginInput(event && event.inputType, event && event.target);
      });
      article.addEventListener("input", function (event) {
        var target = event && event.target;
        var blockEl = target && target.closest ? target.closest("[data-vblock]") : null;
        if (blockEl) blockEl.__virtualDirty = true;
        commitInput();
      });
      article.addEventListener("compositionstart", function () {
        ctrl.composing = true;
        syncMounted();
        ctrl.composingBefore = snapshotRange();
        ctrl.composingSelection = captureSelection();
      });
      article.addEventListener("compositionend", function () {
        ctrl.composing = false;
        markMountedDirty();
        syncMounted();
        if (ctrl.composingBefore) {
          pushRangeEntry(ctrl.composingBefore, snapshotRange(),
            ctrl.composingSelection, captureSelection());
        }
        ctrl.composingBefore = null;
        ctrl.composingSelection = null;
      });
      article.addEventListener("keydown", function (event) {
        if (!(event.ctrlKey || event.metaKey)) return;
        var key = String(event.key || "").toLowerCase();
        if (key === "z" && !event.shiftKey && ctrl.canUndo()) {
          event.preventDefault(); event.stopPropagation(); ctrl.undo();
        } else if ((key === "y" || (key === "z" && event.shiftKey)) && ctrl.canRedo()) {
          event.preventDefault(); event.stopPropagation(); ctrl.redo();
        }
      }, true);
    }

    if (ctrl.host && ctrl.host.addEventListener) {
      var scheduled = false;
      ctrl.host.addEventListener("scroll", function () {
        if (scheduled) return;
        scheduled = true;
        var run = function () {
          scheduled = false;
          if (ctrl.composing) return;
          var top = ctrl.host.scrollTop || 0;
          if (Math.abs(top - ctrl.lastScrollTop) < 4) return;
          render(top, {});
        };
        if (window.requestAnimationFrame) window.requestAnimationFrame(run);
        else window.setTimeout(run, 16);
      }, { passive: true });
    }

    mountWindow(M.windowFor(model, 0,
      ctrl.host && ctrl.host.clientHeight ? ctrl.host.clientHeight : model.pageH, {}));
    if (C.installFormatHook) C.installFormatHook();
    return ctrl;
  }
  C.attach = attach;
})(typeof window !== "undefined" ? window : globalThis);
