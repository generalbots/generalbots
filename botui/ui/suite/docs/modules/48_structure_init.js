"use strict";
(function (window) {
  var NS = window.DocsStructure;
  if (!NS) return;

  NS.refreshIn = function (root) {
    NS.renderNumbering(root);
    NS.renumberCaptions(root);
    NS.refreshListsIn(root);
    NS.updateIn(root);
  };

  var paginationTimer = null;
  function schedulePagination() {
    if (!NS.needsPagination) return;
    var article = NS.getArticle();
    if (!article || !NS.needsPagination(article)) return;
    if (paginationTimer) clearTimeout(paginationTimer);
    paginationTimer = setTimeout(function () {
      paginationTimer = null;
      if (NS._paginationBusy || !NS.refreshPagination) return;
      NS._paginationBusy = true;
      NS.refreshPagination({ silent: true });
      setTimeout(function () { NS._paginationBusy = false; }, 300);
    }, 1200);
  }

  NS.updateAll = function () {
    if (!NS.getArticle()) {
      NS.statusKey("docs-structure-status-no-article", "Open a document first");
      return false;
    }
    NS.commitArticle(NS.refreshIn);
    NS.statusKey("docs-structure-status-updated", "All fields updated");
    return true;
  };

  function boot() {
    document.addEventListener("input", function (event) {
      var article = NS.getArticle();
      if (!article || !event.target || !article.contains(event.target)) return;
      schedulePagination();
    });
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.target;
      if (!target || !target.id || target.id.indexOf("docs-content") === -1) return;
      setTimeout(function () {
        if (NS._paginationBusy || !NS.refreshPagination || !NS.needsPagination) return;
        var article = NS.getArticle();
        if (!NS.needsPagination(article)) return;
        NS._paginationBusy = true;
        NS.refreshPagination({ silent: true });
        setTimeout(function () { NS._paginationBusy = false; }, 300);
      }, 80);
    });
    if (document.readyState !== "loading") setTimeout(schedulePagination, 400);
    document.addEventListener("click", function (event) {
      var opener = event.target && event.target.closest
        ? event.target.closest("[data-gb-structure-open]")
        : null;
      if (!opener) return;
      event.preventDefault();
      event.stopPropagation();
      NS.openDialog();
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }
})(window);
