"use strict";

(function () {
  const defaults = window.SheetDefaults;
  const data = window.SheetChartingData;
  if (!defaults || !data || window.SheetChartRefresh) return;

  // Reuse the scoped range transport in viewport-sized tiles. Only the cells
  // referenced by mounted charts are needed, even for a large workbook.
  const snapshots = new WeakMap();
  const scheduled = new WeakMap();
  const maxCells = 50000;
  const debounceMs = 90;

  function context() {
    const instance = defaults.getActiveSheetInstance?.();
    const grid = instance?.grid || window.SheetCore?.getGrid?.();
    return {
      grid,
      body: grid?.bodyInner,
      id: String(defaults.currentSheetId(instance || grid)),
      worksheet: instance?.worksheetIndex ?? window.SheetCore?.wsIndex?.() ?? 0,
      sheets: instance?.loadedSheet?.worksheets || window.__LOADED_SHEET?.worksheets || [],
    };
  }

  function references(chart) {
    const series = chart.definition?.series || [];
    return series.length
      ? series.flatMap((entry) => [entry.values_ref, entry.categories_ref, entry.name_ref])
      : [chart.data_range, chart.label_range];
  }

  function sheetIndex(ctx, name) {
    return name ? ctx.sheets.findIndex((sheet) => sheet?.name?.toLowerCase() === name.toLowerCase()) : ctx.worksheet;
  }

  function rangesFor(ctx, chart) {
    let cells = 0;
    const ranges = new Map();
    for (const reference of references(chart)) {
      for (const token of data.parseAreas(reference)) {
        const range = data.parseSeriesRange(token);
        if (!range) return null;
        const index = sheetIndex(ctx, range.sheet);
        if (index < 0) continue;
        const { start, end } = range;
        const key = [index, start.row, start.col, end.row, end.col].join(":");
        if (ranges.has(key)) continue;
        cells += (end.row - start.row + 1) * (end.col - start.col + 1);
        if (cells > maxCells || ranges.size >= 64) return null;
        ranges.set(key, { index, start, end });
      }
    }
    return ranges;
  }

  async function readRange(ctx, range) {
    const { index, start, end } = range;
    const cells = {};
    for (let row = start.row; row <= end.row; row += 1000) {
      for (let col = start.col; col <= end.col; col += 256) {
        const reply = await defaults.SheetAPI.getRange(row, col, Math.min(row + 999, end.row), Math.min(col + 255, end.col), {
          sheetId: ctx.id, worksheetIndex: index,
        });
        if (!reply?.cells || reply.pending || reply.truncated || reply.complete === false) return null;
        Object.assign(cells, reply.cells);
      }
    }
    return cells;
  }

  function readCell(ctx, ranges, row, col, name) {
    const index = sheetIndex(ctx, name);
    const cells = ranges.get(index);
    const cell = cells?.get(row + "," + col);
    // Formatted numbers in a viewport may contain currency or thousands
    // separators; charts read the typed recalculation result.
    return cell?.typed?.t === "number" ? cell.typed.v : cell?.value ?? "";
  }

  async function refresh(ctx, revision) {
    while (defaults.pendingWrites?.has(ctx.id)) {
      await Promise.allSettled(defaults.pendingWrites.get(ctx.id));
      if (scheduled.get(ctx.grid)?.revision !== revision) return;
    }
    const layers = Array.from(ctx.body.querySelectorAll(".ss-chart-float")).filter((layer) => layer.__sheetChart);
    const requests = new Map();
    for (const layer of layers) {
      const chart = layer.__sheetChart;
      const ranges = rangesFor(ctx, chart);
      if (!ranges?.size) continue;
      const bySheet = new Map();
      try {
        for (const [key, range] of ranges) {
          if (!requests.has(key)) requests.set(key, await readRange(ctx, range));
          const result = requests.get(key);
          if (!result) throw new Error("Incomplete chart data");
          if (!bySheet.has(range.index)) bySheet.set(range.index, new Map());
          for (const [coord, value] of Object.entries(result)) bySheet.get(range.index).set(coord, value);
        }
      } catch (_) {
        continue;
      }
      const current = context();
      if (scheduled.get(ctx.grid)?.revision !== revision || current.id !== ctx.id ||
          current.body !== ctx.body || current.worksheet !== ctx.worksheet) return;
      snapshots.set(chart, {
        signature: JSON.stringify(references(chart)),
        read: (row, col, name) => readCell(ctx, bySheet, row, col, name),
      });
      // Updating only the plot keeps both the layer and its controls mounted.
      ctx.body.querySelectorAll(".ss-chart-float").forEach((mounted) => {
        if (mounted.__sheetChart === chart) mounted.__redrawSheetChart?.();
      });
    }
  }

  function schedule(sheetId) {
    const initial = context();
    if (!initial.grid || !initial.body || (sheetId != null && String(sheetId) !== initial.id)) return;
    const previous = scheduled.get(initial.grid);
    if (previous) clearTimeout(previous.timer);
    const revision = (previous?.revision || 0) + 1;
    const timer = setTimeout(function () {
      // Resolve the worksheet when the debounce fires. A gb-sheet-tab event
      // reaches this document listener before the shared window listener
      // updates the active worksheet, so capturing context synchronously
      // would read the previous tab and then reject the refresh after its
      // range reads as stale (#4252).
      const ctx = context();
      if (!ctx.body || (sheetId != null && String(sheetId) !== ctx.id)) return;
      void refresh(ctx, revision);
    }, debounceMs);
    scheduled.set(initial.grid, { revision, timer });
  }

  defaults.notifyChartDataChanged = schedule;
  window.SheetChartRefresh = {
    model: function (chart) {
      const snapshot = snapshots.get(chart);
      return snapshot?.signature === JSON.stringify(references(chart)) ? data.model(chart, snapshot.read) : null;
    },
  };
  document.addEventListener("gb-sheet-tab", function () {
    // Let the bubbling tab event finish updating the active worksheet first.
    setTimeout(function () { schedule(); }, 0);
  });
})();
