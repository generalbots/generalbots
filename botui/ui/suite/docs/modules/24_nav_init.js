"use strict";

(function () {
  var NS = window.DocsNav;
  if (!NS) return;

  NS.jumpToOffset = function (offset) {
    var article = NS.getArticle();
    if (!article) return null;
    var host = document.getElementById("docs-content") || article.parentElement;
    if (!host) return null;
    var hostTop = host.getBoundingClientRect().top;
    var articleTop = article.getBoundingClientRect().top;
    var top = host.scrollTop + (articleTop - hostTop) + offset;
    if (typeof host.scrollTo === "function") {
      host.scrollTo({ top: Math.max(0, top), behavior: "smooth" });
    } else {
      host.scrollTop = Math.max(0, top);
    }
    return article;
  };

  function bind(id, handler) {
    var el = document.getElementById(id);
    if (el) el.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      handler();
    });
  }

  function onKeydown(event) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z" && !event.shiftKey) {
      var dialog = document.querySelector(".gb-fr-dialog");
      if (dialog && NS.undoReplace()) {
        event.preventDefault();
        event.stopPropagation();
      }
    }
  }

  function boot() {
    if (NS.refreshPane) NS.refreshPane();
    bind("navPaneBtn", function () { NS.openPane(); });
    bind("findReplaceBtn", function () { NS.openFindReplace(); });
    bind("bookmarkBtn", function () { NS.openBookmarkDialog(); });
    bind("quickPartsBtn", function () { NS.openContentLibrary(); });
    if (NS.bindQuickPartKeys) NS.bindQuickPartKeys();
    document.addEventListener("keydown", onKeydown, true);
    document.addEventListener("htmx:afterSwap", function (event) {
      if (event.target && (event.target.id === "docs-content" || event.target.id === "docs-panel-body")) {
        // #3738 — the editor (or its document) was replaced: replace-undo
        // history from the previous document must not follow the DOM node.
        if (event.target.id === "docs-content" && NS.markEditorStale) NS.markEditorStale("document-change");
        if (NS.refreshPane) NS.refreshPane();
      }
    });
    document.addEventListener("gb:deep-link", function () {
      if (NS.refreshPane) NS.refreshPane();
    });
    window.addEventListener("pagehide", function () {
      if (NS.markEditorStale) NS.markEditorStale("close");
    });
  }

  if (document.readyState === "loading") {
    window.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})();
