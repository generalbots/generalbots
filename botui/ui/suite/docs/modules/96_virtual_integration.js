"use strict";
/* #3709 — integration surface for the virtual editor: after-load, full-model
 * search/replace, reveal and undo, plus the gbFormat undo/redo hook. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  var D = C.Dom;
  if (!M || !D) return;

  function attach(article, options) { return C.attach(article, options); }

  function afterLoad(article, options) {
    if (!article) return null;
    if (article.__docsVirtualCtrl) return article.__docsVirtualCtrl;
    var opts = options || {};
    var source = typeof opts.html === "string" ? opts.html : D.readHtml(article);
    var model = M.build(source, { pageH: D.pageHeight(article) });
    if (!opts.force && !D.shouldVirtualize(model)) return null;
    return C.attach(article, { html: source, model: model, host: opts.host });
  }
  C.afterLoad = afterLoad;
  C.isVirtual = function (article) { return !!(article && article.__docsVirtualCtrl); };

  C.searchIn = function (article, query, options) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl) return null;
    ctrl.syncMounted();
    return M.search(ctrl.model, query, options);
  };

  C.replaceIn = function (article, query, options, replacement, mode, target) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl) return null;
    ctrl.syncMounted();
    var result = M.replace(ctrl.model, query, options, replacement, mode, target);
    var host = ctrl.host;
    var offset = D.articleOffset(article, host);
    var contentTop = host ? Math.max(0, (host.scrollTop || 0) - offset) : 0;
    var anchor = M.anchorFor(ctrl.model, contentTop);
    var anchorTop = M.scrollForAnchor(ctrl.model, anchor);
    ctrl.mountWindow(M.windowFor(ctrl.model, anchorTop,
      host && host.clientHeight ? host.clientHeight : ctrl.model.pageH, {}));
    /* Replace can change heights above the viewport; re-anchor so the text the
     * reader was looking at does not jump. */
    if (host) {
      var target = Math.max(0, anchorTop + offset);
      if (host.scrollTo) host.scrollTo({ top: target, behavior: "auto" });
      else host.scrollTop = target;
    }
    return result;
  };

  C.reveal = function (article, match) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !match) return false;
    var block = ctrl.model.blocks[match.blockIndex];
    if (!block) return false;
    ctrl.mountWindow(M.windowFor(ctrl.model, block.startY,
      ctrl.host && ctrl.host.clientHeight ? ctrl.host.clientHeight : ctrl.model.pageH, {}));
    var target = Math.max(0, block.startY + D.articleOffset(article, ctrl.host));
    if (ctrl.host && ctrl.host.scrollTo) ctrl.host.scrollTo({ top: target, behavior: "smooth" });
    else if (ctrl.host) ctrl.host.scrollTop = target;
    ctrl.restoreSelection({ startGlobal: M.globalOffset(ctrl.model, match.blockIndex, match.start),
      endGlobal: M.globalOffset(ctrl.model, match.blockIndex, match.end) });
    return true;
  };

  C.undo = function (article) { return !!(article && article.__docsVirtualCtrl && article.__docsVirtualCtrl.undo()); };
  C.redo = function (article) { return !!(article && article.__docsVirtualCtrl && article.__docsVirtualCtrl.redo()); };

  V.afterLoad = afterLoad;
  V.isVirtual = C.isVirtual;
  V.searchIn = C.searchIn;
  V.replaceIn = C.replaceIn;
  V.reveal = C.reveal;
  V.undo = C.undo;
  V.redo = C.redo;

  function installFormatHook() {
    if (window.__docsVirtualFormatWrapped || typeof window.gbFormat !== "function") return false;
    var original = window.gbFormat;
    window.gbFormat = function (command) {
      var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
      var ctrl = article && article.__docsVirtualCtrl;
      if (!ctrl) return original.apply(this, arguments);
      if (command === "undo") return ctrl.undo();
      if (command === "redo") return ctrl.redo();
      if (command === "styleWithCSS") return original.apply(this, arguments);
      return ctrl.formatTransaction(function () { return original.apply(this, arguments); });
    };
    window.__docsVirtualFormatWrapped = true;
    return true;
  }
  C.installFormatHook = installFormatHook;
  C.ready = function () {
    installFormatHook();
    if (window.addEventListener && window.document) window.addEventListener("DOMContentLoaded", installFormatHook);
  };
  C.ready();
})(typeof window !== "undefined" ? window : globalThis);
