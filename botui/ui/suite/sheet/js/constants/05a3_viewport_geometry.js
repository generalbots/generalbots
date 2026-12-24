"use strict";

/*
 * #4712 — bounded consumer for the additive `/api/sheet/:id/window`
 * `viewport_geometry` payload.
 *
 * The server exposes exact zoom/frozen/scroll bands, cell bounds and optional
 * hit mapping from the pure botooxml viewport renderer. The sheet UI keeps its
 * existing DOM grid as the fallback; when a valid geometry reply arrives the
 * open pipeline applies it to the grid and can map viewport points back to
 * cells without trusting unbounded payloads.
 */
(function (root) {
  var MAX_ROWS = 256;
  var MAX_COLS = 160;
  var MAX_CELLS = 30000;
  var MAX_ALLOCATED = 40000;
  var MAX_FROZEN = 64;
  var MAX_EXCEL_ROWS = 1048576;
  var MAX_EXCEL_COLS = 16384;
  var MIN_ZOOM = 0.1;
  var MAX_ZOOM = 8;

  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }

  function finite(value) {
    return typeof value === "number" && isFinite(value);
  }

  function positive(value) {
    return finite(value) && value > 0;
  }

  function nonNegative(value) {
    return finite(value) && value >= 0;
  }

  function integerIn(value, min, max) {
    return finite(value) && Math.floor(value) === value &&
      value >= min && value <= max;
  }

  function normalizedNumber(value) {
    return String(Math.round(value * 1000) / 1000);
  }

  function normalizeRowBand(raw) {
    if (!isObject(raw) || !integerIn(raw.row, 0, MAX_EXCEL_ROWS - 1)) return null;
    if (!finite(raw.top_css_px) || !positive(raw.height_css_px) ||
        typeof raw.frozen !== "boolean") return null;
    return {
      row: raw.row,
      top_css_px: raw.top_css_px,
      height_css_px: raw.height_css_px,
      frozen: raw.frozen
    };
  }

  function normalizeColBand(raw) {
    if (!isObject(raw) || !integerIn(raw.col, 0, MAX_EXCEL_COLS - 1)) return null;
    if (!finite(raw.left_css_px) || !positive(raw.width_css_px) ||
        typeof raw.frozen !== "boolean") return null;
    return {
      col: raw.col,
      left_css_px: raw.left_css_px,
      width_css_px: raw.width_css_px,
      frozen: raw.frozen
    };
  }

  function normalizeSpan(raw) {
    if (raw === undefined || raw === null) return null;
    if (!isObject(raw) || !integerIn(raw.rows, 1, MAX_EXCEL_ROWS) ||
        !integerIn(raw.cols, 1, MAX_EXCEL_COLS)) return undefined;
    return { rows: raw.rows, cols: raw.cols };
  }

  function normalizeCell(raw) {
    if (!isObject(raw) || !integerIn(raw.row, 0, MAX_EXCEL_ROWS - 1) ||
        !integerIn(raw.col, 0, MAX_EXCEL_COLS - 1)) return null;
    if (typeof raw.display_value !== "string" || raw.display_value.length > 65536 ||
        typeof raw.formula_fresh !== "boolean") return null;
    if (raw.verified_value !== undefined && raw.verified_value !== null &&
        typeof raw.verified_value !== "string") return null;
    var bounds = raw.bounds_css_px;
    if (!isObject(bounds) || !finite(bounds.x_css_px) || !finite(bounds.y_css_px) ||
        !positive(bounds.width_css_px) || !positive(bounds.height_css_px)) return null;
    var span = normalizeSpan(raw.merged_span);
    if (span === undefined) return null;
    if (typeof raw.frozen_row !== "boolean" || typeof raw.frozen_col !== "boolean") return null;
    return {
      row: raw.row,
      col: raw.col,
      display_value: raw.display_value,
      formula_fresh: raw.formula_fresh,
      verified_value: raw.verified_value == null ? null : raw.verified_value,
      bounds_css_px: {
        x_css_px: bounds.x_css_px,
        y_css_px: bounds.y_css_px,
        width_css_px: bounds.width_css_px,
        height_css_px: bounds.height_css_px
      },
      merged_span: span,
      frozen_row: raw.frozen_row,
      frozen_col: raw.frozen_col
    };
  }

  function normalizeCellRef(raw) {
    if (!isObject(raw) || !integerIn(raw.row, 0, MAX_EXCEL_ROWS - 1) ||
        !integerIn(raw.col, 0, MAX_EXCEL_COLS - 1)) return null;
    return { row: raw.row, col: raw.col };
  }

  function normalizeHit(raw) {
    if (!isObject(raw) || !integerIn(raw.row, 0, MAX_EXCEL_ROWS - 1) ||
        !integerIn(raw.col, 0, MAX_EXCEL_COLS - 1)) return null;
    if (typeof raw.frozen_row !== "boolean" || typeof raw.frozen_col !== "boolean" ||
        typeof raw.writable !== "boolean") return null;
    var anchor = null;
    if (raw.merged_anchor !== undefined && raw.merged_anchor !== null) {
      anchor = normalizeCellRef(raw.merged_anchor);
      if (!anchor) return null;
    }
    return {
      row: raw.row,
      col: raw.col,
      frozen_row: raw.frozen_row,
      frozen_col: raw.frozen_col,
      merged_anchor: anchor,
      writable: raw.writable
    };
  }

  function normalize(raw) {
    if (!isObject(raw)) return null;
    if (!positive(raw.width_css_px) || !positive(raw.height_css_px) ||
        !nonNegative(raw.scroll_x_css_px) || !nonNegative(raw.scroll_y_css_px)) return null;
    if (!finite(raw.zoom) || raw.zoom < MIN_ZOOM || raw.zoom > MAX_ZOOM) return null;
    if (!integerIn(raw.frozen_rows, 0, MAX_FROZEN) ||
        !integerIn(raw.frozen_cols, 0, MAX_FROZEN)) return null;
    if (!nonNegative(raw.frozen_height_css_px) ||
        !nonNegative(raw.frozen_width_css_px)) return null;
    if (!Array.isArray(raw.rows) || raw.rows.length === 0 || raw.rows.length > MAX_ROWS ||
        !Array.isArray(raw.cols) || raw.cols.length === 0 || raw.cols.length > MAX_COLS ||
        !Array.isArray(raw.cells) || raw.cells.length > MAX_CELLS) return null;
    if (!integerIn(raw.allocated_cells, 0, MAX_ALLOCATED)) return null;

    var rows = [];
    var rowMap = Object.create(null);
    for (var i = 0; i < raw.rows.length; i += 1) {
      var row = normalizeRowBand(raw.rows[i]);
      if (!row || rowMap[row.row]) return null;
      rowMap[row.row] = row;
      rows.push(row);
    }
    var cols = [];
    var colMap = Object.create(null);
    for (var j = 0; j < raw.cols.length; j += 1) {
      var col = normalizeColBand(raw.cols[j]);
      if (!col || colMap[col.col]) return null;
      colMap[col.col] = col;
      cols.push(col);
    }
    var cells = [];
    var cellMap = Object.create(null);
    var merged = [];
    for (var k = 0; k < raw.cells.length; k += 1) {
      var cell = normalizeCell(raw.cells[k]);
      if (!cell) return null;
      var key = cell.row + "," + cell.col;
      if (cellMap[key]) return null;
      cellMap[key] = cell;
      cells.push(cell);
      if (cell.merged_span) merged.push(cell);
    }
    var hit = null;
    if (raw.hit !== undefined && raw.hit !== null) {
      hit = normalizeHit(raw.hit);
      if (!hit) return null;
    }

    function cellAt(row, col) {
      return cellMap[String(row) + "," + String(col)] || null;
    }

    function hitTest(x, y) {
      if (!finite(x) || !finite(y)) return null;
      var rowBand = null;
      for (var r = 0; r < rows.length; r += 1) {
        var band = rows[r];
        if (y >= band.top_css_px && y < band.top_css_px + band.height_css_px) {
          rowBand = band;
          break;
        }
      }
      if (!rowBand) return null;
      var colBand = null;
      for (var c = 0; c < cols.length; c += 1) {
        var cb = cols[c];
        if (x >= cb.left_css_px && x < cb.left_css_px + cb.width_css_px) {
          colBand = cb;
          break;
        }
      }
      if (!colBand) return null;
      var anchor = null;
      for (var m = 0; m < merged.length; m += 1) {
        var candidate = merged[m];
        var b = candidate.bounds_css_px;
        if (x >= b.x_css_px && x < b.x_css_px + b.width_css_px &&
            y >= b.y_css_px && y < b.y_css_px + b.height_css_px) {
          if (candidate.row !== rowBand.row || candidate.col !== colBand.col) {
            anchor = { row: candidate.row, col: candidate.col };
          }
          break;
        }
      }
      return {
        row: rowBand.row,
        col: colBand.col,
        frozen_row: rowBand.frozen,
        frozen_col: colBand.frozen,
        merged_anchor: anchor,
        writable: !anchor
      };
    }

    return {
      width_css_px: raw.width_css_px,
      height_css_px: raw.height_css_px,
      scroll_x_css_px: raw.scroll_x_css_px,
      scroll_y_css_px: raw.scroll_y_css_px,
      zoom: raw.zoom,
      font_family: typeof raw.font_family === "string" ? raw.font_family : "",
      font_size_css_px: positive(raw.font_size_css_px) ? raw.font_size_css_px : 0,
      frozen_rows: raw.frozen_rows,
      frozen_cols: raw.frozen_cols,
      frozen_height_css_px: raw.frozen_height_css_px,
      frozen_width_css_px: raw.frozen_width_css_px,
      rows: rows,
      cols: cols,
      cells: cells,
      allocated_cells: raw.allocated_cells,
      hit: hit,
      cellAt: cellAt,
      hitTest: hitTest
    };
  }

  function clear(grid) {
    if (!grid || typeof grid !== "object") return;
    grid.viewportGeometry = null;
    grid.viewportGeometryScope = null;
    grid.viewportGeometrySheetId = null;
    grid.viewportGeometryWorksheet = null;
    grid.viewportFrozenRows = null;
    grid.viewportFrozenCols = null;
    grid.viewportScrollX = null;
    grid.viewportScrollY = null;
    grid.viewportHitTest = null;
    grid.viewportCellAt = null;
  }

  function active(grid) {
    if (!grid || !grid.viewportGeometry) return null;
    if (grid.viewportGeometryScope &&
        typeof grid.currentCacheScope === "function" &&
        grid.currentCacheScope() !== grid.viewportGeometryScope) return null;
    return grid.viewportGeometry;
  }

  function apply(grid, raw, options) {
    if (!grid || typeof grid !== "object") return null;
    options = options || {};
    var geometry = normalize(raw);
    if (!geometry) {
      clear(grid);
      return null;
    }
    if (options.scope &&
        typeof grid.currentCacheScope === "function" &&
        grid.currentCacheScope() !== options.scope) return null;
    if (positive(grid.totalRows) && geometry.frozen_rows > grid.totalRows) {
      clear(grid);
      return null;
    }
    if (positive(grid.totalCols) && geometry.frozen_cols > grid.totalCols) {
      clear(grid);
      return null;
    }
    grid.viewportGeometry = geometry;
    grid.viewportGeometryScope = options.scope || null;
    grid.viewportGeometrySheetId = options.sheetId == null ? null : String(options.sheetId);
    grid.viewportGeometryWorksheet = options.worksheetIndex == null
      ? null : Number(options.worksheetIndex);
    grid.zoom = geometry.zoom;
    grid.viewportFrozenRows = geometry.frozen_rows;
    grid.viewportFrozenCols = geometry.frozen_cols;
    grid.viewportScrollX = geometry.scroll_x_css_px;
    grid.viewportScrollY = geometry.scroll_y_css_px;
    grid.viewportHitTest = function (x, y) { return geometry.hitTest(x, y); };
    grid.viewportCellAt = function (row, col) { return geometry.cellAt(row, col); };
    return geometry;
  }

  function frozenCounts(grid) {
    var geometry = active(grid);
    if (!geometry) return null;
    return { rows: geometry.frozen_rows, cols: geometry.frozen_cols };
  }

  function summary(geometry) {
    if (!geometry) return null;
    var hit = geometry.hit ? geometry.hit : null;
    return {
      applied: true,
      zoom: geometry.zoom,
      frozen_rows: geometry.frozen_rows,
      frozen_cols: geometry.frozen_cols,
      scroll_x_css_px: geometry.scroll_x_css_px,
      scroll_y_css_px: geometry.scroll_y_css_px,
      rows: geometry.rows.length,
      cols: geometry.cols.length,
      cells: geometry.cells.length,
      hit: hit ? {
        row: hit.row,
        col: hit.col,
        frozen_row: hit.frozen_row,
        frozen_col: hit.frozen_col,
        writable: hit.writable
      } : null
    };
  }

  function queryString(grid, options) {
    options = options || {};
    var width = options.viewportWidth;
    if (!positive(width) && grid) width = grid.viewportWidth;
    if (!positive(width) && options.host) width = options.host.clientWidth;
    if (!positive(width)) return "";
    var height = options.viewportHeight;
    if (!positive(height) && grid) height = grid.viewportHeight;
    if (!positive(height) && options.host) height = options.host.clientHeight;
    if (!positive(height)) return "";
    var zoom = options.zoom;
    if (zoom === undefined || zoom === null) {
      zoom = grid && grid.zoom !== undefined && grid.zoom !== null ? grid.zoom : 1;
    }
    if (!finite(zoom) || zoom < MIN_ZOOM || zoom > MAX_ZOOM) return "";
    var scrollX = options.scrollX;
    if (scrollX === undefined || scrollX === null) {
      scrollX = grid && finite(grid.scrollLeft) ? Math.max(0, grid.scrollLeft) : 0;
    }
    var scrollY = options.scrollY;
    if (scrollY === undefined || scrollY === null) {
      scrollY = grid && finite(grid.scrollTop) ? Math.max(0, grid.scrollTop) : 0;
    }
    if (!nonNegative(scrollX) || !nonNegative(scrollY)) return "";
    var parts = [
      "viewport_width=" + normalizedNumber(width),
      "viewport_height=" + normalizedNumber(height),
      "zoom=" + normalizedNumber(zoom),
      "scroll_x=" + normalizedNumber(scrollX),
      "scroll_y=" + normalizedNumber(scrollY)
    ];
    var hit = options.hitPoint;
    if (isObject(hit) && finite(hit.x_css_px) && finite(hit.y_css_px)) {
      parts.push("hit_x=" + normalizedNumber(hit.x_css_px));
      parts.push("hit_y=" + normalizedNumber(hit.y_css_px));
    }
    return parts.join("&");
  }

  var api = {
    MAX_ROWS: MAX_ROWS,
    MAX_COLS: MAX_COLS,
    MAX_CELLS: MAX_CELLS,
    normalize: normalize,
    clear: clear,
    active: active,
    apply: apply,
    frozenCounts: frozenCounts,
    summary: summary,
    queryString: queryString
  };

  root.SheetViewportGeometry = api;
})(typeof window !== "undefined" ? window : globalThis);
