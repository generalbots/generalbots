"use strict";
/*
 * #4843 — model-backed column chart insert and data-grid preview.
 *
 * The chart workspace definition is normalized by the shared Rust/WASM
 * `build_column_chart` worker (with the identical JS rules fallback) before
 * the server persists a deck element. Every rebuild carries a revision-bound
 * request ID so late responses are discarded; the dialog keeps the working
 * definition editable until `/api/slides/element/add` succeeds, and a preview
 * never reports a saved chart.
 */
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var CC = (C.columnChart = C.columnChart || {});
  var revision = 0;

  CC.newElementId = function () {
    return (C.uid ? C.uid("el") : "el_" + Date.now().toString(36));
  };

  CC.geometryFor = function (definition) {
    if (definition && typeof definition.geometry === "object" && definition.geometry) {
      var g = definition.geometry;
      return { x: g.x, y: g.y, width: g.width, height: g.height, rotation: g.rotation == null ? 0 : g.rotation };
    }
    return { x: 80, y: 80, width: 520, height: 310, rotation: 0 };
  };

  CC.elementGeometry = function (element) {
    var source = element && typeof element === "object" ? element : {};
    return {
      x: source.x === undefined ? 80 : source.x,
      y: source.y === undefined ? 80 : source.y,
      width: source.width === undefined ? 520 : source.width,
      height: source.height === undefined ? 310 : source.height,
      rotation: source.rotation === undefined ? 0 : source.rotation
    };
  };

  CC.input = function (definition, geometry) {
    var working = definition && typeof definition === "object" ? definition : {};
    var series = Array.isArray(working.series) ? working.series : [];
    return {
      chart_type: working.type === undefined || working.type === null ? "column" : String(working.type),
      title: working.title === undefined || working.title === null ? "" : String(working.title),
      categories: (Array.isArray(working.categories) ? working.categories : []).map(function (value) {
        return value === null || value === undefined ? "" : String(value);
      }),
      series: series.map(function (item) {
        var entry = item && typeof item === "object" ? item : {};
        return {
          name: entry.name === undefined || entry.name === null ? "" : String(entry.name),
          values: Array.isArray(entry.values) ? entry.values.slice() : []
        };
      }),
      geometry: geometry || CC.geometryFor(working)
    };
  };

  CC.client = function () {
    if (CC._client) return CC._client;
    var api = window.GBSlidesColumnChart;
    if (!api || typeof api.createClient !== "function") return null;
    var worker = null;
    if (typeof window.Worker === "function") {
      try { worker = new window.Worker("/suite/slides/slides-column-chart-worker.js"); } catch (error) { worker = null; }
    }
    CC._client = api.createClient({ worker: worker, disabled: !worker });
    return CC._client;
  };

  CC.preview = function (definition, geometry, holder, onDone, elementId) {
    var rules = window.GBSlidesColumnChartRules;
    if (!rules || typeof rules.planText !== "function") return null;
    revision += 1;
    var current = revision;
    if (holder) holder.columnRevision = current;
    var input = CC.input(definition, geometry);
    var encoded = rules.encodeRequest(input);
    var local = rules.decodeOutcome(rules.planText(encoded));
    if (holder) holder.columnOutcome = local;
    var client = CC.client();
    var tempId = elementId || (holder && holder.elementId) || (definition && definition.elementId) || "";
    if (client && typeof client.preview === "function") {
      client.preview(encoded, current, function (record) {
        if (!record || record.revision !== current || record.saved) return;
        if (holder && holder.columnRevision !== current) return;
        var outcome = rules.decodeOutcome(record.output);
        if (holder) holder.columnOutcome = outcome;
        if (typeof onDone === "function") onDone(outcome, record);
      }, tempId);
    } else if (typeof onDone === "function") {
      onDone(local, { saved: false, source: "rules", revision: current });
    }
    return local;
  };

  CC.validate = function (definition, geometry) {
    var rules = window.GBSlidesColumnChartRules;
    if (!rules || typeof rules.planText !== "function") {
      return Promise.resolve({ ok: false, code: "worker-unavailable", message: "chart rules unavailable" });
    }
    return new Promise(function (resolve) {
      var settled = false;
      CC.preview(definition, geometry, null, function (outcome) {
        if (settled) return;
        settled = true;
        resolve(outcome || { ok: false, code: "worker-unavailable", message: "no preview result" });
      });
    });
  };

  CC.statusFor = function (api, outcome) {
    if (!api || typeof api.setStatus !== "function") return;
    var detail = outcome && (outcome.message || outcome.code) ? (outcome.message || outcome.code) : "";
    api.setStatus("slides-charts-status-not-saved", "Chart not saved: { $detail }", { detail: detail });
  };

  CC.persistPayload = function (payload) {
    var canvas = C.canvas;
    if (canvas && typeof canvas.persist === "function") {
      try { return canvas.persist(payload); } catch (error) { /* fall through */ }
    }
    if (typeof fetch !== "function") return null;
    return fetch("/api/slides/element/add", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json().catch(function () { return {}; });
    });
  };

  CC.saveNew = function (working, holder, api, slideIndex) {
    var slide = C.num(slideIndex !== undefined ? slideIndex : working.slideIndex, 0);
    holder = holder || {};
    if (holder.saving && typeof holder.saving.then === "function") return holder.saving;
    if (holder.persistedElementId) {
      if (api && typeof api.setStatus === "function") {
        api.setStatus("slides-charts-status-saved", "Chart saved");
      }
      return Promise.resolve(holder.saved);
    }
    holder.elementId = holder.elementId || CC.newElementId();
    var geometry = CC.geometryFor(working);
    var operation = CC.validate(working, geometry).then(function (outcome) {
      if (!outcome || !outcome.ok) {
        CC.statusFor(api, outcome);
        var error = new Error(outcome && outcome.message ? outcome.message : "chart refused");
        error.code = outcome && outcome.code;
        error.outcome = outcome;
        throw error;
      }
      if (api && typeof api.setStatus === "function") {
        api.setStatus("slides-charts-status-preview", "Preview updated");
      }
      var data = C.canvas && typeof C.canvas.modelData === "function"
        ? C.canvas.modelData(working)
        : (working && working.chart_data ? working.chart_data : null);
      if (!data) {
        var missing = { ok: false, code: "missing-chart-data", message: "chart data is missing" };
        CC.statusFor(api, missing);
        return Promise.reject(missing);
      }
      var plan = outcome.plan;
      var payload = {
        presentation_id: C.deckId(), slide_index: slide,
        element_id: holder.elementId, element_type: "chart",
        x: plan.geometry.x, y: plan.geometry.y,
        width: plan.geometry.width, height: plan.geometry.height,
        rotation: plan.geometry.rotation,
        chart_type: plan.chart_type,
        chart_title: working.title || "",
        data: JSON.stringify({
          labels: data.labels,
          datasets: data.datasets
        })
      };
      var request = null;
      try { request = CC.persistPayload(payload); } catch (error) { request = Promise.reject(error); }
      if (!request || typeof request.then !== "function") {
        return Promise.reject(new Error("chart persistence unavailable"));
      }
      return request.then(function (saved) {
        holder.saved = working;
        holder.persistedElementId = holder.elementId;
        if (api && typeof api.setStatus === "function") {
          api.setStatus("slides-charts-status-saved", "Chart saved");
        }
        if (typeof refreshSlideView === "function") refreshSlideView(slide);
        return saved;
      }, function (error) {
        var failure = { ok: false, code: "save-failed", message: error && error.message ? error.message : "save failed" };
        CC.statusFor(api, failure);
        throw error;
      });
    });
    holder.saving = operation;
    operation.then(function () {
      holder.saving = null;
    }, function () {
      holder.saving = null;
    });
    return operation;
  };

  CC.validateExisting = function (working, element) {
    if (!working || String(working.type || "column").toLowerCase() !== "column") {
      return Promise.resolve({ ok: true, plan: null });
    }
    return CC.validate(working, CC.elementGeometry(element));
  };
})(typeof window !== "undefined" ? window : globalThis);
