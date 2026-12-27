"use strict";
/*
 * #4842 — preview affected chart points through the shared planner worker.
 *
 * The descriptor is minimal: the chart's current data plus any embedded
 * workbook values supplied by the server. Ambiguous or conflicting bindings
 * are reported early; unavailable workbook values stay pending for the
 * authoritative server check. This module never reports a saved edit.
 */
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var B = (C.binding = C.binding || {});
  var revision = 0;

  B.client = function () {
    if (B._client) return B._client;
    var api = window.GBSlidesChartBinding;
    if (!api || typeof api.createClient !== "function") return null;
    var worker = null;
    if (typeof window.Worker === "function") {
      try { worker = new window.Worker("/suite/slides/slides-chart-binding-worker.js"); } catch (error) { worker = null; }
    }
    B._client = api.createClient({ worker: worker, disabled: !worker });
    return B._client;
  };

  B.describe = function (element, working) {
    var content = element && element.content ? element.content : {};
    var data = content.chart_data || {};
    var descriptor = content.chart_binding || {};
    var formulas = Array.isArray(descriptor.series) ? descriptor.series : [];
    if (!formulas.length && descriptor.formula) {
      formulas = [{ formula: descriptor.formula }];
    }
    var cacheSets = Array.isArray(data.datasets) ? data.datasets : [];
    var workingSets = Array.isArray(working && working.series) ? working.series : [];
    var series = [];
    for (var index = 0; index < cacheSets.length; index += 1) {
      var binding = formulas[index] || {};
      var cached = Array.isArray(cacheSets[index] && cacheSets[index].data) ? cacheSets[index].data : [];
      var desired = Array.isArray(workingSets[index] && workingSets[index].values)
        ? workingSets[index].values : [];
      var count = Math.min(cached.length, desired.length);
      var pointIds = [];
      for (var point = 0; point < count; point += 1) pointIds.push(point);
      series.push({
        series_index: index,
        point_ids: pointIds,
        cached_values: cached.slice(0, count),
        desired_values: desired.slice(0, count),
        formula: binding.formula || null
      });
    }
    var workbookPart = descriptor.workbook_part || null;
    var charts = [{
      chart_id: descriptor.chart_id || (element && element.id) || "chart",
      workbook_part: workbookPart,
      series: series
    }];
    var workbooks = {};
    if (workbookPart && descriptor.workbooks && descriptor.workbooks[workbookPart]) {
      workbooks[workbookPart] = descriptor.workbooks[workbookPart];
    } else if (workbookPart && descriptor.sheets) {
      workbooks[workbookPart] = { sheets: descriptor.sheets };
    }
    return { charts: charts, workbooks: workbooks };
  };

  B.outcomeFromText = function (text) {
    var lines = String(text || "").split("\n");
    // The unsupported line is `unsupported\t<kind>\t...`; split on the whole line.
    if (String(lines[0]).indexOf("unsupported\t") === 0) {
      return { status: "unsupported", kind: String(lines[0]).split("\t")[1] || "" };
    }
    if (lines[0] === "staged") return { status: "staged" };
    if (lines[0] === "unchanged") return { status: "unchanged" };
    return { status: "pending" };
  };

  B.preview = function (element, working, holder, dialogApi) {
    var rules = window.GBSlidesChartBindingRules;
    if (!rules) return { status: "pending" };
    revision += 1;
    var currentRevision = revision;
    if (holder) holder.bindingRevision = currentRevision;
    var request = B.describe(element, working);
    var local = rules.preview(request.charts, request.workbooks);
    if (holder) holder.binding = local;
    if (local.status === "pending") return local;
    if (local.status === "unsupported") {
      if (dialogApi && typeof dialogApi.setStatus === "function") {
        dialogApi.setStatus("slides-charts-status-invalid", "Could not save this chart.");
      }
      return local;
    }
    var client = B.client();
    var input = rules.encodeRequest(request.charts, request.workbooks);
    if (client && typeof client.preview === "function") {
      client.preview(input, currentRevision, function (record) {
        if (!record || record.revision !== currentRevision || record.saved) return;
        if (holder && holder.bindingRevision !== currentRevision) return;
        var outcome = B.outcomeFromText(record.output);
        if (holder) holder.bindingOutcome = outcome;
        if (!dialogApi || typeof dialogApi.setStatus !== "function") return;
        if (outcome.status === "unsupported") {
          dialogApi.setStatus("slides-charts-status-invalid", "Could not save this chart.");
        } else {
          dialogApi.setStatus("slides-charts-status-preview", "Preview updated");
        }
      });
    }
    return local;
  };
})(typeof window !== "undefined" ? window : globalThis);
