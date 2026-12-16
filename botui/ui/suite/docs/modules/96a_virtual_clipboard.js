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

  function install(ctrl) {
    if (!ctrl || ctrl.__clipboardInstalled) return false;
    ctrl.__clipboardInstalled = true;
    ctrl.selectAll = function () { return selectAll(ctrl); };
    ctrl.copyTo = function (event) { return copyTo(ctrl, event); };
    var article = ctrl.article;
    if (!article || !article.addEventListener) return false;
    article.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || event.shiftKey) {
        ctrl.selectAllRange = false;
        return;
      }
      if (String(event.key || "").toLowerCase() !== "a") {
        ctrl.selectAllRange = false;
        return;
      }
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      selectAll(ctrl);
    }, true);
    article.addEventListener("mousedown", function () {
      ctrl.selectAllRange = false;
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
