"use strict";
/* #3709 — clipboard bridge for the virtual editor. Select-all is a model
 * operation: the browser can only select the mounted window, so copy reads the
 * whole document from the canonical model instead of the visible fragment. */
(function (window) {
  var NS = (window.DocsLarge = window.DocsLarge || {});
  var V = (NS.Virtual = NS.Virtual || {});
  var M = V.Model;
  var C = (V.Editor = V.Editor || {});
  if (!M || !C) return;
  var Clip = (C.Clipboard = C.Clipboard || {});

  function selectMountedAll(ctrl) {
    var doc = ctrl.doc;
    var view = doc.defaultView || window;
    var sel = view && view.getSelection ? view.getSelection() : null;
    if (!sel || !doc.createRange) return false;
    try {
      var range = doc.createRange();
      range.selectNodeContents(ctrl.article);
      sel.removeAllRanges && sel.removeAllRanges();
      sel.addRange(range);
      return true;
    } catch (error) {
      return false;
    }
  }

  function selectAll(ctrl) {
    ctrl.selectAllRange = true;
    selectMountedAll(ctrl);
    return true;
  }

  function payload(ctrl, selection) {
    var whole = ctrl.selectAllRange === true;
    if (!whole && selection) {
      whole = selection.startGlobal === 0 &&
        selection.endGlobal >= (ctrl.model.textLength || 0);
    }
    if (!whole) return null;
    return M.copyRange(ctrl.model, 0, ctrl.model.textLength || 0);
  }

  function onCopy(ctrl, event) {
    if (!event || !event.clipboardData) return null;
    var data = payload(ctrl, ctrl.captureSelection());
    if (!data) return null;
    event.clipboardData.setData("text/plain", data.text);
    event.clipboardData.setData("text/html", data.html);
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    return data;
  }

  /* Returns the copy payload for tests and for the browser copy event; the
   * partial (mounted-only) selection keeps the native clipboard behaviour. */
  function copyTo(ctrl, event) {
    return onCopy(ctrl, event);
  }

  function wordBounds(text, offset) {
    if (window.DocsSelection && typeof window.DocsSelection.wordBounds === "function") {
      return window.DocsSelection.wordBounds(text, offset);
    }
    var value = String(text || "");
    var n = value.length;
    var pos = Math.max(0, Math.min(Number(offset) || 0, n));
    function isWord(ch) {
      return !!ch && /[\w\u00C0-\u024F\u0370-\u03FF\u0400-\u04FF\u3040-\u30FF\u4E00-\u9FFF]/.test(ch);
    }
    var start = pos;
    var end = pos;
    if (pos > 0 && isWord(value.charAt(pos - 1))) {
      while (start > 0 && isWord(value.charAt(start - 1))) start -= 1;
      while (end < n && isWord(value.charAt(end))) end += 1;
    } else if (pos < n && isWord(value.charAt(pos))) {
      while (start > 0 && isWord(value.charAt(start - 1))) start -= 1;
      while (end < n && isWord(value.charAt(end))) end += 1;
    } else {
      var scan = pos;
      while (scan < n && /\s/.test(value.charAt(scan))) scan += 1;
      if (scan < n) {
        start = scan; end = scan;
        if (isWord(value.charAt(scan))) {
          while (end < n && isWord(value.charAt(end))) end += 1;
        } else {
          while (end < n && !/\s/.test(value.charAt(end))) end += 1;
        }
      } else if (n > 0) {
        start = Math.max(0, n - 1); end = n;
      }
    }
    if (start === end && start < n) end = start + 1;
    return { start: start, end: end };
  }

  function savedForRange(ctrl, start, end) {
    var model = ctrl.model;
    var a = M.offsetToBlock(model, start);
    var b = M.offsetToBlock(model, end);
    var sg = M.globalOffset(model, a.index, a.offset);
    var eg = M.globalOffset(model, b.index, b.offset);
    return {
      anchorBlock: a.index, anchorLocal: a.offset, anchorGlobal: sg,
      focusBlock: b.index, focusLocal: b.offset, focusGlobal: eg,
      startBlock: a.index, startLocal: a.offset, startGlobal: sg,
      endBlock: b.index, endLocal: b.offset, endGlobal: eg,
      backward: false
    };
  }

  function applyModelRange(ctrl, start, end) {
    var saved = savedForRange(ctrl, start, end);
    ctrl.pendingSelection = saved;
    var ok = ctrl.restoreSelection ? ctrl.restoreSelection(saved) : false;
    if (ok) ctrl.pendingSelection = null;
    return { saved: saved, ok: ok };
  }

  function spanForStage(ctrl, stage, ref) {
    var model = ctrl.model;
    var blocks = model.blocks || [];
    if (!blocks.length) return { start: 0, end: 0 };
    var found = M.offsetToBlock(model, ref);
    var block = blocks[found.index] || blocks[0];
    if (stage <= 1) {
      var bounds = wordBounds(block.text || "", found.offset);
      return { start: block.textStart + bounds.start, end: block.textStart + bounds.end };
    }
    if (stage === 2) {
      return { start: block.textStart, end: block.textStart + String(block.text || "").length };
    }
    if (stage === 3) {
      var first = -1;
      var last = -1;
      for (var i = 0; i < blocks.length; i += 1) {
        if (blocks[i].page !== block.page || blocks[i].kind === "page-break") continue;
        if (first < 0) first = i;
        last = i;
      }
      if (first < 0) return { start: block.textStart, end: block.textStart + String(block.text || "").length };
      var firstBlock = blocks[first];
      var lastBlock = blocks[last];
      return {
        start: firstBlock.textStart,
        end: lastBlock.textStart + String(lastBlock.text || "").length
      };
    }
    return { start: 0, end: model.textLength || 0 };
  }

  function progressiveSelectAll(ctrl, event) {
    if (ctrl.selectAllRange === true && ctrl.selectLadder && ctrl.selectLadder.stage >= 4) {
      ctrl.selectAllRange = true;
      selectMountedAll(ctrl);
      if (event) {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
      }
      return true;
    }
    var selection = ctrl.captureSelection ? ctrl.captureSelection() : null;
    if (!selection) {
      selectAll(ctrl);
      ctrl.selectLadder = null;
      if (event) {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
      }
      return true;
    }
    var state = ctrl.selectLadder;
    var matches = state && Math.abs(state.start - selection.startGlobal) < 1 &&
      Math.abs(state.end - selection.endGlobal) < 1;
    var stage = matches ? (state.stage >= 4 ? 4 : state.stage + 1) : 1;
    var ref = matches && typeof state.ref === "number"
      ? state.ref
      : (typeof selection.focusGlobal === "number" ? selection.focusGlobal : selection.endGlobal);
    var span = spanForStage(ctrl, stage, ref);
    if (stage === 4) {
      ctrl.selectAllRange = true;
      selectMountedAll(ctrl);
      ctrl.pendingSelection = savedForRange(ctrl, 0, ctrl.model.textLength || 0);
    } else {
      ctrl.selectAllRange = false;
      applyModelRange(ctrl, span.start, span.end);
    }
    ctrl.selectLadder = { stage: stage, start: span.start, end: span.end, ref: ref };
    if (event) {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
    }
    return true;
  }

  function install(ctrl) {
    if (!ctrl || ctrl.__clipboardInstalled) return false;
    ctrl.__clipboardInstalled = true;
    ctrl.selectAll = function () { return selectAll(ctrl); };
    ctrl.copyTo = function (event) { return copyTo(ctrl, event); };
    ctrl.selectStage = function (stage, ref) {
      if (stage >= 4) {
        ctrl.selectAllRange = true;
        selectMountedAll(ctrl);
        return true;
      }
      var target = typeof ref === "number" ? ref : 0;
      var span = spanForStage(ctrl, stage, target);
      ctrl.selectAllRange = false;
      applyModelRange(ctrl, span.start, span.end);
      return true;
    };
    var article = ctrl.article;
    if (!article || !article.addEventListener) return false;
    article.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey) {
        ctrl.selectAllRange = false;
        ctrl.selectLadder = null;
        return;
      }
      if (String(event.key || "").toLowerCase() !== "a") {
        ctrl.selectAllRange = false;
        ctrl.selectLadder = null;
        return;
      }
      progressiveSelectAll(ctrl, event);
    }, true);
    article.addEventListener("mousedown", function () {
      ctrl.selectAllRange = false;
      ctrl.selectLadder = null;
    });
    article.addEventListener("copy", function (event) {
      onCopy(ctrl, event);
    });
    return true;
  }
  Clip.install = install;
  Clip.copyRange = function (article, start, end) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl) return null;
    ctrl.syncMounted();
    return M.copyRange(ctrl.model, start, end);
  };
  Clip.copyAll = function (article) {
    var ctrl = article && article.__docsVirtualCtrl;
    if (!ctrl) return null;
    ctrl.syncMounted();
    return M.copyRange(ctrl.model, 0, ctrl.model.textLength || 0);
  };
})(typeof window !== "undefined" ? window : globalThis);
