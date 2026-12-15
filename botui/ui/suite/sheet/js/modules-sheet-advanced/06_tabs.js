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
    var defaults = window.SheetDefaults || {};
    g.cells = defaults.createCellCache ? defaults.createCellCache() : new Map();
    // #3701 — a worksheet switch is an open too: prime the new viewport only
    // instead of copying a large worksheet into the grid cache.
    if (window.SheetOpenPipeline && typeof window.SheetOpenPipeline.prime === "function") {
      window.SheetOpenPipeline.prime(sheet, g, { worksheetIndex: idx, reset: true });
    } else if (ws.data) {
      if (g.cells.loadClean) g.cells.loadClean(ws.data);
      else for (const cellRef in ws.data) g.cells.set(cellRef, ws.data[cellRef]);
    }
    g.requestSeq++;
    g.lastRenderedRange = null;
    g.rangeInFlight = null;
    g.lastSuccessRange = null;
    g.failedRange = null;
    if (typeof g.currentCacheScope === "function") g.__cacheScope = g.currentCacheScope();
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

    // #3793 — the question names what disappears (cells, notes, formatting),
    // states that the other worksheets stay, and labels the confirm with the
    // destructive verb so the user answers an informed question. Cancel keeps
    // the plain modal label and stays the focused default (destructive: true).
    const message = t(
      "sheet-tab-delete-message",
      "Delete “{name}”? Its cells, notes and formatting are removed permanently, and this cannot be undone. The other worksheets in this spreadsheet stay.",
      { name: target.name },
    );
    let confirmed = false;
    try {
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        confirmed = (await window.GBModal.confirm(message, {
          title: t("sheet-tab-delete", "Delete worksheet"),
          confirmLabel: t("sheet-tab-delete-action", "Delete worksheet"),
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
        await showMessage(
          deleteFailureMessage(result),
          t("sheet-tab-delete", "Delete worksheet"),
        );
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

  // #3794 — GBModal.prompt resolves a Promise, and the old handler called
  // .trim() on that Promise before it settled. Capture the worksheet being
  // renamed, await the answer, validate it, and write exactly once.
  let renameInFlight = null;

  function duplicateWorksheetName(target, name) {
    const worksheets = target && target.instance && target.instance.worksheets;
    if (!worksheets) return false;
    const wanted = name.toLowerCase();
    return worksheets.some(function (ws, index) {
      return index !== target.index && ws &&
        String(ws.name == null ? "" : ws.name).trim().toLowerCase() === wanted;
    });
  }

  // #3799 — renaming is a task, not a one-line prompt. The dialog names the
  // worksheet and the spreadsheet, states that the contents stay, and refuses
  // empty, over-long and duplicate names next to the field before any write.
  const RENAME_MAX_LENGTH = 31;

  function worksheetNameProblem(target, value) {
    const name = String(value == null ? "" : value).trim();
    if (!name) return t("sheet-tab-rename-empty", "Enter a name for the worksheet.");
    if (name.length > RENAME_MAX_LENGTH) {
      return t("sheet-tab-rename-too-long", "Use 31 characters or fewer.");
    }
    if (duplicateWorksheetName(target, name)) {
      return t("sheet-tab-rename-duplicate-name", "A worksheet named “{name}” already exists.", { name: name });
    }
    return "";
  }

  function renameFailureMessage(result) {
    if (result && result.offline) {
      return t("sheet-tab-rename-offline", "You are offline. The worksheet was not renamed.");
    }
    return t("sheet-tab-rename-error", "The worksheet could not be renamed. Try again.");
  }

  function openRenameTask(target, oldName) {
    if (!window.GBOfficeTaskDialog || typeof window.GBOfficeTaskDialog.open !== "function") return null;
    const sheetName = String(window.__LOADED_SHEET && window.__LOADED_SHEET.name || "").trim();
    return window.GBOfficeTaskDialog.open({
      id: "sheet-rename-" + target.index,
      title: t("sheet-tab-rename-title", "Rename worksheet"),
      description: t(
        "sheet-tab-rename-description",
        "Rename “{name}” in “{sheet}”. Its cells, notes and formatting stay.",
        { name: oldName, sheet: sheetName },
      ),
      fields: [{
        name: "name",
        label: t("sheet-tab-rename-field", "Worksheet name"),
        value: oldName,
        required: true,
        hint: t("sheet-tab-rename-hint", "Up to 31 characters. Names must be unique in this spreadsheet."),
      }],
      confirmLabel: t("sheet-tab-rename-action", "Rename"),
      cancelLabel: t("modal-cancel", "Cancel"),
      validate: function (values) {
        const problem = worksheetNameProblem(target, values.name);
        return problem ? { name: problem } : null;
      },
      onConfirm: function (values, notice) {
        const next = String(values.name == null ? "" : values.name).trim();
        if (next === oldName) return true;
        // A workbook switch or a reorder while the dialog was open must not
        // rename a different worksheet: the server addresses it by index.
        if (!isCurrentWorksheet(target)) {
          renderTabBar();
          return true;
        }
        return api().renameWorksheet(target.index, next, target.instance).then(function (result) {
          if (!result || result.ok === false || result.success === false) {
            notice.setError(renameFailureMessage(result));
            return false;
          }
          if (isCurrentWorksheet(target)) {
            target.worksheet.name = next;
            renderTabBar();
          }
          return true;
        }, function () {
          notice.setError(renameFailureMessage(null));
          return false;
        });
      },
    });
  }

  function showMessage(message, title) {
    try {
      if (window.GBModal && typeof window.GBModal.alert === "function") {
        return window.GBModal.alert(message, title);
      }
    } catch (_) { /* fall through to the native alert */ }
    try {
      if (typeof window.alert === "function") window.alert(message);
    } catch (_) { /* nothing else can report the failure */ }
    return null;
  }

  // #3793 — a delete that did not happen says why: a stale tab (409, the
  // worksheet moved under the question) needs a reload, a lost connection is
  // not a server refusal, and anything else is retryable.
  function deleteFailureMessage(result) {
    if (result && result.offline) {
      return t("sheet-tab-delete-offline", "You are offline. The worksheet was not deleted.");
    }
    if (result && result.status === 409) {
      return t(
        "sheet-tab-delete-conflict",
        "This worksheet changed in another tab. Reload the spreadsheet, then try again.",
      );
    }
    return t("sheet-tab-delete-error", "The worksheet could not be deleted. Try again.");
  }

  async function askName(message, value, options) {
    if (window.GBModal && typeof window.GBModal.prompt === "function") {
      try {
        return await window.GBModal.prompt(message, value, options);
      } catch (_) { /* fall back to the browser prompt below */ }
    }
    if (typeof window.prompt === "function") return window.prompt(message, value);
    return null;
  }

  async function renameWorksheetClient(i) {
    const sheet = window.__LOADED_SHEET;
    const target = worksheetTarget(sheet, i);
    if (!target || renameInFlight) return;
    renameInFlight = target;
    try {
      const oldName = String(target.name == null ? "" : target.name);
      const task = openRenameTask(target, oldName);
      if (task) {
        await task;
        return;
      }
      const raw = await askName(
        t("sheet-tab-rename-prompt", "New worksheet name:"),
        oldName,
        {
          title: t("sheet-tab-rename-title", "Rename worksheet"),
          confirmLabel: t("sheet-tab-rename-action", "Rename"),
          cancelLabel: t("modal-cancel", "Cancel"),
        },
      );
      if (raw == null) return;
      const next = String(raw).trim();
      if (next === oldName) return;
      const problem = worksheetNameProblem(target, next);
      if (problem) {
        showMessage(problem, t("sheet-tab-rename-title", "Rename worksheet"));
        return;
      }
      // A workbook switch or a reorder while the question was open must not
      // rename a different worksheet: the server addresses it by index.
      if (!isCurrentWorksheet(target)) {
        renderTabBar();
        return;
      }
      const result = await api().renameWorksheet(target.index, next, target.instance);
      if (!result || result.ok === false || result.success === false) {
        showMessage(
          result && result.offline
            ? t("sheet-tab-rename-offline", "You are offline. The worksheet was not renamed.")
            : t("sheet-tab-rename-error", "The worksheet could not be renamed. Try again."),
          t("sheet-tab-rename-title", "Rename worksheet"),
        );
        return;
      }
      if (!isCurrentWorksheet(target)) {
        renderTabBar();
        return;
      }
      target.worksheet.name = next;
      renderTabBar();
    } catch (_) {
      showMessage(
        t("sheet-tab-rename-error", "The worksheet could not be renamed. Try again."),
        t("sheet-tab-rename-title", "Rename worksheet"),
      );
    } finally {
      if (renameInFlight === target) renameInFlight = null;
    }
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