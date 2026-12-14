"use strict";

(function () {
  function grid() {
    if (window.SheetCore && window.SheetCore.getGrid) return window.SheetCore.getGrid();
    return window.SheetVirtualGrid || null;
  }

  function api() {
    if (window.SheetCore && window.SheetCore.api) return window.SheetCore.api();
    return window.SheetAPI || null;
  }

  function currentSheetId() {
    if (window.SheetCore && window.SheetCore.currentSheetId) return window.SheetCore.currentSheetId();
    return window.__SHEET_INITIAL_ID || "current";
  }

  function t(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    let text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (p) {
        text = text.replace(new RegExp("\\{" + p + "\\}", "g"), params[p]);
      });
    }
    return text;
  }

  function wsIndex() {
    if (window.SheetCore && window.SheetCore.wsIndex) return window.SheetCore.wsIndex();
    try {
      const v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function tabBar() {
    if (window.SheetCore && window.SheetCore.getTabBar) return window.SheetCore.getTabBar();
    return null;
  }

  function renderTabBar() {
    const tb = tabBar();
    if (!tb) return;
    const sheet = window.__LOADED_SHEET;
    const idx = wsIndex();
    tb.innerHTML = "";
    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.className = "ss-tab-add";
    addBtn.textContent = "+";
    addBtn.title = t("sheet-tab-add", "New worksheet");
    addBtn.addEventListener("click", addWorksheetClient);
    tb.appendChild(addBtn);
    if (!sheet || !sheet.worksheets || !sheet.worksheets.length) return;
    sheet.worksheets.forEach(function (ws, i) {
      const tab = document.createElement("div");
      tab.className = "ss-tab" + (i === idx ? " ss-tab-active" : "");
      tab.dataset.index = i;
      const label = document.createElement("span");
      label.textContent = ws.name;
      label.addEventListener("dblclick", function () { renameWorksheetClient(i); });
      tab.appendChild(label);
      const del = document.createElement("button");
      del.type = "button";
      del.className = "ss-tab-del";
      del.textContent = "×";
      del.title = t("sheet-tab-delete", "Delete worksheet");
      del.addEventListener("click", function (e) { e.stopPropagation(); deleteWorksheetClient(i); });
      tab.appendChild(del);
      tab.addEventListener("click", function () { switchWorksheetClient(i); });
      tb.appendChild(tab);
    });
  }

  function rehydrateGrid() {
    const g = grid();
    if (!g) return;
    const sheet = window.__LOADED_SHEET;
    const idx = wsIndex();
    if (!sheet || !sheet.worksheets || !sheet.worksheets[idx]) return;
    const ws = sheet.worksheets[idx];
    g.cells = new Map();
    if (ws.data) {
      for (const cellRef in ws.data) {
        g.cells.set(cellRef, ws.data[cellRef]);
      }
    }
    g.requestSeq++;
    g.lastRenderedRange = null;
    g.requestRange();
    if (window.SheetAdvanced && window.SheetAdvanced.setRange) {
      window.SheetAdvanced.setRange(0, 0, 0, 0);
    }
  }

  function reloadSheetAfterMutation() {
    return api().load(currentSheetId()).then(function (sheet) {
      if (sheet) {
        window.__LOADED_SHEET = sheet;
        window.__SHEET_INITIAL_ID = sheet.id;
      }
      renderTabBar();
      rehydrateGrid();
      return sheet;
    });
  }

  function switchWorksheetClient(i) {
    document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: i }, bubbles: true }));
    renderTabBar();
    rehydrateGrid();
  }

  // Worksheet add/delete is a structural edit: stable cell anchors (and the
  // comment anchors) on the following worksheets shift, and anchors on a
  // deleted sheet are orphaned (#3210, mirrors botsheet/src/collaboration/
  // anchors.rs). Undo entries are anchored, so they follow their cell.
  function shiftAnchors(kind, index) {
    const anchors = window.SheetAnchors;
    if (anchors && typeof anchors.shift === "function") {
      anchors.shift(kind, index);
      return;
    }
    const shared = window.GBUndoEngine;
    if (!shared || typeof shared[kind] !== "function") return;
    shared[kind](index);
    const id = window.__LOADED_SHEET && window.__LOADED_SHEET.id;
    if (id && typeof shared.saveAnchors === "function") shared.saveAnchors(id);
  }

  function addWorksheetClient() {
    const before = (window.__LOADED_SHEET && window.__LOADED_SHEET.worksheets)
      ? window.__LOADED_SHEET.worksheets.length : 0;
    api().addWorksheet().then(function () {
      shiftAnchors("insertSpace", before);
      reloadSheetAfterMutation().then(function () {
        const sheet = window.__LOADED_SHEET;
        if (sheet) switchWorksheetClient(sheet.worksheets.length - 1);
      });
    });
  }

  // #3793 — one worksheet deletion at a time. The × only opens the
  // confirmation; the delete request is sent after an explicit confirm, and
  // the gate stays closed until success/failure settles so a second click
  // cannot dispatch a second request.
  let deleteInFlight = null;

  function worksheetTarget(sheet, i) {
    if (!sheet || !sheet.worksheets || !sheet.worksheets[i]) return null;
    return {
      instance: sheet,
      id: sheet.id,
      index: i,
      name: sheet.worksheets[i].name,
      worksheet: sheet.worksheets[i],
    };
  }

  // The server deletes by index, so a reorder or a workbook switch between
  // opening the question and confirming must not hit a different worksheet.
  function isCurrentWorksheet(target) {
    const sheet = window.__LOADED_SHEET;
    return !!target && sheet === target.instance &&
      sheet.id === target.id &&
      !!sheet.worksheets &&
      sheet.worksheets[target.index] === target.worksheet;
  }

  async function deleteWorksheetClient(i) {
    if (deleteInFlight) return;
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || sheet.worksheets.length <= 1) return;
    const target = worksheetTarget(sheet, i);
    if (!target) return;
    deleteInFlight = target;

    const message = t("sheet-tab-confirm-delete", "Delete worksheet {name}?", { name: target.name });
    let confirmed = false;
    try {
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        confirmed = (await window.GBModal.confirm(message, {
          title: t("sheet-tab-delete", "Delete worksheet"),
          confirmLabel: t("sheet-tab-delete", "Delete worksheet"),
          cancelLabel: t("modal-cancel", "Cancel"),
          destructive: true,
        })) === true;
      } else if (typeof window.confirm === "function") {
        confirmed = window.confirm(message) === true;
      }
    } catch (_) {
      confirmed = false;
    }

    if (!confirmed) {
      if (deleteInFlight === target) deleteInFlight = null;
      return;
    }
    if (!isCurrentWorksheet(target)) {
      if (deleteInFlight === target) deleteInFlight = null;
      renderTabBar();
      return;
    }
    try {
      const result = await api().deleteWorksheet(target.index, target.instance);
      if (!result || result.ok !== true) {
        renderTabBar();
        return;
      }
      shiftAnchors("deleteSpace", target.index);
      const fresh = await reloadSheetAfterMutation();
      const current = fresh || window.__LOADED_SHEET;
      if (!current || !current.worksheets || !current.worksheets.length) return;
      if (wsIndex() >= current.worksheets.length) {
        switchWorksheetClient(current.worksheets.length - 1);
      }
    } catch (_) {
      renderTabBar();
    } finally {
      if (deleteInFlight === target) deleteInFlight = null;
    }
  }

  function renameWorksheetClient(i) {
    const sheet = window.__LOADED_SHEET;
    if (!sheet || !sheet.worksheets || !sheet.worksheets[i]) return;
    const name = (window.GBModal||{prompt:prompt}).prompt(t("sheet-tab-rename-prompt", "New worksheet name:"), sheet.worksheets[i].name);
    if (!name || !name.trim()) return;
    api().renameWorksheet(i, name.trim()).then(function () {
      sheet.worksheets[i].name = name.trim();
      renderTabBar();
    });
  }

  window.SheetTabs = {
    render: renderTabBar,
    switchWorksheet: switchWorksheetClient,
    addWorksheet: addWorksheetClient,
    deleteWorksheet: deleteWorksheetClient,
    renameWorksheet: renameWorksheetClient,
  };

  if (window.SheetCore) {
    window.SheetCore.renderTabBar = renderTabBar;
    window.SheetCore.rehydrateGrid = rehydrateGrid;
  }
})();