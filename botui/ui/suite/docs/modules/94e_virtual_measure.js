"use strict";
/* #3709 — measured heights for the virtualized Docs editor. The model first
 * estimates a height per top-level block so a 400-page body can be indexed
 * before any DOM exists; after a window mounts, the real offsetHeight wins and
 * the offset index is rebuilt. Fonts and images resolve later, so a coalesced
 * measurement tick re-reads the mounted window and keeps the reader's block
 * anchored while heights grow or shrink. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  if (!M || !C) return;
  var D = C.Dom || {};

  function nodeHeight(node) {
    if (!node) return 0;
    var rect = node.getBoundingClientRect ? node.getBoundingClientRect() : null;
    var height = rect && rect.height ? Number(rect.height) : Number(node.offsetHeight) || 0;
    return height > 0 && isFinite(height) ? Math.round(height) : 0;
  }
  M.nodeHeight = nodeHeight;

  function mountedNodes(article) {
    if (!article) return [];
    if (article.querySelectorAll) return article.querySelectorAll("[data-vblock]");
    return (article.children || []).filter(function (node) {
      return node.getAttribute && node.getAttribute("data-vblock") != null;
    });
  }

  /* Read the real height of every mounted block into the model. The body is not
   * measured: unmounted pages keep the estimate until they are shown. */
  function measureMounted(article, model) {
    var nodes = mountedNodes(article);
    var measured = 0;
    var changed = 0;
    for (var i = 0; i < nodes.length; i += 1) {
      var node = nodes[i];
      var index = Number(node.getAttribute("data-vblock"));
      var block = model.blocks[index];
      if (!block) continue;
      var height = nodeHeight(node);
      if (!height) continue;
      measured += 1;
      if (Math.abs(height - (block.measuredHeight || 0)) > 1) {
        block.measuredHeight = height;
        block.measured = true;
        changed += 1;
      }
    }
    if (changed) {
      blockMeasured(model, measured);
      M.reindex(model);
    }
    return { measured: measured, changed: changed, blocks: model.blocks.length };
  }
  M.measureMounted = measureMounted;

  function blockMeasured(model, count) {
    model.measured = count > 0;
    model.measuredBlocks = count;
    model.__stats = null;
    model.__pages = null;
  }

  /* Offset index: one sorted record per block with its page and Y range, plus
   * the binary-search helpers already living in the model. Kept as plain data
   * so the inspector and the outline can consume it without the DOM. */
  function heightIndex(model) {
    return (model.blocks || []).map(function (block) {
      return {
        id: block.id,
        anchorId: block.anchorId || "",
        page: block.page,
        startY: block.startY,
        endY: block.endY,
        height: block.height,
        measured: block.measured === true || (block.measuredHeight || 0) > 0,
        kind: block.kind
      };
    });
  }
  M.heightIndex = heightIndex;

  function measure(article, options) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.model) return null;
    if (ctrl.printing) return { measured: 0, changed: 0, skipped: "print" };
    var model = ctrl.model;
    if (ctrl.syncMounted) ctrl.syncMounted();
    var host = ctrl.host;
    var offset = D.articleOffset ? D.articleOffset(article, host) : 0;
    var contentTop = Math.max(0, (host ? host.scrollTop || 0 : 0) - offset);
    var anchorIndex = M.blockAtY(model, contentTop);
    var anchor = model.blocks[anchorIndex] || null;
    var delta = anchor ? Math.max(0, contentTop - anchor.startY) : 0;
    var selection = ctrl.captureSelection ? ctrl.captureSelection() : null;
    var startId = selection && model.blocks[selection.startBlock]
      ? model.blocks[selection.startBlock].id : null;
    var endId = selection && model.blocks[selection.endBlock]
      ? model.blocks[selection.endBlock].id : null;
    var result = measureMounted(article, model);
    if (!result.changed) return result;
    var kept = anchor ? model.blocks[M.indexOfId(model, anchor.id, anchorIndex)] : null;
    var top = kept ? Math.max(0, kept.startY + delta) : contentTop;
    if (ctrl.render) {
      ctrl.skipSyncOnce = true;
      ctrl.render(top + offset, { anchor: false });
    }
    if (host) {
      var target = Math.max(0, top + offset);
      if (host.scrollTo) host.scrollTo({ top: target, behavior: "auto" });
      else host.scrollTop = target;
      ctrl.lastScrollTop = host.scrollTop || 0;
    }
    if (selection && M.remapSelection && ctrl.restoreSelection) {
      var mapped = M.remapSelection(model, selection, startId, endId);
      if (mapped) ctrl.restoreSelection(mapped, { remount: false });
    }
    if (options && options.onChange) options.onChange(result);
    return result;
  }
  C.measure = measure;

  function schedule(ctrl) {
    if (!ctrl || ctrl.__docsMeasureScheduled || ctrl.printing) return false;
    var run = function () {
      ctrl.__docsMeasureScheduled = false;
      if (!ctrl.article || !ctrl.model) return;
      measure(ctrl.article);
    };
    if (typeof window.requestAnimationFrame === "function") {
      ctrl.__docsMeasureScheduled = true;
      window.requestAnimationFrame(run);
    } else if (typeof window.setTimeout === "function") {
      ctrl.__docsMeasureScheduled = true;
      window.setTimeout(run, 16);
    } else if (typeof setTimeout === "function") {
      ctrl.__docsMeasureScheduled = true;
      setTimeout(run, 16);
    } else {
      return false;
    }
    return true;
  }
  C.scheduleMeasure = schedule;

  function bindImages(ctrl) {
    var images = ctrl.article && ctrl.article.querySelectorAll
      ? ctrl.article.querySelectorAll("img") : [];
    for (var i = 0; i < images.length; i += 1) {
      var image = images[i];
      if (!image || image.__docsMeasureBound || image.complete === true) continue;
      image.__docsMeasureBound = true;
      if (image.addEventListener) {
        image.addEventListener("load", function () { schedule(ctrl); }, { once: true });
        image.addEventListener("error", function () { schedule(ctrl); }, { once: true });
      }
    }
  }

  /* Mount-time watchers: image load/error, and the font set becoming ready.
   * A measurement coalesces through one animation frame, so a page full of
   * images resolving at once produces one reindex, not one per image. */
  function watch(ctrl) {
    if (!ctrl || ctrl.__docsMeasuredWatch) return false;
    ctrl.__docsMeasuredWatch = true;
    bindImages(ctrl);
    var fonts = ctrl.doc && ctrl.doc.fonts ? ctrl.doc.fonts : null;
    if (fonts && typeof fonts.ready === "object" && fonts.ready && typeof fonts.ready.then === "function") {
      fonts.ready.then(function () { schedule(ctrl); });
    }
    var mount = ctrl.mountWindow;
    if (typeof mount === "function") {
      ctrl.mountWindow = function (win) {
        var out = mount.call(ctrl, win);
        bindImages(ctrl);
        return out;
      };
    }
    if (typeof window.requestAnimationFrame === "function") schedule(ctrl);
    return true;
  }
  C.watchMeasure = watch;

  V.Heights = {
    measure: measure,
    schedule: schedule,
    watch: watch,
    measureMounted: measureMounted,
    heightIndex: heightIndex,
    nodeHeight: nodeHeight
  };

  var attach = C.attach;
  if (typeof attach === "function") {
    C.attach = function (article, options) {
      var ctrl = attach.call(this, article, options);
      if (ctrl) watch(ctrl);
      return ctrl;
    };
  }
})(typeof window !== "undefined" ? window : globalThis);
