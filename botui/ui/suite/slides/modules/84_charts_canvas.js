"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var V = (C.canvas = C.canvas || {});
  var U = C.ui;

  V.host = function () {
    return document.getElementById("slide-canvas") || document.querySelector(".sl-canvas");
  };

  V.renderNode = function (node) {
    var id = node.getAttribute("data-chart-id");
    var chart = id ? C.get(id) : null;
    node.textContent = "";
    if (!chart) return false;
    var width = C.num(node.getAttribute("data-chart-w"), 520);
    var height = C.num(node.getAttribute("data-chart-h"), 310);
    var svg = C.materialize(C.build(chart, { theme: C.editor ? C.editor.theme() : null,
      width: width, height: height }));
    if (svg) node.appendChild(svg);
    if (chart.link.range && chart.link.stale) {
      node.appendChild(U.badge("slides-charts-stale", "STALE", "danger"));
    }
    return true;
  };

  V.refresh = function () {
    var nodes = document.querySelectorAll("[data-chart-id]");
    var count = 0;
    Array.prototype.forEach.call(nodes, function (node) {
      if (V.renderNode(node)) count += 1;
    });
    return count;
  };

  V.modelType = function (type) {
    var value = String(type || "column").toLowerCase();
    if (value === "donut") return "doughnut";
    if (value === "bar") return "horizontal";
    if (value === "column-stacked") return "column";
    if (value === "horizontal" || value === "column" || value === "line" ||
        value === "area" || value === "pie" || value === "doughnut" ||
        value === "scatter" || value === "bubble" || value === "combo" ||
        value === "waterfall") return value;
    return "column";
  };

  V.modelData = function (definition) {
    var source = definition && typeof definition === "object" ? definition : {};
    var labels = (source.categories || []).map(function (value) {
      return value === null || value === undefined ? "" : String(value);
    });
    var series = Array.isArray(source.series) ? source.series : [];
    var theme = C.editor && typeof C.editor.theme === "function" ? C.editor.theme() : null;
    var palette = (C.style && C.style.DEFAULT_PALETTE) || [];
    var datasets = series.map(function (item, index) {
      var entry = item && typeof item === "object" ? item : {};
      var values = (Array.isArray(entry.values) ? entry.values : []).map(function (value) {
        return C.num(value, 0);
      });
      while (values.length < labels.length) values.push(0);
      var colour = entry.color ? String(entry.color) : "";
      if (!colour && C.style && typeof C.style.seriesColor === "function") {
        colour = C.style.seriesColor({ series: series, a11y: { colorBlindSafe: false } }, index, theme) || "";
      }
      if (!colour && palette.length) colour = String(palette[index % palette.length]);
      var dataset = {
        label: entry.name === undefined || entry.name === null ? "" : String(entry.name),
        data: labels.length ? values.slice(0, labels.length) : values.slice(),
        color: colour
      };
      var seriesType = String(entry.type || "").toLowerCase();
      if (seriesType === "horizontal") seriesType = "bar";
      if (seriesType && C.SERIES_TYPES && C.SERIES_TYPES.indexOf(seriesType) >= 0) {
        dataset.series_type = seriesType;
      }
      if (entry.axis === "secondary") dataset.axis = "secondary";
      return dataset;
    });
    if (!datasets.length) {
      datasets.push({
        label: "",
        data: labels.map(function () { return 0; }),
        color: palette.length ? String(palette[0]) : ""
      });
    }
    if (!labels.length) labels = ["A", "B", "C"];
    return {
      chart_type: V.modelType(source.type),
      labels: labels,
      datasets: datasets
    };
  };

  V.geometry = function (definition) {
    var source = definition && typeof definition === "object" ? definition : {};
    if (source.geometry && typeof source.geometry === "object") {
      var g = source.geometry;
      return {
        x: g.x, y: g.y, width: g.width, height: g.height,
        rotation: g.rotation === undefined ? 0 : g.rotation
      };
    }
    return { x: 80, y: 80, width: 520, height: 310, rotation: 0 };
  };

  V.payload = function (definition, slideIndex) {
    var chart = C.normalize ? C.normalize(definition || {}) : (definition || {});
    var data = V.modelData(chart);
    var geometry = V.geometry(chart);
    return {
      presentation_id: C.deckId(),
      slide_index: C.num(slideIndex, 0),
      element_id: C.uid("el"),
      element_type: "chart",
      x: geometry.x,
      y: geometry.y,
      width: geometry.width,
      height: geometry.height,
      rotation: geometry.rotation,
      chart_type: data.chart_type,
      chart_title: chart.title || "",
      data: JSON.stringify({ labels: data.labels, datasets: data.datasets })
    };
  };

  V.persist = function (payload) {
    var place = window.SlidesInsertPlace;
    if (place && typeof place.post === "function") {
      return place.post("/api/slides/element/add", payload);
    }
    if (typeof fetch !== "function") return null;
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return fetch("/api/slides/element/add", {
      method: "POST",
      headers: headers,
      credentials: "same-origin",
      body: JSON.stringify(payload)
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json().catch(function () { return {}; });
    });
  };

  V.persistChart = function (chart, slideIndex) {
    if (!chart) return null;
    var persist = function () {
      var payload = V.payload(chart, slideIndex);
      var pending = null;
      try { pending = V.persist(payload); } catch (error) { pending = null; }
      if (!pending || typeof pending.then !== "function") return null;
      return pending.then(function (saved) {
        if (typeof C.remove === "function") C.remove(chart.id);
        if (typeof refreshSlideView === "function") refreshSlideView(payload.slide_index);
        return saved;
      });
    };
    if (C.columnChart && typeof C.columnChart.validate === "function") {
      return C.columnChart.validate(chart, V.geometry(chart)).then(function (outcome) {
        if (!outcome || !outcome.ok) {
          var error = new Error(outcome && outcome.message ? outcome.message : "chart refused");
          error.code = outcome && outcome.code;
          error.outcome = outcome;
          if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(
              C.tr("slides-charts-a11y-default", "Chart"),
              C.tr("slides-charts-status-invalid", "Could not save this chart."),
              "error"
            );
          }
          throw error;
        }
        return persist();
      });
    }
    return persist();
  };

  V.insert = function (definition, slideIndex) {
    var chart = C.create(definition);
    if (!chart) return null;
    var host = V.host();
    var node = null;
    if (host) {
      node = document.createElement("div");
      node.className = "sl-element gbch-canvas-chart";
      node.setAttribute("data-type", "chart");
      node.setAttribute("data-id", chart.id);
      node.setAttribute("data-chart-id", chart.id);
      node.setAttribute("data-chart-w", "520");
      node.setAttribute("data-chart-h", "310");
      node.setAttribute("data-i18n-aria-label", "slides-charts-a11y-default");
      node.setAttribute("aria-label", C.tr("slides-charts-a11y-default", "Chart"));
      node.setAttribute("role", "img");
      node.style.position = "absolute";
      node.style.left = "80px";
      node.style.top = "80px";
      node.style.width = "520px";
      node.style.height = "310px";
      host.appendChild(node);
      V.renderNode(node);
    }
    // #4843 — an inserted chart is a real deck element, not only a browser
    // record: persist its chart_data through element/add so PPTX save-back and
    // reopen keep the categories, series and values. The local node/chart is a
    // fallback when the deck cannot be saved.
    var pending = V.persistChart(chart, slideIndex);
    if (pending && typeof pending.then === "function") {
      pending.then(function () {
        if (node && node.parentNode) node.parentNode.removeChild(node);
      }).catch(function () {});
    }
    return chart;
  };

  V.removeNode = function (node) {
    var id = node.getAttribute("data-chart-id");
    if (id) C.remove(id);
    if (node.parentNode) node.parentNode.removeChild(node);
  };
})(typeof window !== "undefined" ? window : globalThis);
