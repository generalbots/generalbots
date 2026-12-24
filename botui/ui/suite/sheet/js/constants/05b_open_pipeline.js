"use strict";

// #3701 — first-viewport open path for large workbooks.
//
// The server still sends the workbook model as JSON, but the grid no longer has
// to copy every cell into its cache before it can paint. This module materialises
// only the cells inside the current viewport (plus the grid's overscan), using
// the cache's clean-entry path so the #3702 eviction budget stays in force.
// Everything else is fetched as a bounded range when the user scrolls.
(function () {
  var D = window.SheetDefaults = window.SheetDefaults || {};
  var DEFAULT_ROWS = 60;
  var DEFAULT_COLS = 32;
  var MAX_PRIME_CELLS = 20000;

  function hasOwn(object, key) {
    return !!object && Object.prototype.hasOwnProperty.call(object, key);
  }

  function isRealId(id) {
    var value = String(id == null ? "" : id).trim();
    return value !== "" && value !== "current" && value !== "loading";
  }

  function worksheetAt(book, index) {
    if (!book) return null;
    if (book.data && typeof book.data === "object") return book;
    var list = book.worksheets;
    if (!Array.isArray(list) || !list.length) return null;
    var at = typeof index === "number" && index >= 0 ? Math.floor(index) : 0;
    return list[at] || list[0] || null;
  }

  function dataOf(source, index) {
    if (!source || typeof source !== "object" || Array.isArray(source)) return null;
    var worksheet = worksheetAt(source, index);
    if (worksheet && worksheet.data && typeof worksheet.data === "object") return worksheet.data;
    // A raw "row,col" map is also accepted (the /window response shape).
    return source;
  }

  function a1(row, col) {
    if (typeof D.colName === "function") return D.colName(col) + (row + 1);
    var n = col + 1;
    var text = "";
    while (n > 0) {
      var rem = (n - 1) % 26;
      text = String.fromCharCode(65 + rem) + text;
      n = Math.floor((n - 1) / 26);
    }
    return text + (row + 1);
  }

  function readCell(data, row, col) {
    var key = row + "," + col;
    if (hasOwn(data, key)) return { key: key, cell: data[key] };
    var ref = a1(row, col);
    if (hasOwn(data, ref)) return { key: key, cell: data[ref] };
    return null;
  }

  function clampSpan(start, end, limit) {
    var first = Math.max(0, Math.floor(start == null ? 0 : start));
    var last = Math.max(first + 1, Math.floor(end == null ? first + limit : end));
    if (last - first > limit) last = first + limit;
    return { start: first, end: last };
  }

  function parseA1Range(value) {
    var match = /^\s*\$?([A-Za-z]{1,3})\$?(\d+)\s*:\s*\$?([A-Za-z]{1,3})\$?(\d+)\s*$/.exec(String(value || ""));
    if (!match) return null;
    function column(letters) {
      var n = 0;
      var upper = letters.toUpperCase();
      for (var i = 0; i < upper.length; i += 1) n = n * 26 + (upper.charCodeAt(i) - 64);
      return n - 1;
    }
    var startCol = column(match[1]);
    var startRow = parseInt(match[2], 10) - 1;
    var endCol = column(match[3]);
    var endRow = parseInt(match[4], 10) - 1;
    if (startRow < 0 || startCol < 0 || endRow < startRow || endCol < startCol) return null;
    return { rows: { start: startRow, end: endRow + 1 }, cols: { start: startCol, end: endCol + 1 } };
  }

  function viewportOf(grid, options) {
    options = options || {};
    var explicit = options.range;
    if (explicit && typeof explicit === "object" && explicit.rows && explicit.cols) {
      return {
        rows: clampSpan(explicit.rows.start, explicit.rows.end, MAX_PRIME_CELLS),
        cols: clampSpan(explicit.cols.start, explicit.cols.end, MAX_PRIME_CELLS)
      };
    }
    if (explicit) {
      var parsed = parseA1Range(explicit);
      if (parsed) return { rows: clampSpan(parsed.rows.start, parsed.rows.end, MAX_PRIME_CELLS), cols: clampSpan(parsed.cols.start, parsed.cols.end, MAX_PRIME_CELLS) };
    }
    var rows = grid && typeof grid.visibleRowRange === "function" ? grid.visibleRowRange() : null;
    var cols = grid && typeof grid.visibleColRange === "function" ? grid.visibleColRange() : null;
    var rowsUnlaid = !rows || rows.end <= rows.start || (grid && grid.viewportHeight === 0);
    var colsUnlaid = !cols || cols.end <= cols.start || (grid && grid.viewportWidth === 0);
    if (rowsUnlaid) rows = { start: 0, end: DEFAULT_ROWS };
    if (colsUnlaid) cols = { start: 0, end: DEFAULT_COLS };
    return {
      rows: clampSpan(rows.start, rows.end, DEFAULT_ROWS + 2 * (D.OVERSCAN || 5)),
      cols: clampSpan(cols.start, cols.end, DEFAULT_COLS + 2)
    };
  }

  function rangeLabel(viewport) {
    return a1(viewport.rows.start, viewport.cols.start) + ":" + a1(viewport.rows.end - 1, viewport.cols.end - 1);
  }

  function applyCell(cache, key, cell) {
    if (cache && typeof cache.applyServer === "function") cache.applyServer(key, cell);
    else if (cache && typeof cache.set === "function") cache.set(key, cell);
  }

  // Materialise the intersection of the worksheet data and the viewport. The
  // lookup is O(visible cells), never O(all populated cells): a 50 MB workbook
  // with 250k populated cells still primes at most a screenful.
  function prime(source, grid, options) {
    options = options || {};
    var started = typeof Date !== "undefined" && Date.now ? Date.now() : 0;
    var index = options.worksheetIndex;
    if (index == null && grid && grid.instance && typeof grid.instance.worksheetIndex === "number") {
      index = grid.instance.worksheetIndex;
    }
    if (index == null) index = typeof D.WORKSHEET_INDEX === "number" ? D.WORKSHEET_INDEX : 0;
    index = Math.max(0, Math.floor(index));
    var data = dataOf(source, index);
    var viewport = viewportOf(grid, options);
    var cache = grid && grid.cells ? grid.cells : null;
    if (cache && typeof cache.clear === "function" && options.reset !== false) cache.clear();

    var materialized = 0;
    var scanned = 0;
    var rowCount = Math.max(0, viewport.rows.end - viewport.rows.start);
    var colCount = Math.max(0, viewport.cols.end - viewport.cols.start);
    var capped = rowCount * colCount > MAX_PRIME_CELLS;
    if (capped) {
      // A hostile or not-yet-laid-out viewport must not turn into a whole-grid
      // scan: keep a bounded rectangle and let later scrolls fetch the rest.
      colCount = Math.max(1, Math.floor(MAX_PRIME_CELLS / Math.max(1, rowCount)));
      viewport.cols.end = viewport.cols.start + colCount;
    }
    if (data && cache) {
      for (var row = viewport.rows.start; row < viewport.rows.end; row += 1) {
        for (var col = viewport.cols.start; col < viewport.cols.end; col += 1) {
          scanned += 1;
          var found = readCell(data, row, col);
          if (!found) continue;
          applyCell(cache, found.key, found.cell);
          materialized += 1;
        }
      }
    }
    var bytes = cache && typeof cache.bytes === "number" ? cache.bytes : 0;
    return {
      worksheetIndex: index,
      range: rangeLabel(viewport),
      viewport: viewport,
      scanned: scanned,
      materialized: materialized,
      area: rowCount * colCount,
      bytes: bytes,
      capped: capped,
      elapsedMs: started && typeof Date !== "undefined" && Date.now ? Date.now() - started : 0
    };
  }

  // #4690 — ask the save-status endpoint once per real workbook open so a
  // persisted marker is shown/reconciled after reload without a second fetch
  // from the boot and open passes. Scratch/local ids never reach the server.
  var openStatusRequests = Object.create(null);

  function refreshSaveStatus(sheetId, options) {
    options = options || {};
    var id = String(sheetId == null ? "" : sheetId).trim();
    if (!isRealId(id)) return Promise.resolve(null);
    if (typeof options.ownsOpen === "function" && !options.ownsOpen()) return Promise.resolve(null);
    var status = window.SheetSaveStatus;
    if (!status || typeof status.refresh !== "function") return Promise.resolve(null);
    var inst = options.instance || null;
    var scope = inst ? String(inst.windowId || "instance") : "global";
    var generation = inst && inst.openSeq != null ? String(inst.openSeq) : "";
    var key = scope + "|" + id + "|" + generation;
    var slot = inst || window;
    if (slot.__sheetSaveStatusRefreshKey === key) return Promise.resolve(null);
    if (openStatusRequests[key]) return openStatusRequests[key];
    slot.__sheetSaveStatusRefreshKey = key;
    var ctx = options.ctx || inst || null;
    if (!ctx && options.host) ctx = { body: options.host, inst: inst };
    var pending;
    try {
      pending = status.refresh(id, ctx);
    } catch (_) {
      if (slot.__sheetSaveStatusRefreshKey === key) slot.__sheetSaveStatusRefreshKey = null;
      return Promise.resolve(null);
    }
    var request = Promise.resolve(pending).catch(function () {
      if (slot.__sheetSaveStatusRefreshKey === key) slot.__sheetSaveStatusRefreshKey = null;
      return null;
    });
    openStatusRequests[key] = request;
    request.then(function () {
      if (openStatusRequests[key] === request) delete openStatusRequests[key];
    });
    return request;
  }

  function tokenHeader() {
    var token = "";
    try {
      // The HttpOnly cookie is the normal credential; attach a bearer only when
      // the host exposes a readable token (embedded/legacy shells).
      if (typeof window.getGBAccessToken === "function") token = window.getGBAccessToken() || "";
    } catch (_) {
      token = "";
    }
    return token ? { Authorization: "Bearer " + token } : {};
  }

  function gridFor(instance, options) {
    var grid = (options && options.grid) || (instance && instance.grid) || window.SheetVirtualGrid || null;
    if (!grid && instance && typeof D.createVirtualGrid === "function") {
      grid = D.createVirtualGrid();
      grid.instance = instance;
      instance.grid = grid;
    }
    return grid;
  }

  // A /window reply must never repaint over a workbook that /load has already
  // bound: that would clear the cache the full open just primed and could drop
  // a local edit made in the meantime. An instance whose loadedSheet was reset
  // by loadSheet is still waiting, so a same-id reopen keeps its preview.
  function hasLoadedWorkbook(instance, sheetId) {
    var wanted = String(sheetId == null ? "" : sheetId);
    if (!wanted) return false;
    var loaded = instance ? instance.loadedSheet : window.__LOADED_SHEET;
    return !!loaded && String(loaded.id == null ? "" : loaded.id) === wanted;
  }

  // loadSheet replaces #sheet-content with a loading placeholder, which
  // detaches the previous grid root. A root that exists but is no longer in the
  // host cannot paint, so the bounded preview has to mount a fresh grid.
  function isMounted(grid, host) {
    return !!(grid && grid.root && host && grid.root.parentNode === host);
  }

  // True when the supplied model (or bounded first-viewport response) already
  // contains every cell of the current first viewport. The grid can skip its
  // initial /range or /window request and paint the supplied tile directly.
  function coversFirstViewport(sheet, grid, options) {
    options = options || {};
    if (!sheet || typeof sheet !== "object") return false;
    var viewport = viewportOf(grid, options);
    var index = options.worksheetIndex;
    if (index == null && options.worksheetIndex == null) {
      index = grid && grid.instance && typeof grid.instance.worksheetIndex === "number"
        ? grid.instance.worksheetIndex : 0;
    }
    if (index == null) index = 0;
    index = Math.max(0, Math.floor(index));
    var meta = sheet.first_viewport || sheet.firstViewport || null;
    if (!meta || typeof meta !== "object") {
      // A full workbook model carries every cell (sparse blanks are real too).
      return Array.isArray(sheet.worksheets) && sheet.worksheets.length > 0;
    }
    if (meta.worksheet != null && Number(meta.worksheet) !== index) return false;
    // A pending tile stopped on the server scan budget: it must be fetched
    // again, never treated as covering the first viewport.
    if (meta.pending === true || meta.status === "pending" ||
        sheet.pending === true || sheet.status === "pending") return false;
    var range = meta.range;
    if (!range || typeof range !== "object") {
      var continuation = meta.continuation && typeof meta.continuation === "object"
        ? meta.continuation : {};
      range = {
        start_row: 0,
        start_col: 0,
        end_row: continuation.next_row != null
          ? Math.max(0, Number(continuation.next_row) - 1)
          : (meta.complete ? MAX_PRIME_CELLS : DEFAULT_ROWS - 1),
        end_col: continuation.next_col != null
          ? Math.max(0, Number(continuation.next_col) - 1)
          : (meta.complete ? MAX_PRIME_CELLS : DEFAULT_COLS - 1)
      };
    }
    var startRow = Number(range.start_row) || 0;
    var startCol = Number(range.start_col) || 0;
    var endRow = Number(range.end_row);
    var endCol = Number(range.end_col);
    if (!Number.isFinite(endRow)) endRow = startRow + DEFAULT_ROWS - 1;
    if (!Number.isFinite(endCol)) endCol = startCol + DEFAULT_COLS - 1;
    return viewport.rows.start >= startRow && viewport.rows.end <= endRow + 1 &&
      viewport.cols.start >= startCol && viewport.cols.end <= endCol + 1;
  }

  function geometryQuery(grid, options) {
    if (!window.SheetViewportGeometry ||
        typeof window.SheetViewportGeometry.queryString !== "function") return "";
    return window.SheetViewportGeometry.queryString(grid, {
      viewportWidth: options.viewportWidth,
      viewportHeight: options.viewportHeight,
      zoom: options.zoom,
      scrollX: options.scrollX,
      scrollY: options.scrollY,
      host: options.host,
      hitPoint: options.hitPoint
    });
  }

  function consumeViewportGeometry(grid, body, sheetId, index) {
    if (!window.SheetViewportGeometry) return null;
    if (!grid || typeof grid !== "object") return null;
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
      worksheetIndex: index
    });
  }

  // Fetch just the first viewport. The caller keeps its whole-workbook read in
  // flight; this shows populated cells as soon as the bounded window answers.
  // A stale open (or a scratch/unsaved id) never paints.
  function fetchFirstViewport(sheetId, options) {
    options = options || {};
    if (!isRealId(sheetId)) return Promise.resolve(null);
    var instance = options.instance || null;
    var grid = gridFor(instance, options);
    if (!grid) return Promise.resolve(null);
    var index = options.worksheetIndex == null ? 0 : options.worksheetIndex;
    var viewport = viewportOf(grid, options);
    var range = options.rangeLabel || rangeLabel(viewport);
    var geometryParams = geometryQuery(grid, options);
    var url = "/api/sheet/" + encodeURIComponent(String(sheetId)) +
      "/window?range=" + encodeURIComponent(range) +
      "&sheet=" + encodeURIComponent(String(index)) +
      (geometryParams ? "&" + geometryParams : "");
    var fetcher = typeof fetch === "function" ? fetch : (window.fetch || null);
    if (!fetcher) return Promise.resolve(null);
    return fetcher(url, { method: "GET", headers: tokenHeader(), credentials: "same-origin" })
      .then(function (response) {
        if (!response || response.ok === false) return null;
        return response.json();
      })
      .then(function (body) {
        if (!body || typeof body !== "object" || !body.cells || typeof body.cells !== "object") return null;
        if (typeof options.ownsOpen === "function" && !options.ownsOpen()) return null;
        if (hasLoadedWorkbook(instance, sheetId)) return null;
        var host = options.host || null;
        if (host && !isMounted(grid, host) && typeof grid.init === "function") {
          // The loading placeholder owns the host until the first tile paints.
          host.innerHTML = "";
          grid.skipFirstRange = true;
          grid.init(host);
        }
        var geometry = consumeViewportGeometry(grid, body, sheetId, index);
        var metrics = prime(body.cells, grid, {
          worksheetIndex: index,
          reset: true,
          range: options.primeRange || null
        });
        grid.requestSeq = (grid.requestSeq || 0) + 1;
        grid.lastRenderedRange = null;
        if (typeof grid.render === "function") grid.render();
        var evidence = {
          id: String(sheetId),
          worksheetIndex: index,
          range: metrics.range,
          cells: metrics.materialized,
          bytes: metrics.bytes,
          elapsedMs: metrics.elapsedMs,
          source: "window",
          geometry: geometry
            ? window.SheetViewportGeometry.summary(geometry)
            : { applied: false },
          at: typeof Date !== "undefined" && Date.now ? Date.now() : 0
        };
        window.__SHEET_FIRST_PAINT = evidence;
        if (instance) instance.firstPaint = evidence;
        if (typeof options.onPainted === "function") options.onPainted(evidence);
        return evidence;
      })
      .catch(function () { return null; });
  }

  var api = {
    MAX_PRIME_CELLS: MAX_PRIME_CELLS,
    prime: prime,
    viewportOf: viewportOf,
    rangeLabel: rangeLabel,
    parseA1Range: parseA1Range,
    coversFirstViewport: coversFirstViewport,
    fetchFirstViewport: fetchFirstViewport,
    refreshSaveStatus: refreshSaveStatus
  };
  D.SheetOpenPipeline = api;
  window.SheetOpenPipeline = api;
})();
