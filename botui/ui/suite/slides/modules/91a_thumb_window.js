"use strict";
// #3711 — shared contracts for the windowed thumbnail rail and slide sorter.
// Keep the range math and the preview fingerprint independent from the DOM
// mounting code so both lists share one bounded-window definition.
(function (window) {
  var NS = (window.GBSlidesThumbWindow = window.GBSlidesThumbWindow || {});
  var STATE = "__gbThumbWindowState";

  NS.STATE = STATE;
  NS.THRESHOLD = 100;
  NS.OVERSCAN = 2;
  NS.ITEM_HEIGHT = 96;
  NS.VIEWPORT = 480;

  function number(value, fallback) {
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : fallback;
  }

  function integer(value, fallback) {
    return Math.floor(number(value, fallback));
  }

  function clamp(value, low, high) {
    return Math.max(low, Math.min(value, high));
  }

  NS.clamp = clamp;
  NS.number = number;

  NS.visibleRange = function (scrollTop, viewportHeight, total, itemHeight, overscan) {
    var item = Math.max(1, number(itemHeight, NS.ITEM_HEIGHT));
    var over = Math.max(0, integer(overscan, 0));
    var count = Math.max(0, integer(total, 0));
    if (!count) return { start: 0, end: 0, count: 0 };
    var viewport = Math.max(item, number(viewportHeight, item));
    var top = Math.max(0, number(scrollTop, 0));
    var first = Math.floor(top / item);
    var span = Math.ceil(viewport / item) + over * 2;
    var start = clamp(first - over, 0, count);
    var end = clamp(start + span, start, count);
    return { start: start, end: end, count: end - start };
  };

  NS.fingerprint = function (node) {
    if (!node) return "";
    var stamp = node.getAttribute && node.getAttribute("data-thumb-rev");
    if (stamp) return String(stamp);
    var body = "";
    if (typeof node.innerHTML === "string") body = node.innerHTML;
    else body = node.textContent || "";
    // The position label is not part of the preview: moving a slide must not
    // look like a redraw of that slide.
    var label = node.querySelector ? node.querySelector(".sl-thumb-num") : null;
    if (label && label.textContent) body = body.split(label.textContent).join("");
    var hash = 5381;
    for (var i = 0; i < body.length; i += 1) {
      hash = ((hash << 5) + hash) ^ body.charCodeAt(i);
    }
    return (hash >>> 0).toString(36);
  };

  NS.keyOf = function (node, index) {
    if (!node || !node.getAttribute) return "i" + index;
    var stable = node.getAttribute("data-thumb-key");
    if (stable) return String(stable);
    var slide = node.getAttribute("data-slide");
    if (slide !== null && slide !== "") return "s:" + slide;
    var raw = node.getAttribute("data-index");
    if (raw !== null && raw !== "") return "i:" + raw;
    return "i" + index;
  };

  NS.config = function (config) {
    var source = config || {};
    return {
      selector: source.selector || ".sl-thumb",
      threshold: Math.max(1, integer(source.threshold, NS.THRESHOLD)),
      overscan: Math.max(0, integer(source.overscan, NS.OVERSCAN)),
      itemHeight: Math.max(1, number(source.itemHeight, NS.ITEM_HEIGHT)),
      viewport: Math.max(1, number(source.viewport, NS.VIEWPORT)),
      gap: Math.max(0, number(source.gap, 0)),
    };
  };

  NS.nodesIn = function (host, selector) {
    if (!host || !host.querySelectorAll) return [];
    return Array.prototype.slice.call(host.querySelectorAll(selector));
  };

  NS.stateOf = function (host) {
    return host ? host[STATE] || null : null;
  };

  NS.isActive = function (host) {
    var state = NS.stateOf(host);
    return !!state && state.active === true;
  };

  // Sorter, outline and filmstrip ask `api.active(host)` before choosing the
  // windowed move path, so the namespace exposes the predicate under that name.
  NS.active = NS.isActive;

  NS.nodes = function (host, selector) {
    var state = NS.stateOf(host);
    if (state && state.active && (!selector || selector === state.config.selector)) {
      return state.records.map(function (record) { return record.node; });
    }
    return NS.nodesIn(host, selector || ".sl-thumb");
  };
})(typeof window !== "undefined" ? window : globalThis);
