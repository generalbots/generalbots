"use strict";

(function () {
  let dialogSeq = 0;

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    if (window.i18n && window.i18n.tOr) return window.i18n.tOr(key, fallback, params);
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    return fallback;
  }

  function activeGrid() {
    return window.SheetVirtualGrid || null;
  }

  function sheetId() {
    try {
      if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
        const id = window.SheetCore.currentSheetId();
        if (id) return String(id);
      }
    } catch (_) {   }
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return String(window.__LOADED_SHEET.id);
    return "current";
  }

  function storageKey() {
    return "gb-sheet-structured:" + sheetId();
  }

  function emptyState() {
    return { sparklines: [], slicers: [], scenarios: [], localOnly: true };
  }

  function state() {
    try {
      const raw = localStorage.getItem(storageKey());
      if (!raw) return emptyState();
      const parsed = JSON.parse(raw);
      const base = emptyState();
      ["sparklines", "slicers", "scenarios"].forEach(function (name) {
        if (Array.isArray(parsed[name])) base[name] = parsed[name];
      });
      return base;
    } catch (_) {
      return emptyState();
    }
  }

  function save(next) {
    try {
      localStorage.setItem(storageKey(), JSON.stringify(next));
      return true;
    } catch (_) {
      return false;
    }
  }

  function mutate(fn) {
    const current = state();
    const result = fn(current);
    save(current);
    return result;
  }

  function parseRef(ref) {
    if (window.SheetChartingData && window.SheetChartingData.parseRef) {
      return window.SheetChartingData.parseRef(ref);
    }
    if (typeof ref !== "string") return null;
    const match = /^\$?([A-Za-z]{1,3})\$?([0-9]+)$/.exec(ref.trim());
    if (!match) return null;
    let col = 0;
    const letters = match[1].toUpperCase();
    for (let i = 0; i < letters.length; i++) col = col * 26 + (letters.charCodeAt(i) - 64);
    return (parseInt(match[2], 10) < 1 || col > 16384) ? null : { col: col - 1, row: parseInt(match[2], 10) - 1 };
  }

  function parseRange(text) {
    if (window.SheetChartingData && window.SheetChartingData.parseRange) {
      return window.SheetChartingData.parseRange(text);
    }
    if (typeof text !== "string") return null;
    const parts = text.trim().split("!");
    const refs = parts[parts.length - 1].split(":");
    if (refs.length !== 2) return null;
    const a = parseRef(refs[0]);
    const b = parseRef(refs[1]);
    if (!a || !b) return null;
    return {
      start: { row: Math.min(a.row, b.row), col: Math.min(a.col, b.col) },
      end: { row: Math.max(a.row, b.row), col: Math.max(a.col, b.col) },
    };
  }

  function colName(index) {
    let n = index + 1;
    let out = "";
    while (n > 0) {
      const rem = (n - 1) % 26;
      out = String.fromCharCode(65 + rem) + out;
      n = Math.floor((n - 1) / 26);
    }
    return out;
  }

  function refOf(row, col) {
    return colName(col) + (row + 1);
  }

  function cellData(row, col) {
    const grid = activeGrid();
    const key = row + "," + col;
    if (grid && grid.cells) {
      const found = grid.cells instanceof Map ? grid.cells.get(key) : grid.cells[key];
      if (found) return found;
    }
    const sheet = window.__LOADED_SHEET;
    let wsIndex = 0;
    try {
      const parsed = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      if (!isNaN(parsed) && parsed >= 0) wsIndex = parsed;
    } catch (_) {   }
    const ws = sheet && sheet.worksheets && sheet.worksheets[wsIndex];
    if (ws && ws.cells) {
      return ws.cells instanceof Map ? ws.cells.get(key) : ws.cells[key];
    }
    return null;
  }

  function cellValue(row, col) {
    const data = cellData(row, col);
    if (!data) return "";
    if (data.value != null && String(data.value) !== "") return data.value;
    if (data.formula) return data.formula;
    return "";
  }

  function numeric(value) {
    if (value === "" || value === null || value === undefined || typeof value === "boolean") return null;
    const n = Number(String(value).replace(/,/g, ""));
    return Number.isFinite(n) ? n : null;
  }

  function prepareEntries(entries) {
    const prepared = [];
    (entries || []).forEach(function (entry) {
      if (!entry) return;
      const pos = parseRef(entry.ref);
      if (!pos) return;
      prepared.push({
        entry: entry,
        key: pos.row + "," + pos.col,
        value: String(entry.value == null ? "" : entry.value),
      });
    });
    return prepared;
  }

  function applyGridWrites(grid, prepared, labelKey, labelFallback, bulkStarted) {
    if (!prepared.length) return;
    const undo = window.SheetUndo;
    const previous = window.__gbSuspendUndo;
    window.__gbSuspendUndo = true;
    try {
      if (!bulkStarted && undo && undo.beforeBulk) {
        undo.beforeBulk(t(labelKey, labelFallback), prepared.map(function (item) { return item.key; }));
      }
      prepared.forEach(function (item) {
        grid.cells.set(item.key, { value: item.value });
      });
      if (undo && undo.recordBulk) undo.recordBulk();
    } finally {
      window.__gbSuspendUndo = previous;
    }
    grid.lastRenderedRange = null;
    if (grid.requestRange) grid.requestRange();
  }

  function acceptedWrite(result) {
    if (!result) return false;
    if (result.success === true) return true;
    return result.ok === true && result.success !== false;
  }

  function writeFailure(result) {
    if (!result) return t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save");
    if (result.error) return String(result.error);
    if (result.stale) return t("sheet-structured-save-stale", "the workbook changed since this preview was built");
    if (result.queued) return t("sheet-structured-save-offline", "the workbook is offline and did not accept the edit");
    return t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save");
  }

  // Commit through the normal cell-write path. Nothing is mutated locally until
  // the workbook acknowledges the write, so a preview or a refused/offline save
  // can never leave a cell looking saved (#3809).
  function writeValues(entries, labelKey, labelFallback) {
    const grid = activeGrid();
    const prepared = prepareEntries(entries);
    if (!prepared.length || !grid || !grid.cells) {
      return { ok: false, changed: 0, error: t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save") };
    }
    const writer = window.SheetAPI;
    if (!writer || typeof writer.updateCell !== "function") {
      // No workbook writer mounted (offline preview shell): keep the edit
      // browser-local, the only place this path can still be truthful.
      applyGridWrites(grid, prepared, labelKey, labelFallback);
      return { ok: true, changed: prepared.length, local: true };
    }
    const undo = window.SheetUndo;
    const bulkStarted = Boolean(undo && undo.beforeBulk);
    if (bulkStarted) {
      // Snapshot the values the user is replacing before the request leaves,
      // so a collaboration echo cannot turn the undo entry into a no-op.
      undo.beforeBulk(t(labelKey, labelFallback), prepared.map(function (item) { return item.key; }));
    }
    const requests = prepared.map(function (item) {
      const previous = window.__gbSuspendUndo;
      window.__gbSuspendUndo = true;
      let request;
      try {
        request = writer.updateCell(item.entry.ref, item.value);
      } catch (error) {
        return Promise.resolve({ ok: false, success: false, error: error && error.message ? error.message : String(error) });
      } finally {
        window.__gbSuspendUndo = previous;
      }
      return Promise.resolve(request).then(function (result) {
        return result || { ok: false, success: false };
      }, function (error) {
        return { ok: false, success: false, error: error && error.message ? error.message : String(error) };
      });
    });
    return Promise.all(requests).then(function (results) {
      const accepted = [];
      const rejected = [];
      results.forEach(function (result, index) {
        if (acceptedWrite(result)) accepted.push(prepared[index]);
        else rejected.push({ item: prepared[index], result: result });
      });
      if (accepted.length) applyGridWrites(grid, accepted, labelKey, labelFallback, bulkStarted);
      else if (bulkStarted && undo.cancelBulk) undo.cancelBulk();
      if (rejected.length) {
        return {
          ok: false,
          success: false,
          changed: accepted.length,
          total: prepared.length,
          partial: accepted.length > 0,
          failed: rejected.map(function (entry) { return entry.item.entry.ref; }),
          error: writeFailure(rejected[0].result),
        };
      }
      return { ok: true, success: true, changed: accepted.length, total: prepared.length };
    });
  }

  function writeValue(ref, value, labelKey, labelFallback) {
    return writeValues([{ ref: ref, value: value }], labelKey, labelFallback);
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function focusables(root) {
    return Array.prototype.slice.call(
      root.querySelectorAll("button:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex='-1'])"),
    ).filter(function (node) { return node.offsetParent !== null || node === root; });
  }

  // #3796 — clamp the body-level dialog to the visible viewport/window/taskbar.
  function visibleRegion(owner) {
    const vv = window.visualViewport;
    const vw = vv && vv.width ? vv.width : window.innerWidth;
    const vh = vv && vv.height ? vv.height : window.innerHeight;
    const vx = vv && typeof vv.offsetLeft === "number" ? vv.offsetLeft : 0;
    const vy = vv && typeof vv.offsetTop === "number" ? vv.offsetTop : 0;
    if (!(vw > 0) || !(vh > 0)) return null;
    const box = { left: vx, top: vy, right: vx + vw, bottom: vy + vh };
    function clip(node) {
      const r = node && typeof node.getBoundingClientRect === "function" ? node.getBoundingClientRect() : null;
      if (!r || !(r.width > 0) || !(r.height > 0)) return;
      box.left = Math.max(box.left, r.left); box.top = Math.max(box.top, r.top);
      box.right = Math.min(box.right, r.right); box.bottom = Math.min(box.bottom, r.bottom);
    }
    const taskbar = document.getElementById("taskbar") || document.querySelector(".toolbar-v15");
    [document.getElementById("desktop-content"), owner, taskbar].forEach(clip);
    if (box.right - box.left < 240 || box.bottom - box.top < 240) {
      box.left = vx; box.top = vy; box.right = vx + vw; box.bottom = vy + vh; clip(taskbar);
    }
    return { left: box.left, top: box.top, width: box.right - box.left, height: box.bottom - box.top };
  }

  function setStatus(dialog, message, isError) {
    const region = dialog && dialog.querySelector(".ss-structured-status");
    if (!region) return;
    region.textContent = message;
    region.classList.toggle("ss-structured-status-error", Boolean(isError));
  }

  function createDialog(titleKey, titleFallback) {
    const restore = document.activeElement;
    const owner = restore && typeof restore.closest === "function" ? restore.closest(".window-element, .window-element-glass, #desktop-content") : null;
    const dialog = document.createElement("div");
    const layer = document.createElement("div");
    layer.className = "sheet-dialog-layer";
    dialog.className = "ss-structured-dialog";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    const titleId = "ss-structured-title-" + (++dialogSeq);
    dialog.setAttribute("aria-labelledby", titleId);
    dialog.tabIndex = -1;

    const header = document.createElement("div");
    header.className = "ss-structured-header";
    const heading = document.createElement("h2");
    heading.id = titleId;
    heading.textContent = t(titleKey, titleFallback);
    heading.setAttribute("data-i18n", titleKey);
    const close = document.createElement("button");
    close.type = "button";
    close.className = "ss-structured-close";
    close.textContent = "×";
    close.setAttribute("aria-label", t("sheet-structured-close", "Close"));
    close.setAttribute("data-i18n-aria-label", "sheet-structured-close");
    header.appendChild(heading);
    header.appendChild(close);

    const body = document.createElement("div");
    body.className = "ss-structured-body";
    const footer = document.createElement("div");
    footer.className = "ss-structured-footer";
    const status = document.createElement("div");
    status.className = "ss-structured-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.textContent = t("sheet-structured-status-ready", "Ready.");
    status.setAttribute("data-i18n", "sheet-structured-status-ready");
    footer.appendChild(status);

    dialog.appendChild(header);
    dialog.appendChild(body);
    dialog.appendChild(footer);

    function onKey(event) {
      if (event.key === "Escape") {
        event.preventDefault();
        api.close();
        return;
      }
      if (event.key !== "Tab") return;
      const items = focusables(dialog);
      if (!items.length) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }

    function onDown(event) {
      if (!dialog.contains(event.target)) api.close();
    }

    function place() {
      const region = visibleRegion(owner);
      if (!region) return;
      ["top", "left", "width", "height"].forEach(function (key) {
        layer.style.setProperty("--sheet-dialog-" + key, Math.round(region[key]) + "px");
      });
    }
    function listen(on) {
      const method = on + "EventListener";
      [window, window.visualViewport, document].forEach(function (target) {
        if (!target || typeof target[method] !== "function") return;
        target[method]("resize", place);
        target[method]("scroll", place, true);
        target[method]("pointerup", place, true);
      });
    }
    const api = {
      dialog: dialog,
      body: body,
      footer: footer,
      status: status,
      close: function () {
        if (!layer.isConnected) return;
        document.removeEventListener("keydown", onKey, true);
        document.removeEventListener("pointerdown", onDown, true);
        listen("remove");
        layer.remove();
        if (restore && restore.isConnected && typeof restore.focus === "function") restore.focus();
      },
      setStatus: function (message, isError) { setStatus(dialog, message, isError); },
    };
    close.addEventListener("click", api.close);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    listen("add");
    layer.appendChild(dialog);
    (document.body || document.documentElement).appendChild(layer);
    place();
    return api;
  }

  function localNote(key, fallback) {
    const note = document.createElement("p");
    const noteKey = key || "sheet-structured-local-note";
    const noteFallback = fallback || "Local only — kept in this browser, not saved to the workbook.";
    note.className = "ss-structured-local-note";
    note.textContent = t(noteKey, noteFallback);
    note.setAttribute("data-i18n", noteKey);
    return note;
  }

  function notify(message, isError) {
    if (window.sheetNotify) window.sheetNotify(message, Boolean(isError));
  }

  const api = {
    t: t,
    state: state,
    save: save,
    mutate: mutate,
    parseRef: parseRef,
    parseRange: parseRange,
    colName: colName,
    refOf: refOf,
    cellData: cellData,
    cellValue: cellValue,
    numeric: numeric,
    activeGrid: activeGrid,
    writeValue: writeValue,
    writeValues: writeValues,
    escapeHtml: escapeHtml,
    createDialog: createDialog,
    setStatus: setStatus,
    localNote: localNote,
    notify: notify,
  };
  window.SheetStructured = api;
})();
