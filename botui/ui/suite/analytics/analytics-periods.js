"use strict";

(function (window, document) {
  if (window.GBAnalyticsPeriods) {
    window.GBAnalyticsPeriods.mount();
    return;
  }

  const ROOT = "[data-gb-app=analytics]";
  const PANEL = "[data-period-panel]";
  const SELECT = "[data-analytics-range]";
  const DEFAULT = "24h";
  const ranges = {
    "1h": ["analytics-last-hour", "Last Hour"],
    "6h": ["analytics-last-6h", "Last 6 Hours"],
    "24h": ["analytics-last-24h", "Last 24 Hours"],
    "7d": ["analytics-last-7d", "Last 7 Days"],
    "30d": ["analytics-last-30d", "Last 30 Days"],
    "90d": ["analytics-docs-last-quarter", "Last 90 days"],
  };
  const states = new WeakMap();
  const requests = new WeakMap();
  const mounted = new WeakSet();

  function rootOf(node) {
    return node && node.closest ? node.closest(ROOT) : null;
  }

  function rangeOf(root) {
    const value = root.querySelector(SELECT)?.value;
    return Object.hasOwn(ranges, value) ? value : DEFAULT;
  }

  function typeOf(panel) {
    return panel.dataset.chartType;
  }

  function stateOf(panel) {
    if (!states.has(panel)) states.set(panel, { xhr: null, displayed: null, failed: false, empty: false });
    return states.get(panel);
  }

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    return fallback.replace(/\{(\w+)\}/g, (token, name) => params?.[name] ?? token);
  }

  function paint(panel) {
    const state = stateOf(panel);
    const host = panel.closest(".chart-panel");
    const status = host?.querySelector("[data-period-status]");
    const retry = host?.querySelector("[data-period-retry]");
    if (!status || !retry) return;
    const period = state.displayed && t(...ranges[state.displayed]);
    let message = "";
    if (state.failed) {
      message = period
        ? t("analytics-period-failed-previous", "Refresh failed. Showing {period} data.", { period })
        : t("analytics-period-failed", "The chart could not be loaded.");
    } else if (state.empty) {
      message = t("analytics-period-empty", "No data for this period.");
    } else if (period) {
      message = t("analytics-period-showing", "Showing {period} data.", { period });
    }
    if (status.textContent !== message) status.textContent = message;
    const restoreFocus = !state.failed && document.activeElement === retry;
    retry.hidden = !state.failed;
    if (restoreFocus) rootOf(panel)?.querySelector("[data-analytics-refresh]")?.focus();
  }

  function refreshPanel(panel) {
    if (panel && window.htmx) window.htmx.trigger(panel, "analytics-refresh");
  }

  function refresh(root) {
    if (root) root.querySelectorAll(PANEL).forEach(refreshPanel);
  }

  function update(range, root) {
    if (!root) return;
    const select = root.querySelector(SELECT);
    if (!select) return;
    select.value = Object.hasOwn(ranges, range) ? range : DEFAULT;
    refresh(root);
  }

  function requestedPanel(event) {
    const target = event.detail?.elt || event.target;
    return target?.matches?.(PANEL) && rootOf(target) ? target : null;
  }

  function isEmptyResponse(panel) {
    return Boolean(panel.querySelector('[data-i18n="analytics-period-empty"]'));
  }

  function responseMatches(xhr) {
    const request = requests.get(xhr);
    if (!request) return true;
    const { panel, root, range, chartType } = request;
    return root.isConnected && rootOf(panel) === root && stateOf(panel).xhr === xhr &&
      range === rangeOf(root) && chartType === typeOf(panel);
  }

  function isStale(xhr) {
    const request = requests.get(xhr);
    return Boolean(request && !responseMatches(xhr));
  }

  document.addEventListener("htmx:configRequest", (event) => {
    const panel = requestedPanel(event);
    if (!panel) return;
    event.detail.parameters.range = rangeOf(rootOf(panel));
    event.detail.parameters.chart_type = typeOf(panel);
  });

  document.addEventListener("htmx:beforeRequest", (event) => {
    const panel = requestedPanel(event);
    if (!panel) return;
    const root = rootOf(panel);
    const xhr = event.detail.xhr;
    const parameters = event.detail.requestConfig.parameters;
    requests.set(xhr, { panel, root, range: parameters.range, chartType: parameters.chart_type });
    stateOf(panel).xhr = xhr;
    panel.setAttribute("aria-busy", "true");
  });

  document.addEventListener("htmx:beforeSwap", (event) => {
    const xhr = event.detail?.xhr;
    if (xhr && !responseMatches(xhr)) {
      event.detail.shouldSwap = false;
      event.preventDefault();
    }
  });

  document.addEventListener("htmx:afterSwap", (event) => {
    const xhr = event.detail?.xhr;
    const request = requests.get(xhr);
    if (!request || !responseMatches(xhr)) return;
    const state = stateOf(request.panel);
    state.displayed = request.range;
    state.failed = false;
    state.empty = isEmptyResponse(request.panel);
    paint(request.panel);
  });

  document.addEventListener("htmx:afterRequest", (event) => {
    const xhr = event.detail?.xhr;
    const request = requests.get(xhr);
    if (!request || !responseMatches(xhr)) return;
    const panel = request.panel;
    panel.removeAttribute("aria-busy");
    const failed = event.detail?.failed === true ||
      (typeof xhr?.status === "number" && xhr.status >= 400);
    if (failed) markFailed(xhr);
  });

  function markFailed(xhr) {
    const request = requests.get(xhr);
    if (!request || !responseMatches(xhr)) return;
    const { panel } = request;
    const state = stateOf(panel);
    panel.removeAttribute("aria-busy");
    if (!state.displayed) panel.querySelector(".chart-loading")?.remove();
    state.failed = true;
    paint(panel);
  }

  ["htmx:responseError", "htmx:swapError", "htmx:sendError", "htmx:timeout", "htmx:onLoadError"].forEach((name) => {
    document.addEventListener(name, (event) => markFailed(event.detail?.xhr));
  });

  document.addEventListener("change", (event) => {
    if (!event.target?.matches?.(SELECT)) return;
    const root = rootOf(event.target);
    if (root) update(event.target.value, root);
  });

  document.addEventListener("click", (event) => {
    const root = rootOf(event.target);
    if (!root) return;
    if (event.target.closest("[data-analytics-refresh]")) {
      refresh(root);
      return;
    }
    const retry = event.target.closest("[data-period-retry]");
    const chartChoice = event.target.closest("[data-chart][data-type]");
    const host = (retry || chartChoice)?.closest(".chart-panel");
    const panel = host?.querySelector(PANEL);
    if (!panel) return;
    if (chartChoice) {
      panel.dataset.chartType = chartChoice.dataset.type;
      host.querySelectorAll("[data-chart][data-type]").forEach((button) => {
        button.classList.toggle("active", button === chartChoice);
        button.setAttribute("aria-pressed", String(button === chartChoice));
      });
    }
    refreshPanel(panel);
  });

  window.addEventListener("localeChanged", () => document.querySelectorAll(PANEL).forEach(paint));
  let waitingForDom = false;
  function mount() {
    if (!window.htmx) return;
    if (document.readyState === "loading") {
      if (!waitingForDom) {
        waitingForDom = true;
        document.addEventListener("DOMContentLoaded", mount, { once: true });
      }
      return;
    }
    waitingForDom = false;
    document.querySelectorAll(ROOT).forEach((root) => {
      if (mounted.has(root)) return;
      mounted.add(root);
      const previous = window.GBBrushHistory?.initialRange(root);
      const select = root.querySelector(SELECT);
      if (select && Object.hasOwn(ranges, previous)) select.value = previous;
      window.htmx.process(root);
      refresh(root);
    });
  }

  window.GBAnalyticsPeriods = { update, rangeOf, mount, isStale };
  if (typeof window.updateTimeRange !== "function") {
    window.updateTimeRange = (range, root) => update(range, root || document.querySelector(ROOT));
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount, { once: true });
  else mount();
})(window, document);
