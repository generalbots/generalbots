"use strict";

/*
 * Back/popstate history for the analytics brush (#3477).
 *
 * The active time-range filter and every brush selection are stored in the
 * history entry under one key, merged into whatever state htmx already keeps.
 * Committed gestures push an entry; live drags replace it, so one gesture never
 * buries the Back button. `restore()` applies a state to the panels and is used
 * by popstate, htmx history restore and the first load after a reload.
 */
(function (window, document) {
  if (window.GBBrushHistory) return;

  var HISTORY_KEY = "gbAnalytics";

  function finite(value) {
    if (value == null || value === "") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function clampSelection(series, selection) {
    var count = series.buckets.length;
    var from = selection ? finite(selection.from) : null;
    var to = selection ? finite(selection.to) : null;
    from = from == null ? 0 : Math.round(from);
    to = to == null ? count - 1 : Math.round(to);
    from = Math.max(0, Math.min(count - 1, from));
    to = Math.max(0, Math.min(count - 1, to));
    return { from: Math.min(from, to), to: Math.max(from, to) };
  }

  function selectionState(series, selection) {
    var range = clampSelection(series, selection);
    return { metric: String(series.metric || ""), from: range.from, to: range.to };
  }

  function cleanBrush(entry) {
    if (!entry) return null;
    var from = finite(entry.from);
    var to = finite(entry.to);
    if (from == null || to == null) return null;
    return { from: from, to: to };
  }

  function mergeHistoryState(current, filter, brushes) {
    var base = current && typeof current === "object" ? current : {};
    var next = {};
    Object.keys(base).forEach(function (key) { next[key] = base[key]; });

    var previous = base[HISTORY_KEY] && typeof base[HISTORY_KEY] === "object" ? base[HISTORY_KEY] : {};
    var saved = previous.brushes && typeof previous.brushes === "object" ? previous.brushes : {};
    var map = {};
    Object.keys(saved).forEach(function (metric) {
      var entry = cleanBrush(saved[metric]);
      if (entry) map[metric] = entry;
    });
    (Array.isArray(brushes) ? brushes : []).forEach(function (brush) {
      var metric = brush && brush.metric ? String(brush.metric) : "";
      var entry = cleanBrush(brush);
      if (metric && entry) map[metric] = entry;
    });

    var range = filter && filter.range != null
      ? String(filter.range)
      : (previous.range != null ? String(previous.range) : "");
    next[HISTORY_KEY] = { range: range, brushes: map };
    return next;
  }

  function readHistoryState(state, metric) {
    var saved = state && state[HISTORY_KEY];
    if (!saved || typeof saved !== "object" || !saved.brushes) return null;
    if (!metric || !Object.prototype.hasOwnProperty.call(saved.brushes, metric)) return null;
    return cleanBrush(saved.brushes[metric]);
  }

  function readHistoryFilter(state) {
    var saved = state && state[HISTORY_KEY];
    if (!saved || typeof saved !== "object" || saved.range == null) return null;
    return String(saved.range);
  }

  function readHistoryMetrics(state) {
    var saved = state && state[HISTORY_KEY];
    if (!saved || typeof saved !== "object" || !saved.brushes) return [];
    return Object.keys(saved.brushes).filter(function (metric) {
      return cleanBrush(saved.brushes[metric]) != null;
    });
  }

  var ROOT = "[data-gb-app=analytics]";
  var SELECT = "[data-analytics-range]";

  function filterSelect(root) {
    if (root) return root.querySelector(SELECT);
    return document.getElementById ? document.getElementById("timeRange") : null;
  }

  function windows() {
    return document.querySelectorAll ? Array.from(document.querySelectorAll(ROOT)) : [];
  }

  function windowKey(root) {
    var owner = root && root.closest("[data-gb-window-app=analytics]");
    return owner ? owner.id : "";
  }

  function windowState(state, root) {
    var key = windowKey(root);
    if (!key) return state;
    var map = state && state[HISTORY_KEY] && state[HISTORY_KEY].windows;
    return { [HISTORY_KEY]: map && map[key] };
  }

  function currentBrushes(root) {
    var brushes = [];
    var host = root || document;
    var panels = host.querySelectorAll ? host.querySelectorAll(".chart-panel") : [];
    Array.prototype.forEach.call(panels, function (panel) {
      var model = panel.__gbBrush;
      if (!model || !model.series) return;
      brushes.push(selectionState(model.series, model.selection));
    });
    return brushes;
  }

  function capture(push, root, resetBrushes) {
    var history = window.history;
    if (!history || typeof history.pushState !== "function") return;
    var select = filterSelect(root);
    var range = { range: select ? select.value : "" };
    var scoped = windowState(history.state, root);
    var state = mergeHistoryState(resetBrushes ? {} : scoped, range, resetBrushes ? [] : currentBrushes(root));
    var old = history.state && history.state[HISTORY_KEY];
    var key = windowKey(root);
    var map = Object.assign({}, old && old.windows);
    if (key) map[key] = state[HISTORY_KEY];
    var saved = key ? Object.assign({}, old) : state[HISTORY_KEY];
    saved.windows = map;
    state = Object.assign({}, history.state, { [HISTORY_KEY]: saved });
    var url = window.location && window.location.href;
    try {
      if (push) history.pushState(state, "", url);
      else history.replaceState(state, "", url);
    } catch (e) {
      /* history is unavailable in a sandboxed frame; the brush still works */
    }
  }

  function restoreWindow(state, resetMissing, render, root) {
    var scoped = windowState(state, root);
    var filter = readHistoryFilter(scoped) || (resetMissing && root ? "24h" : null);
    var select = filterSelect(root);
    if (filter && select && select.value !== filter) {
      select.value = filter;
      var periods = window.GBAnalyticsPeriods;
      if (periods && typeof periods.update === "function") periods.update(filter, root);
      else if (typeof window.updateTimeRange === "function") window.updateTimeRange(filter, root);
    }
    var applied = false;
    var host = root || document;
    var panels = host.querySelectorAll ? host.querySelectorAll(".chart-panel") : [];
    Array.prototype.forEach.call(panels, function (panel) {
      var model = panel.__gbBrush;
      if (!model || !panel.__gbBrushUI) return;
      var saved = readHistoryState(scoped, model.series.metric);
      if (!saved && !resetMissing) return;
      var count = model.series.buckets.length;
      model.selection = saved ? clampSelection(model.series, saved) : { from: 0, to: count - 1 };
      model.cursor = model.selection.from;
      if (render) render(panel, model);
      applied = true;
    });
    return applied;
  }

  function restore(state, resetMissing, render) {
    var roots = windows();
    if (!roots.length) return restoreWindow(state, resetMissing, render, null);
    return roots.map(function (root) { return restoreWindow(state, resetMissing, render, root); }).some(Boolean);
  }

  function wire(render) {
    window.addEventListener("popstate", function (event) {
      var state = event ? event.state : (window.history && window.history.state);
      restore(state, true, render);
    });
    document.addEventListener("htmx:historyRestore", function () {
      restore(window.history && window.history.state, false, render);
    });
    document.addEventListener("change", function (event) {
      var select = event.target;
      if (!select || !select.matches || !select.matches(SELECT)) return;
      var root = select.closest(ROOT);
      if (root) capture(true, root, true);
    });
  }

  window.GBBrushHistory = {
    HISTORY_KEY: HISTORY_KEY,
    clampSelection: clampSelection,
    selectionState: selectionState,
    mergeHistoryState: mergeHistoryState,
    readHistoryState: readHistoryState,
    readHistoryFilter: readHistoryFilter,
    readHistoryMetrics: readHistoryMetrics,
    initialRange: function (root) { return readHistoryFilter(windowState(window.history && window.history.state, root)); },
    capture: capture,
    restore: restore,
    wire: wire,
  };
})(window, document);
