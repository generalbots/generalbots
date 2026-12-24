"use strict";

(function () {
  var D = window.SheetDefaults;
  if (!D) return;

  var MAX_ENTRIES = 40;
  var MAX_ROWS = 1000;
  var MAX_COLS = 256;

  var cache = new Map();
  var maxBytes = D.CELL_CACHE_MAX_BYTES || 1024 * 1024;
  var retainedBytes = 0;
  var scope = sessionScope();
  var installed = false;

  function ctxOf(ctx) {
    if (ctx && typeof ctx === "object" &&
        (ctx.sheetId || ctx.windowId || ctx.host || ctx.body || ctx.cells)) return ctx;
    return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
  }

  function sheetIdFor(ctx) {
    if (ctx && ctx.sheetId) return ctx.sheetId;
    var inst = ctxOf(ctx);
    if (inst) {
      if (inst.loadedSheet && inst.loadedSheet.id) return inst.loadedSheet.id;
      if (inst.sheetId) return inst.sheetId;
    }
    return D.currentSheetId ? D.currentSheetId(ctx || inst) : "current";
  }

  function wsIndexFor(ctx) {
    if (ctx && typeof ctx.worksheetIndex === "number") return ctx.worksheetIndex;
    var inst = ctxOf(ctx);
    if (inst && typeof inst.worksheetIndex === "number") return inst.worksheetIndex;
    return typeof D.WORKSHEET_INDEX === "number" ? D.WORKSHEET_INDEX : 0;
  }

  function sessionScope() {
    return D.cellCacheSessionScope ? D.cellCacheSessionScope() : "";
  }

  function syncScope() {
    var current = sessionScope();
    if (current === scope) return;
    cache.clear();
    retainedBytes = 0;
    scope = current;
  }

  function remove(key) {
    var entry = cache.get(key);
    if (!entry) return;
    retainedBytes -= entry.bytes;
    cache.delete(key);
  }

  function touch(key, entry) {
    remove(key);
    if (entry.bytes > maxBytes) return;
    cache.set(key, entry);
    retainedBytes += entry.bytes;
    while (cache.size > MAX_ENTRIES || retainedBytes > maxBytes) {
      remove(cache.keys().next().value);
    }
  }

  function windowBytes(cells, key) {
    if (!D.cellByteSize) return Infinity;
    var bytes = 64 + key.length * 2;
    for (var coord of Object.keys(cells)) {
      bytes += 2 * coord.length + D.cellByteSize(cells[coord]);
      if (bytes > maxBytes) break;
    }
    return bytes;
  }

  function parseA1(ref) {
    var m = /^([A-Za-z]{1,3})([0-9]+)$/.exec(String(ref || "").trim());
    if (!m) return null;
    var letters = m[1].toUpperCase();
    var col = 0;
    for (var i = 0; i < letters.length; i++) col = col * 26 + (letters.charCodeAt(i) - 64);
    var row = parseInt(m[2], 10) - 1;
    if (!Number.isFinite(col) || !Number.isFinite(row) || col < 1 || row < 0) return null;
    return { row: row, col: col - 1 };
  }

  function withinBudget(range) {
    var parts = String(range || "").split(":");
    if (parts.length !== 2) return false;
    var a = parseA1(parts[0]);
    var b = parseA1(parts[1]);
    if (!a || !b || a.row > b.row || a.col > b.col) return false;
    return ((b.row - a.row + 1) <= MAX_ROWS && (b.col - a.col + 1) <= MAX_COLS);
  }

  function normalizeContinuation(value) {
    if (!value || typeof value !== "object") return null;
    var nextRow = value.next_row != null ? Number(value.next_row) : value.nextRow;
    var nextCol = value.next_col != null ? Number(value.next_col) : value.nextCol;
    return {
      next_row: Number.isFinite(nextRow) ? nextRow : null,
      next_col: Number.isFinite(nextCol) ? nextCol : null
    };
  }

  function windowMetadata(body) {
    var pending = body.pending === true || body.status === "pending";
    var partial = body.status === "partial";
    var truncated = body.truncated === true || body.complete === false || pending || partial;
    var complete = typeof body.complete === "boolean"
      ? (body.complete && !pending && !body.truncated)
      : (!truncated && !pending);
    var continuation = normalizeContinuation(body.continuation);
    var status = typeof body.status === "string" && body.status
      ? body.status
      : (pending ? "pending" : (truncated ? "partial" : "complete"));
    return {
      complete: complete,
      truncated: truncated || !complete,
      pending: pending,
      continuation: continuation,
      status: status
    };
  }

  function withWindowMeta(base, meta) {
    return {
      cells: base.cells,
      version: base.version,
      range: base.range,
      worksheet: base.worksheet,
      etag: base.etag,
      complete: meta.complete,
      truncated: meta.truncated,
      pending: meta.pending,
      continuation: meta.continuation,
      status: meta.status,
      viewport_geometry: base.viewport_geometry || null,
      fromCache: !!base.fromCache
    };
  }

  function gridForCtx(ctx) {
    if (ctx && ctx.grid) return ctx.grid;
    var inst = ctxOf(ctx);
    if (inst && inst.grid) return inst.grid;
    return window.SheetVirtualGrid || (D.virtualGrid || null);
  }

  function geometryQueryFor(grid) {
    if (!grid || !window.SheetViewportGeometry ||
        typeof window.SheetViewportGeometry.queryString !== "function") return "";
    return window.SheetViewportGeometry.queryString(grid, {
      viewportWidth: grid.viewportWidth,
      viewportHeight: grid.viewportHeight,
      zoom: grid.zoom,
      scrollX: grid.scrollLeft,
      scrollY: grid.scrollTop
    });
  }

  function consumeGeometry(grid, body, sheetId, ws) {
    if (!grid || !window.SheetViewportGeometry) return null;
    if (!body || !body.viewport_geometry) {
      if (typeof window.SheetViewportGeometry.clear === "function") {
        window.SheetViewportGeometry.clear(grid);
      }
      return null;
    }
    var scope = typeof grid.currentCacheScope === "function"
      ? grid.currentCacheScope() : null;
    return window.SheetViewportGeometry.apply(grid, body.viewport_geometry, {
      scope: scope,
      sheetId: sheetId,
      worksheetIndex: ws
    });
  }

  function getWindow(range, ctx) {
    try {
      syncScope();
      var issuedScope = scope;
      var normalized = String(range || "").trim().toUpperCase();
      if (!withinBudget(normalized)) return Promise.resolve(null);
      var sheetId = sheetIdFor(ctx);
      if (!sheetId) return Promise.resolve(null);
      // The unsaved "current" scratch workbook has no server session, so
      // `/window` 404s; leave it to the original `/api/sheet/range` call,
      // which serves the scratch workbook in memory.
      if (typeof D.isRealSheetId === "function" && !D.isRealSheetId(sheetId)) {
        return Promise.resolve(null);
      }
      var ws = wsIndexFor(ctx);
      var grid = gridForCtx(ctx);
      var key = String(sheetId) + "|" + ws + "|" + normalized;
      var prior = cache.get(key);
      var headers = {};
      if (prior && prior.etag) headers["If-None-Match"] = prior.etag;
      var geometryParams = geometryQueryFor(grid);
      var url = "/api/sheet/" + encodeURIComponent(String(sheetId)) +
        "/window?range=" + encodeURIComponent(normalized) +
        "&sheet=" + encodeURIComponent(String(ws)) +
        (geometryParams ? "&" + geometryParams : "");

      return fetch(url, { method: "GET", headers: headers })
        .then(function (response) {
          if (issuedScope !== sessionScope()) return null;
          if (response && response.status === 304) {
            if (prior && prior.pending) {
              remove(key);
              return null;
            }
            if (prior && prior.cells) {
              touch(key, prior);
              return withWindowMeta({
                cells: prior.cells,
                version: prior.version,
                range: prior.range,
                worksheet: prior.worksheet,
                etag: prior.etag,
                fromCache: true
              }, prior);
            }
            return null;
          }
          if (!response || !response.ok) return null;
          var etag = (response.headers && typeof response.headers.get === "function")
            ? response.headers.get("etag") : null;
          return response.json().then(function (body) {
            if (issuedScope !== sessionScope() || !body || typeof body !== "object") return null;
            var cells = (body.cells && typeof body.cells === "object" && !Array.isArray(body.cells))
              ? body.cells : null;
            if (!cells) return null;
            var meta = windowMetadata(body);
            var geometry = consumeGeometry(grid, body, sheetId, ws);
            var entry = {
              cells: cells,
              bytes: windowBytes(cells, key),
              version: (typeof body.version === "number") ? body.version : null,
              range: (typeof body.range === "string") ? body.range : normalized,
              worksheet: ws,
              etag: (typeof etag === "string" && etag) ? etag : null,
              complete: meta.complete,
              truncated: meta.truncated,
              pending: meta.pending,
              continuation: meta.continuation,
              status: meta.status
            };
            // A pending tile is retried, never cached: retaining it with its
            // ETag would make the retry answer 304 from the partial copy. An
            // incomplete/empty tile is likewise not evidence that the region
            // is blank.
            if (meta.pending || (!meta.complete && Object.keys(cells).length === 0)) {
              remove(key);
            } else {
              touch(key, entry);
            }
            return withWindowMeta({
              cells: cells,
              version: entry.version,
              range: entry.range,
              worksheet: ws,
              etag: entry.etag,
              viewport_geometry: geometry,
              fromCache: false
            }, meta);
          });
        })
        .catch(function (err) { return null; });
    } catch (err) {
      return Promise.resolve(null);
    }
  }

  function invalidate(ctx) {
    try {
      syncScope();
      var sheetId = sheetIdFor(ctx);
      var ws = wsIndexFor(ctx);
      var prefix = String(sheetId) + "|" + ws + "|";
      var keys = Array.from(cache.keys());
      for (var i = 0; i < keys.length; i++) {
        if (keys[i].indexOf(prefix) === 0) remove(keys[i]);
      }
    } catch (err) {   }
  }

  function installPrefetch() {
    if (installed) return true;
    var api = D.SheetAPI;
    if (!api || typeof api.getRange !== "function") return false;
    if (api.getRange.__gbWindowPrefetch) { installed = true; return true; }
    var original = api.getRange;
    var wrapped = function (startRow, startCol, endRow, endCol, ctx) {
      var colName = D.colName;
      if (typeof colName !== "function" ||
          !Number.isFinite(startRow) || !Number.isFinite(startCol) ||
          !Number.isFinite(endRow) || !Number.isFinite(endCol) ||
          startRow > endRow || startCol > endCol) {
        return original.call(api, startRow, startCol, endRow, endCol, ctx);
      }
      var range = colName(startCol) + (startRow + 1) + ":" + colName(endCol) + (endRow + 1);
      var issuedScope = sessionScope();
      return getWindow(range, ctx).then(function (res) {
        if (issuedScope !== sessionScope()) throw new Error("sheet session changed");
        if (res && res.cells && typeof res.cells === "object") {
          return {
            cells: res.cells,
            complete: res.complete,
            truncated: res.truncated,
            pending: res.pending,
            continuation: res.continuation,
            status: res.status,
            viewport_geometry: res.viewport_geometry || null
          };
        }
        return original.call(api, startRow, startCol, endRow, endCol, ctx);
      });
    };
    wrapped.__gbWindowPrefetch = true;
    api.getRange = wrapped;
    installed = true;
    return true;
  }

  window.SheetWindowCache = {
    getWindow: getWindow,
    invalidate: invalidate,
    installPrefetch: installPrefetch,
    ensureInstalled: installPrefetch,
    cacheSize: function () { syncScope(); return cache.size; },
    cacheBytes: function () { syncScope(); return retainedBytes; }
  };

  if (typeof window.addEventListener === "function") {
    window.addEventListener("gb:session:ready", syncScope);
    window.addEventListener("gb:session:cleared", syncScope);
  }
  installPrefetch();
})();
