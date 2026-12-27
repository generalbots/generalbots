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

  function hasWorkbookWriter() {
    return Boolean(window.SheetAPI && typeof window.SheetAPI.updateCell === "function");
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

  // Replace only the cached scenario list, keeping local sparklines/slicers.
  function cacheScenarios(scenarios) {
    const current = state();
    current.scenarios = Array.isArray(scenarios) ? scenarios : [];
    return save(current);
  }

  function isSavedWorkbook() {
    return sheetId() !== "current";
  }

  function jsonFetcher() {
    if (window.GBSession && typeof window.GBSession.fetch === "function") {
      return window.GBSession.fetch.bind(window.GBSession);
    }
    if (window.GBSecurity && typeof window.GBSecurity.fetchCookie === "function") {
      return window.GBSecurity.fetchCookie.bind(window.GBSecurity);
    }
    if (typeof window.fetch === "function") return window.fetch.bind(window);
    return null;
  }

  // Shared cookie transport for workbook metadata; callers branch on `code`
  // and `status` without ever receiving a silent success.
  function requestJson(url, options) {
    const request = jsonFetcher();
    if (!request) return Promise.reject(new Error("network unavailable"));
    const init = Object.assign({ method: "GET", credentials: "same-origin" }, options || {});
    if (init.body && typeof init.body !== "string") {
      init.body = JSON.stringify(init.body);
      init.headers = Object.assign({ "Content-Type": "application/json" }, init.headers || {});
    }
    return Promise.resolve(request(url, init)).then(function (response) {
      if (!response) throw new Error("network unavailable");
      const bodyPromise = typeof response.json === "function"
        ? Promise.resolve(response.json()).catch(function () { return {}; })
        : Promise.resolve({});
      return bodyPromise.then(function (body) {
        const payload = body && typeof body === "object" ? body : {};
        if (response.ok === false || payload.success === false) {
          const error = new Error(payload.error || payload.message || "Request failed");
          error.code = payload.code;
          error.status = response.status;
          throw error;
        }
        return payload;
      });
    });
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

  function worksheetIndex() {
    try {
      const parsed = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return !isNaN(parsed) && parsed >= 0 ? parsed : 0;
    } catch (_) {
      return 0;
    }
  }

  // Name the exact place a commit lands. The dialog must show the workbook,
  // the worksheet and how many cells the explicit Apply will change (#3809).
  function scopeInfo() {
    const sheet = window.__LOADED_SHEET || null;
    const index = worksheetIndex();
    const ws = sheet && sheet.worksheets && sheet.worksheets[index];
    const workbook = sheet && (sheet.name || sheet.title || sheet.id)
      ? String(sheet.name || sheet.title || sheet.id)
      : sheetId();
    const worksheet = ws && ws.name
      ? String(ws.name)
      : t("sheet-structured-sheet-number", "Sheet {number}", { number: String(index + 1) });
    return { workbook: workbook, worksheet: worksheet, index: index };
  }

  function updateScope(node, count) {
    if (!node) return;
    const info = scopeInfo();
    const total = Math.max(0, Number(count) || 0);
    node.textContent = t("sheet-structured-scope",
      "Write scope: workbook {workbook} · sheet {worksheet} · {count} cell(s) will change",
      { workbook: info.workbook, worksheet: info.worksheet, count: String(total) });
  }

  function scopeLine(count) {
    const node = document.createElement("p");
    node.className = "ss-structured-scope";
    node.setAttribute("role", "note");
    updateScope(node, count);
    return node;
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

  function setStatus(dialog, message, isError) {
    const region = dialog && dialog.querySelector(".ss-structured-status");
    if (!region) return;
    region.textContent = message;
    region.classList.toggle("ss-structured-status-error", Boolean(isError));
  }

  function createDialog(titleKey, titleFallback) {
    const restore = document.activeElement;
    const geometry = window.SheetStructuredGeometry;
    const owner = geometry ? geometry.owningWindow(restore) : null;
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
      const region = geometry ? geometry.region(owner) : null;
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

  // The note must match what Apply can do: no writer means browser-local.
  function previewNote() {
    return hasWorkbookWriter()
      ? localNote("sheet-structured-preview-note", "Preview stays in this browser. Apply changes the workbook.")
      : localNote("sheet-structured-local-note", "Local only — kept in this browser, not saved to the workbook.");
  }
  function appliedMessage(result, savedKey, savedFallback, localKey, localFallback, params) {
    return result && result.local ? t(localKey, localFallback, params) : t(savedKey, savedFallback, params);
  }

  // One honest sentence for every failed commit: partial batches name how
  // many cells changed, a timeout stays "not confirmed", a refusal names why.
  function failureMessage(result) {
    const error = result && result.error
      ? result.error
      : t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save");
    if (result && result.partial) {
      return t("sheet-structured-partial-applied", "Applied {changed} of {total} changes; {error}. Review the remaining cells.", {
        changed: String(result.changed), total: String(result.total), error: error,
      });
    }
    if (result && result.uncertain) {
      return t("sheet-structured-apply-uncertain", "Not confirmed: {error}. Nothing changed in this browser; check the cell before retrying.", { error: error });
    }
    return t("sheet-structured-apply-failed", "Not applied: {error}. The preview is still available.", { error: error });
  }

  function notify(message, isError) {
    if (window.sheetNotify) window.sheetNotify(message, Boolean(isError));
  }

  const api = {
    t: t,
    sheetId: sheetId,
    state: state,
    save: save,
    cacheScenarios: cacheScenarios,
    isSavedWorkbook: isSavedWorkbook,
    requestJson: requestJson,
    mutate: mutate,
    parseRef: parseRef,
    parseRange: parseRange,
    colName: colName,
    refOf: refOf,
    cellData: cellData,
    cellValue: cellValue,
    numeric: numeric,
    activeGrid: activeGrid,
    scopeInfo: scopeInfo,
    scopeLine: scopeLine,
    updateScope: updateScope,
    escapeHtml: escapeHtml,
    createDialog: createDialog,
    setStatus: setStatus,
    localNote: localNote,
    previewNote: previewNote,
    hasWorkbookWriter: hasWorkbookWriter,
    appliedMessage: appliedMessage,
    failureMessage: failureMessage,
    notify: notify,
  };
  window.SheetStructured = api;
})();
