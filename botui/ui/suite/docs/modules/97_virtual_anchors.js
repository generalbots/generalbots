"use strict";
/* #3709 — comment anchors over the canonical model. A comment (or review
 * thread/redline) is anchored by a stable block id plus an offset inside that
 * block, never by a document-wide DOM offset: the mounted window changes when
 * the reader scrolls, so a window offset would point at another paragraph.
 * Mounted blocks carry data-review-anchor so the review model can read the same
 * id the model keeps, and a resolve step re-finds the quote after an edit. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  if (!M || !C) return;
  var D = C.Dom || {};

  function clamp(value, low, high) {
    var number = Number(value);
    if (!isFinite(number)) number = low;
    return Math.max(low, Math.min(number, high));
  }

  function anchorIdFor(block, index) {
    if (block.anchorId) return block.anchorId;
    var seed = block.html != null ? block.html : block.text;
    block.anchorId = "va-" + (index + 1).toString(36) + "-" + (M.shortHash ? M.shortHash(seed) : "0");
    return block.anchorId;
  }

  function ensure(model) {
    var blocks = (model && model.blocks) || [];
    for (var i = 0; i < blocks.length; i += 1) anchorIdFor(blocks[i], i);
    return blocks.length;
  }
  M.ensureAnchors = ensure;

  function indexOfAnchor(model, anchorId) {
    var blocks = (model && model.blocks) || [];
    if (!anchorId) return -1;
    for (var i = 0; i < blocks.length; i += 1) {
      if (blocks[i].anchorId === anchorId) return i;
    }
    return -1;
  }
  M.indexOfAnchor = indexOfAnchor;

  function sync(ctrl) {
    if (!ctrl || !ctrl.model || !ctrl.article) return 0;
    ensure(ctrl.model);
    var nodes = ctrl.article.querySelectorAll
      ? ctrl.article.querySelectorAll("[data-vblock]") : [];
    var count = 0;
    for (var i = 0; i < nodes.length; i += 1) {
      var node = nodes[i];
      var index = Number(node.getAttribute("data-vblock"));
      var block = ctrl.model.blocks[index];
      if (!block) continue;
      var id = anchorIdFor(block, index);
      if (node.setAttribute) node.setAttribute("data-review-anchor", id);
      count += 1;
    }
    return count;
  }
  C.syncAnchors = sync;

  function capture(article) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model) return null;
    ensure(ctrl.model);
    var saved = ctrl.captureSelection ? ctrl.captureSelection() : null;
    if (!saved) return null;
    var start = ctrl.model.blocks[saved.startBlock];
    var end = ctrl.model.blocks[saved.endBlock];
    if (!start || !end) return null;
    var startId = anchorIdFor(start, saved.startBlock);
    var endId = anchorIdFor(end, saved.endBlock);
    var startLocal = clamp(saved.startLocal, 0, start.text.length);
    var endLocal = clamp(saved.endLocal, 0, end.text.length);
    var quote = String(M.copyRange
      ? M.copyRange(ctrl.model, saved.startGlobal, saved.endGlobal).text
      : start.text.slice(startLocal, saved.endBlock === saved.startBlock ? endLocal : start.text.length)
    ).slice(0, 240);
    return {
      anchorId: startId,
      offset: startLocal,
      endAnchorId: endId,
      endOffset: endLocal,
      blockIndex: saved.startBlock,
      endBlockIndex: saved.endBlock,
      startGlobal: saved.startGlobal,
      endGlobal: saved.endGlobal,
      backward: !!saved.backward,
      quote: quote
    };
  }

  function findQuote(text, quote, from) {
    if (!quote) return -1;
    var at = text.indexOf(quote, Math.max(0, from || 0));
    if (at < 0) at = text.indexOf(quote);
    return at;
  }

  /* Resolve the anchor against the current model. The stored offset wins while
   * the quote still matches; an edit before the anchor moves the quote, so the
   * quote is searched in the same block and, failing that, in the whole body. */
  function resolve(model, anchor) {
    if (!model || !anchor) return null;
    ensure(model);
    var index = indexOfAnchor(model, anchor.anchorId);
    if (index < 0 && anchor.blockIndex != null) {
      index = clamp(anchor.blockIndex, 0, Math.max(0, model.blocks.length - 1));
    }
    var block = model.blocks[index] || null;
    var quote = anchor.quote || "";
    if (block && quote) {
      var offset = clamp(anchor.offset, 0, block.text.length);
      if (block.text.slice(offset, offset + quote.length) !== quote) {
        var found = findQuote(block.text, quote, anchor.offset);
        if (found < 0) {
          var match = M.search ? M.search(model, quote, { scope: "body" })[0] : null;
          if (match) {
            index = match.blockIndex;
            block = model.blocks[index];
            offset = match.start;
          }
        } else {
          offset = found;
        }
      }
      if (block) {
        var local = clamp(offset, 0, block.text.length);
        return {
          blockIndex: index,
          index: index,
          offset: local,
          endOffset: clamp(local + quote.length, local, block.text.length),
          anchorId: block.anchorId,
          page: block.page,
          startGlobal: M.globalOffset(model, index, local),
          endGlobal: M.globalOffset(model, index, clamp(local + quote.length, local, block.text.length)),
          text: quote,
          found: true
        };
      }
    }
    if (!block) return null;
    var fallback = clamp(anchor.offset, 0, block.text.length);
    var fallbackEnd = clamp(anchor.endOffset == null ? fallback : anchor.endOffset, fallback, block.text.length);
    return {
      blockIndex: index,
      index: index,
      offset: fallback,
      endOffset: fallbackEnd,
      anchorId: block.anchorId,
      page: block.page,
      startGlobal: M.globalOffset(model, index, fallback),
      endGlobal: M.globalOffset(model, index, fallbackEnd),
      text: block.text.slice(fallback, fallbackEnd),
      found: false
    };
  }

  function reveal(article, anchor) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model) return null;
    var found = resolve(ctrl.model, anchor);
    if (!found) return null;
    if (C.reveal) {
      C.reveal(article, {
        blockIndex: found.blockIndex,
        start: found.offset,
        end: found.endOffset
      });
    }
    return found;
  }

  function span(article, anchor) {
    var ctrl = article && article.__docsVirtualCtrl;
    return ctrl ? resolve(ctrl.model, anchor) : null;
  }

  V.Anchors = {
    ensure: ensure,
    capture: capture,
    resolve: resolve,
    reveal: reveal,
    span: span,
    sync: sync,
    indexOfAnchor: indexOfAnchor,
    anchorIdFor: anchorIdFor
  };
  C.captureAnchor = capture;
  C.resolveAnchor = span;

  function decorate(ctrl) {
    if (!ctrl || ctrl.__docsAnchors) return ctrl;
    ctrl.__docsAnchors = true;
    ensure(ctrl.model);
    var mount = ctrl.mountWindow;
    if (typeof mount === "function") {
      ctrl.mountWindow = function (win) {
        var out = mount.call(ctrl, win);
        sync(ctrl);
        return out;
      };
    }
    /* The scroll path inside the controller remounts through its local render,
     * so the public render is wrapped as well and a MutationObserver covers
     * any mount that bypasses both (tests run without one). */
    var render = ctrl.render;
    if (typeof render === "function") {
      ctrl.render = function () {
        var out = render.apply(ctrl, arguments);
        sync(ctrl);
        return out;
      };
    }
    if (typeof MutationObserver === "function" && ctrl.article) {
      try {
        ctrl.anchorObserver = new MutationObserver(function () { sync(ctrl); });
        ctrl.anchorObserver.observe(ctrl.article, { childList: true });
      } catch (error) {
        ctrl.anchorObserver = null;
      }
    }
    sync(ctrl);
    return ctrl;
  }

  var attach = C.attach;
  if (typeof attach === "function") {
    C.attach = function (article, options) {
      return decorate(attach.call(this, article, options));
    };
  }
})(typeof window !== "undefined" ? window : globalThis);
