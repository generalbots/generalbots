"use strict";
// #3711 — wiring for the windowed rail and sorter. The mount itself lives in
// 91d_thumb_window_dom.js; this file only finds the hosts and keeps them in
// sync after htmx swaps a fragment, a resize or the first lazy deck load.
(function (window, document) {
  var NS = (window.GBSlidesThumbWindow = window.GBSlidesThumbWindow || {});

  var RAIL = {
    selector: ".sl-thumb",
    threshold: NS.THRESHOLD,
    overscan: NS.OVERSCAN,
    itemHeight: NS.ITEM_HEIGHT,
    gap: 8,
  };
  var SORTER = {
    selector: ".sl-sorter-item",
    threshold: NS.THRESHOLD,
    overscan: NS.OVERSCAN,
    itemHeight: 160,
    gap: 8,
  };

  function railHost(scope) {
    if (!scope) return null;
    if (scope.id === "sidebar-thumbs") return scope;
    return scope.querySelector ? scope.querySelector("#sidebar-thumbs") : null;
  }

  function sorterGrid(scope) {
    if (!scope) return null;
    if (scope.classList && scope.classList.contains("sl-sorter-grid")) return scope;
    return scope.querySelector ? scope.querySelector(".sl-sorter-grid") : null;
  }

  // The lazy timer must not reconcile: after the first mount the DOM holds
  // only the visible slice, so a reconcile there would shrink the record list.
  function keepAlive(scope) {
    var host = railHost(scope);
    if (host && !NS.stateOf(host)) NS.ensure(host, RAIL);
    var grid = sorterGrid(scope);
    if (grid && !NS.stateOf(grid)) NS.ensure(grid, SORTER);
  }

  // An htmx swap delivers a fresh server render over the existing hosts. It
  // must reconcile the record list: `ensure` would re-mount the old detached
  // nodes and throw the new markup away.
  function reconcileRail(scope) {
    var host = railHost(scope);
    return host ? NS.reconcile(host, RAIL) : null;
  }

  function reconcileSorter(scope) {
    var grid = sorterGrid(scope);
    return grid ? NS.reconcile(grid, SORTER) : null;
  }

  NS.railHost = railHost;
  NS.sorterGrid = sorterGrid;
  NS.reconcileRail = reconcileRail;
  NS.reconcileSorter = reconcileSorter;
  NS.railNodes = function () {
    var host = railHost(document);
    return host ? NS.nodes(host, ".sl-thumb") : [];
  };

  function fullRefresh(host, deck) {
    if (!window.htmx) return false;
    window.htmx.ajax(
      "GET",
      "/suite/slides/fragments/slide-thumbnails?id=" + encodeURIComponent(deck),
      { target: "#sidebar-thumbs", swap: "innerHTML" },
    );
    return true;
  }

  // #3711 — a single changed slide asks for one preview. When the response
  // already carries a different deck size (insert/delete), fall back to the
  // full rail so the record list cannot drift.
  NS.refreshSlide = function (host, index, deck) {
    if (!host || !NS.isActive(host) || typeof window.fetch !== "function") return false;
    var target = parseInt(index, 10);
    if (isNaN(target)) return false;
    var url = "/suite/slides/fragments/slide-thumbnails?id=" +
      encodeURIComponent(deck || "current") + "&index=" + encodeURIComponent(target);
    window.fetch(url, { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.text();
      })
      .then(function (html) {
        var temp = document.createElement("div");
        temp.innerHTML = html;
        var node = temp.firstElementChild || temp.querySelector(".sl-thumb");
        if (!node || !node.classList || !node.classList.contains("sl-thumb")) {
          throw new Error("preview missing");
        }
        var total = parseInt(node.getAttribute("data-thumb-total"), 10);
        var state = NS.stateOf(host);
        if (!isNaN(total) && state && total !== state.records.length) {
          fullRefresh(host, deck);
          return;
        }
        var updated = NS.update(host, target, node);
        if (updated && updated.changed && window.htmx && typeof window.htmx.process === "function") {
          window.htmx.process(host);
        }
      })
      .catch(function () { fullRefresh(host, deck); });
    return true;
  };

  document.addEventListener("htmx:afterSwap", function (event) {
    var detail = event.detail || {};
    var target = detail.target || event.target;
    if (!target) return;
    reconcileRail(target.id === "sidebar-thumbs" ? target : target.closest ? target.closest("#sidebar-thumbs") : null);
    reconcileSorter(target.closest ? target.closest("#slide-sorter-panel") : null);
  });

  window.addEventListener("resize", function () {
    var host = railHost(document);
    if (host && NS.isActive(host)) NS.mount(NS.stateOf(host));
    var grid = sorterGrid(document);
    if (grid && NS.isActive(grid)) NS.mount(NS.stateOf(grid));
  });

  var attempts = 0;
  var timer = window.setInterval(function () {
    keepAlive(document);
    attempts += 1;
    if (attempts > 40) window.clearInterval(timer);
  }, 250);
})(typeof window !== "undefined" ? window : globalThis,
  typeof document !== "undefined" ? document : { addEventListener: function () {} });
