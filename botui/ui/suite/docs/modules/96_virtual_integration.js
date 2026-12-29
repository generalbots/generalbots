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
    var ctrl = C.attach(article, { html: source, model: model, host: opts.host });
    // #4833 — warm the block-delta worker/WASM as soon as a virtualized
    // document is open, so the first small edit does not pay a cold worker
    // start (and never falls back to a whole-body save while it loads).
    if (ctrl && typeof window.docsBlockDeltaClient === "function") {
      try { window.docsBlockDeltaClient(); } catch (error) { /* warm is best effort */ }
    }
    return ctrl;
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

  /* #3709 — whole-model clipboard. Ctrl+A in the article marks select-all and
   * the copy event serializes every page, including unmounted ones. */
  C.copyAll = function (article) {
    return C.Clipboard && C.Clipboard.copyAll ? C.Clipboard.copyAll(article) : null;
  };
  C.copyRange = function (article, start, end) {
    return C.Clipboard && C.Clipboard.copyRange
      ? C.Clipboard.copyRange(article, start, end) : null;
  };
  C.selectAll = function (article) {
    var ctrl = article && article.__docsVirtualCtrl;
    return !!(ctrl && ctrl.selectAll && ctrl.selectAll());
  };

  function sync(article) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (ctrl && ctrl.syncMounted) ctrl.syncMounted();
    return ctrl || null;
  }

  /* #4833 — incremental save surface for the virtualized editor. The caller
   * passes the loaded sidecar version as expectedVersion; the result's payload
   * carries only the changed top-level blocks plus expected_version. After a
   * successful write, markBlockSaved moves the baseline to the acknowledged
   * revision so the next flush starts from what the server now stores. */
  function responseVersion(saved, expectedVersion) {
    if (saved) {
      var raw = saved.new_version;
      if (raw == null) raw = saved.version;
      if (raw == null) raw = saved.current_version;
      var value = Number(raw);
      if (isFinite(value)) return value;
    }
    if (expectedVersion != null) {
      var fallback = Number(expectedVersion);
      if (isFinite(fallback)) return fallback + 1;
    }
    return null;
  }

  C.blockSave = function (article, options) {
    var ctrl = sync(article);
    if (!ctrl || !M.savePatch) return null;
    var opts = {};
    var source = options || {};
    Object.keys(source).forEach(function (key) { opts[key] = source[key]; });
    return M.savePatch(ctrl.model, opts);
  };
  C.markBlockSaved = function (article, saved, expectedVersion, summary) {
    var ctrl = sync(article);
    if (!ctrl || !M.markSaved) return false;
    var version = responseVersion(saved, expectedVersion);
    if (summary && typeof M.markSavedPatch === "function") {
      M.markSavedPatch(ctrl.model, summary, version == null ? undefined : version);
    } else {
      M.markSaved(ctrl.model, version == null ? undefined : version);
    }
    if (version != null) ctrl.model.savedVersion = version;
    return true;
  };
  C.blockSaveState = function (article) {
    var ctrl = sync(article);
    if (!ctrl || !ctrl.model) return null;
    return {
      hasBase: !!ctrl.model.__saveBase,
      savedVersion: ctrl.model.savedVersion == null ? null : ctrl.model.savedVersion,
      revision: ctrl.model.revision,
      baseRevision: ctrl.model.__saveBase ? ctrl.model.__saveBase.revision : null
    };
  };
  /* #4833 — a successful whole-body fallback still advances the stored
   * revision. Rebase the model without calling the block-patch acknowledgement
   * so the next small edit diffs from the body the server now holds. */
  C.syncWholeSave = function (article, saved, expectedVersion) {
    var ctrl = sync(article);
    if (!ctrl || !M.markSaved) return false;
    var version = responseVersion(saved, expectedVersion);
    M.markSaved(ctrl.model, version == null ? undefined : version);
    if (version != null) ctrl.model.savedVersion = version;
    return true;
  };

  C.stats = function (article) {
    var ctrl = sync(article);
    return ctrl ? M.stats(ctrl.model) : null;
  };
  C.wordCount = function (article) {
    var value = C.stats(article);
    return value ? value.words : 0;
  };
  C.pages = function (article) {
    var ctrl = sync(article);
    return ctrl ? M.pageSegments(ctrl.model) : null;
  };
  C.printHtml = function (article) {
    var ctrl = sync(article);
    return ctrl ? M.printHtml(ctrl.model) : "";
  };

  /* Print needs the whole body in the DOM (browsers only print rendered nodes).
   * beforeprint mounts every block from the model, afterprint restores the
   * bounded window and the reader's scroll position. */
  function preparePrint(article) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl) return null;
    if (ctrl.printing) return { pages: ctrl.model.pageCount, blocks: ctrl.model.blocks.length };
    if (ctrl.syncMounted) ctrl.syncMounted();
    ctrl.printing = true;
    ctrl.printWindow = ctrl.window;
    ctrl.printScrollTop = ctrl.host ? (ctrl.host.scrollTop || 0) : 0;
    article.textContent = "";
    var pages = M.pageSegments(ctrl.model);
    pages.forEach(function (page, pageIndex) {
      var wrapper = ctrl.doc.createElement("div");
      wrapper.className = "docs-print-page";
      wrapper.setAttribute("data-print-page", String(page.page + 1));
      if (pageIndex < pages.length - 1) {
        if (wrapper.style) {
          wrapper.style.breakAfter = "page";
          wrapper.style.pageBreakAfter = "always";
        }
        wrapper.setAttribute("style", "break-after:page;page-break-after:always;");
      }
      for (var index = page.start; index < page.end; index += 1) {
        var block = ctrl.model.blocks[index];
        if (!block || block.kind === "page-break") continue;
        var node = ctrl.createBlockNode(ctrl.doc, block.html, block, index);
        if (!node || node.nodeType === 3) {
          node = ctrl.doc.createElement("span");
          node.setAttribute("data-vwrap", "1");
          node.textContent = M.textOf(block.html);
        }
        node.setAttribute("data-vblock", String(index));
        node.setAttribute("data-vid", block.id);
        node.setAttribute("data-vpage", String(block.page));
        node.__virtualSource = block.html;
        node.__virtualDirty = false;
        wrapper.appendChild(node);
      }
      article.appendChild(wrapper);
    });
    return { pages: ctrl.model.pageCount, blocks: ctrl.model.blocks.length };
  }
  C.preparePrint = preparePrint;

  function finishPrint(article) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl || !ctrl.printing) return false;
    ctrl.printing = false;
    var win = ctrl.printWindow;
    ctrl.printWindow = null;
    ctrl.window = null;
    if (win) ctrl.mountWindow(win);
    else ctrl.render(ctrl.printScrollTop || 0, { keepScroll: true });
    if (ctrl.host && ctrl.host.scrollTo) {
      ctrl.host.scrollTo({ top: ctrl.printScrollTop || 0, behavior: "auto" });
    } else if (ctrl.host) {
      ctrl.host.scrollTop = ctrl.printScrollTop || 0;
    }
    return true;
  }
  C.finishPrint = finishPrint;

  function updateStats(article) {
    var value = C.stats(article);
    if (!value) return null;
    var el = typeof document !== "undefined" ? document.getElementById("doc-stats") : null;
    if (!el) return value;
    var message = value.words + (value.words === 1 ? " word" : " words");
    el.textContent = typeof window.docsT === "function"
      ? window.docsT("docs-word-count", message, { count: value.words })
      : message;
    return value;
  }
  C.updateStats = updateStats;

  function installPrintHook() {
    if (window.__docsVirtualPrintWrapped || !window.addEventListener) return false;
    function active() {
      return typeof getActiveArticle === "function" ? getActiveArticle() : null;
    }
    window.addEventListener("beforeprint", function () {
      var article = active();
      if (article && article.__docsVirtualCtrl) preparePrint(article);
    });
    window.addEventListener("afterprint", function () {
      var article = active();
      if (article && article.__docsVirtualCtrl) finishPrint(article);
    });
    window.__docsVirtualPrintWrapped = true;
    return true;
  }
  C.installPrintHook = installPrintHook;

  V.copyAll = C.copyAll;
  V.copyRange = C.copyRange;
  V.selectAll = C.selectAll;
  V.stats = C.stats;
  V.wordCount = C.wordCount;
  V.pages = C.pages;
  V.printHtml = C.printHtml;
  V.preparePrint = C.preparePrint;
  V.finishPrint = C.finishPrint;
  V.updateStats = C.updateStats;

  V.afterLoad = afterLoad;
  V.isVirtual = C.isVirtual;
  V.searchIn = C.searchIn;
  V.replaceIn = C.replaceIn;
  V.reveal = C.reveal;
  V.undo = C.undo;
  V.redo = C.redo;
  V.blockSave = C.blockSave;
  V.markBlockSaved = C.markBlockSaved;
  V.blockSaveState = C.blockSaveState;
  V.syncWholeSave = C.syncWholeSave;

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
    installPrintHook();
    if (window.addEventListener && window.document) {
      window.addEventListener("DOMContentLoaded", installFormatHook);
      window.addEventListener("DOMContentLoaded", installPrintHook);
    }
  };
  C.ready();
})(typeof window !== "undefined" ? window : globalThis);
