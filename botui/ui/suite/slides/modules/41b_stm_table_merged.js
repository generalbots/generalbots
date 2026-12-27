"use strict";
/*
 * #4846 — merged table occupancy bridge.
 *
 * Builds complete span descriptors from the whole table model (including rows
 * outside the viewport), asks the shared planner/worker for a row-insertion
 * boundary verdict, and inserts a plain styled row without expanding or
 * destroying existing merges. The server revalidates and writes the package;
 * a preview here never reports a saved edit.
 */
(function () {
  var STM = window.SlidesTableMedia = window.SlidesTableMedia || {};
  var revision = 0;
  var lastClient = null;

  function rules() {
    return window.GBSlidesTableMergedRules || null;
  }

  STM.tableSpanDescriptors = function (model) {
    var descriptors = [];
    if (!model || !Array.isArray(model.grid)) return descriptors;
    var cols = Number(model.cols) || 0;
    for (var r = 0; r < model.grid.length; r += 1) {
      var row = model.grid[r] || [];
      for (var c = 0; c < cols; c += 1) {
        var cell = row[c];
        if (!cell) continue;
        descriptors.push({
          row: r,
          col: c,
          grid_span: Math.max(1, parseInt(cell.colspan, 10) || 1),
          row_span: Math.max(1, parseInt(cell.rowspan, 10) || 1),
          h_merge: false,
          v_merge: false
        });
      }
    }
    return descriptors;
  };

  STM.tableRowInsertBoundary = function (model, before) {
    var api = rules();
    if (!model || !Array.isArray(model.grid) || !api) {
      return { allowed: null, code: "planner-unavailable", before: before };
    }
    var rows = model.grid.length;
    var cols = Number(model.cols) || 0;
    if (!Number.isInteger(before) || before < 0 || before > rows) {
      return { allowed: false, code: "boundary-out-of-range", before: before };
    }
    var outcome = api.plan(rows, cols, STM.tableSpanDescriptors(model), before, []);
    if (outcome.status !== "ok") {
      return {
        allowed: false,
        code: outcome.refusal && outcome.refusal.code ? outcome.refusal.code : "malformed-encoding",
        before: before
      };
    }
    return {
      allowed: true,
      code: "ok",
      before: before,
      template_row: outcome.plan.template_row,
      plan: outcome.plan
    };
  };

  function insertRowFromPlan(model, before, plan) {
    var next = STM.cloneTable(model);
    var cols = Number(next.cols) || 0;
    if (!Array.isArray(next.grid)) next.grid = [];
    var templateRow = next.grid[plan.template_row];
    if (!templateRow) return null;
    var row = [];
    for (var c = 0; c < cols; c += 1) {
      var templateCell = templateRow[c];
      var cell = emptyCell();
      if (templateCell && templateCell.style) cell.style = templateCell.style;
      row.push(cell);
    }
    next.grid.splice(before, 0, row);
    return next;
  }

  function emptyCell() { return { text: "", colspan: 1, rowspan: 1 }; }

  STM.tableInsertRowPlanned = function (model, index, after) {
    if (!model || !Array.isArray(model.grid)) return { refusal: { code: "empty-grid" } };
    var rows = model.grid.length;
    var before = Math.max(0, Math.min(rows, (Number(index) || 0) + (after ? 1 : 0)));
    var check = STM.tableRowInsertBoundary(model, before);
    if (check.allowed !== true) return { refusal: { code: check.code || "planner-unavailable" } };
    var next = insertRowFromPlan(model, before, check.plan);
    if (!next) return { refusal: { code: "missing-template" } };
    return { model: next, before: before, template_row: check.template_row };
  };

  STM.tableMergedClient = function () {
    if (lastClient) return lastClient;
    var api = window.GBSlidesTableMerged;
    if (!api || typeof api.createClient !== "function") return null;
    var worker = null;
    if (typeof window.Worker === "function") {
      try { worker = new window.Worker("/suite/slides/slides-table-merged-worker.js"); } catch (error) { worker = null; }
    }
    lastClient = api.createClient({ worker: worker, disabled: !worker });
    return lastClient;
  };

  STM.previewTableRowBoundary = function (model, before, onDone) {
    var local = STM.tableRowInsertBoundary(model, before);
    revision += 1;
    var currentRevision = revision;
    if (typeof onDone === "function") onDone(local, "rules", currentRevision);
    var api = rules();
    var client = STM.tableMergedClient();
    if (!api || !client || typeof client.preview !== "function") return local;
    if (!model || !Array.isArray(model.grid)) return local;
    var input = api.encodeRequest(
      model.grid.length,
      Number(model.cols) || 0,
      Math.max(0, Math.min(model.grid.length, Number(before) || 0)),
      [],
      STM.tableSpanDescriptors(model)
    );
    try {
      client.preview(input, currentRevision, function (record) {
        if (!record || record.revision !== currentRevision || record.saved) return;
        var outcome = api.outcomeFromText(record.output);
        outcome.before = before;
        if (typeof onDone === "function") onDone(outcome, record.source || "worker", currentRevision);
      });
    } catch (error) {
      return local;
    }
    return local;
  };

  STM.boundaryRefusalKey = function (code) {
    switch (code) {
      case "crosses-vertical-span":
        return ["slides-stm-table-row-reason-vertical-span", "the insertion boundary crosses a vertical merged cell"];
      case "overlapping-owners":
        return ["slides-stm-table-row-reason-overlap", "merged cells overlap or point to more than one owner"];
      case "zero-span":
        return ["slides-stm-table-row-reason-zero-span", "a merged cell has a zero-length span"];
      case "missing-template":
        return ["slides-stm-table-row-reason-template", "no plain row is available to copy styling from"];
      case "boundary-out-of-range":
        return ["slides-stm-table-row-reason-boundary", "the insertion boundary is outside the table"];
      case "planner-unavailable":
        return ["slides-stm-table-row-reason-unavailable", "the shared planner is unavailable; reload the editor to validate the edit"];
      case "continuation-without-owner":
      case "malformed-continuation":
        return ["slides-stm-table-row-reason-continuation", "a merged continuation cell has no valid owner"];
      case "grid-size-overflow":
      case "grid-too-large":
      case "empty-grid":
      case "span-out-of-bounds":
      case "cell-out-of-bounds":
      case "incomplete-coverage":
      case "row-ids-mismatch":
        return ["slides-stm-table-row-reason-grid", "the table grid is malformed or outside the supported size"];
      default:
        return ["slides-stm-table-row-reason-generic", "the table structure cannot be safely rebuilt"];
    }
  };
})();
