"use strict";

/*
 * #3809 — the only path from a structured preview to workbook cells.
 *
 * Goal Seek and Scenarios keep their calculation local, then commit through
 * SheetAPI.updateCell. Nothing is painted into the grid until the workbook
 * acknowledges each cell, a refused/offline write leaves the preview intact,
 * a one-of-two rejection reports a partial commit, and a request that never
 * answers becomes an explicit "not confirmed" instead of a false success.
 * A late answer after the timeout is ignored and the retry first reconciles
 * the cell with the authoritative grid, so an accepted write is not sent twice.
 */
(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const DEFAULT_TIMEOUT_MS = 12000;

  function timeoutMs() {
    const override = Number(window.__gbStructuredWriteTimeoutMs);
    return Number.isFinite(override) && override > 0 ? override : DEFAULT_TIMEOUT_MS;
  }

  function prepare(entries) {
    const prepared = [];
    (entries || []).forEach(function (entry) {
      if (!entry) return;
      const pos = S.parseRef(entry.ref);
      if (!pos) return;
      prepared.push({
        entry: entry,
        key: pos.row + "," + pos.col,
        value: String(entry.value == null ? "" : entry.value),
        uncertain: Boolean(entry.uncertain),
      });
    });
    return prepared;
  }

  function cellText(key) {
    const parts = String(key).split(",");
    const data = S.cellData(parseInt(parts[0], 10), parseInt(parts[1], 10));
    if (!data) return "";
    if (data.value != null && String(data.value) !== "") return String(data.value);
    return data.formula ? String(data.formula) : "";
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
        const text = String(item.value), isFormula = text.charAt(0) === "=";
        // Keep every presentation field the cell already carried (bold, number
        // format, note): only value/formula belong to this edit.
        grid.cells.set(item.key, Object.assign({}, grid.cells.get(item.key) || {}, {
          value: isFormula ? "" : text,
          formula: isFormula ? text : undefined,
        }));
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
    if (result.timedOut) return t("sheet-structured-save-timeout", "the workbook did not acknowledge the edit in time");
    if (result.stale) return t("sheet-structured-save-stale", "the workbook changed since this preview was built");
    if (result.queued) return t("sheet-structured-save-offline", "the workbook is offline and did not accept the edit");
    if (result.error) return String(result.error);
    return t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save");
  }

  function failedResult(error) {
    return { ok: false, success: false, error: error && error.message ? error.message : String(error) };
  }

  // One request, one settlement. The timer turns a hung adapter into an
  // explicit uncertain result; a late acknowledgement is ignored so it can
  // never paint a cell or claim a save after the dialog moved on.
  function timedRequest(writer, item) {
    return new Promise(function (resolve) {
      let settled = false;
      const timer = typeof window.setTimeout === "function"
        ? window.setTimeout(function () {
          if (settled) return;
          settled = true;
          resolve({ ok: false, success: false, timedOut: true });
        }, timeoutMs())
        : null;
      function finish(result) {
        if (settled) return;
        settled = true;
        if (timer !== null && typeof window.clearTimeout === "function") window.clearTimeout(timer);
        resolve(result || { ok: false, success: false });
      }
      const previous = window.__gbSuspendUndo;
      window.__gbSuspendUndo = true;
      let request;
      try {
        request = writer.updateCell(item.entry.ref, item.value);
      } catch (error) {
        finish(failedResult(error));
        return;
      } finally {
        window.__gbSuspendUndo = previous;
      }
      Promise.resolve(request).then(finish, failedResult);
    });
  }

  // #4840 — a scenario applies every changing cell as one workbook change.
  // The batch writer receives the whole list and answers one settlement, so a
  // refused batch changes zero cells instead of leaving half a scenario.
  function timedBatchRequest(writer, work, options) {
    return new Promise(function (resolve) {
      let settled = false;
      const timer = typeof window.setTimeout === "function"
        ? window.setTimeout(function () {
          if (settled) return;
          settled = true;
          resolve({ ok: false, success: false, timedOut: true });
        }, timeoutMs())
        : null;
      function finish(result) {
        if (settled) return;
        settled = true;
        if (timer !== null && typeof window.clearTimeout === "function") window.clearTimeout(timer);
        resolve(result || { ok: false, success: false });
      }
      const cells = work.map(function (item) {
        return { ref: item.entry.ref, value: item.value };
      });
      const previous = window.__gbSuspendUndo;
      window.__gbSuspendUndo = true;
      let request;
      try {
        request = writer.updateCells(cells, options && options.ctx);
      } catch (error) {
        finish(failedResult(error));
        return;
      } finally {
        window.__gbSuspendUndo = previous;
      }
      Promise.resolve(request).then(finish, failedResult);
    });
  }

  function commit(entries, labelKey, labelFallback, options) {
    const grid = S.activeGrid();
    const prepared = prepare(entries);
    if (!prepared.length || !grid || !grid.cells) {
      return {
        ok: false,
        changed: 0,
        total: 0,
        error: t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save"),
      };
    }
    if (!S.hasWorkbookWriter()) {
      // No workbook writer mounted (offline preview shell): the edit stays
      // browser-local, the only place this path can still be truthful.
      applyGridWrites(grid, prepared, labelKey, labelFallback);
      return { ok: true, success: true, changed: prepared.length, written: prepared.length, total: prepared.length, local: true };
    }
    if (typeof window.SheetAPI.applyCells === "function") {
      const since = window.SheetVersion && window.SheetVersion.cursor
        ? window.SheetVersion.cursor((window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "current") : null;
      return Promise.resolve(window.SheetAPI.applyCells({ cells: prepared.map(function (item) {
        return { ref: item.entry.ref, value: item.value };
      }), since: since })).then(function (result) {
        if (!acceptedWrite(result)) return Object.assign({ ok: false, success: false }, result || {});
        applyGridWrites(grid, prepared, labelKey, labelFallback);
        return { ok: true, success: true, changed: prepared.length, written: prepared.length, total: prepared.length };
      });
    }
    const reconciled = [];
    let work = prepared;
    if (options && options.reconcile) {
      // The server may have accepted the previous attempt before the timeout.
      // If the authoritative grid already shows the proposed value, count it
      // as applied instead of sending the same edit again.
      work = prepared.filter(function (item) {
        if (!item.uncertain || cellText(item.key) !== item.value) return true;
        reconciled.push(item);
        return false;
      });
    }
    const total = work.length + reconciled.length;
    if (!work.length) {
      return { ok: true, success: true, changed: reconciled.length, written: 0, reconciled: reconciled.length, total: total };
    }
    const undo = window.SheetUndo;
    const bulkStarted = Boolean(undo && undo.beforeBulk);
    if (bulkStarted) {
      // Snapshot before the request leaves, so a collaboration echo cannot
      // turn the undo entry into a no-op.
      undo.beforeBulk(t(labelKey, labelFallback), work.map(function (item) { return item.key; }));
    }
    if (window.SheetAPI && typeof window.SheetAPI.updateCells === "function") {
      return timedBatchRequest(window.SheetAPI, work, options).then(function (result) {
        if (!acceptedWrite(result)) {
          if (bulkStarted && undo.cancelBulk) undo.cancelBulk();
          const pending = work.map(function (item) {
            return {
              ref: item.entry.ref,
              value: item.value,
              uncertain: Boolean(result && result.timedOut),
            };
          });
          return {
            ok: false,
            success: false,
            changed: 0,
            written: 0,
            reconciled: reconciled.length,
            total: total,
            partial: false,
            uncertain: pending.some(function (item) { return item.uncertain; }),
            failed: work.map(function (item) { return item.entry.ref; }),
            pending: pending,
            error: writeFailure(result),
          };
        }
        applyGridWrites(grid, work, labelKey, labelFallback, bulkStarted);
        return {
          ok: true,
          success: true,
          changed: work.length + reconciled.length,
          written: work.length,
          reconciled: reconciled.length,
          total: total,
        };
      });
    }
    return Promise.all(work.map(function (item) {
      return timedRequest(window.SheetAPI, item);
    })).then(function (results) {
      const accepted = [];
      const rejected = [];
      results.forEach(function (result, index) {
        if (acceptedWrite(result)) accepted.push(work[index]);
        else rejected.push({ item: work[index], result: result });
      });
      if (accepted.length) applyGridWrites(grid, accepted, labelKey, labelFallback, bulkStarted);
      else if (bulkStarted && undo.cancelBulk) undo.cancelBulk();
      if (rejected.length) {
        return {
          ok: false,
          success: false,
          changed: accepted.length + reconciled.length,
          written: accepted.length,
          reconciled: reconciled.length,
          total: total,
          partial: accepted.length + reconciled.length > 0,
          uncertain: rejected.some(function (entry) { return Boolean(entry.result && entry.result.timedOut); }),
          failed: rejected.map(function (entry) { return entry.item.entry.ref; }),
          pending: rejected.map(function (entry) {
            return {
              ref: entry.item.entry.ref,
              value: entry.item.value,
              uncertain: Boolean(entry.result && entry.result.timedOut),
            };
          }),
          error: writeFailure(rejected[0].result),
        };
      }
      return {
        ok: true,
        success: true,
        changed: accepted.length + reconciled.length,
        written: accepted.length,
        reconciled: reconciled.length,
        total: total,
      };
    });
  }

  function writeValues(entries, labelKey, labelFallback, options) {
    return commit(entries, labelKey, labelFallback, options);
  }

  function writeValue(ref, value, labelKey, labelFallback, options) {
    const entry = { ref: ref, value: value, uncertain: Boolean(options && options.uncertain) };
    return commit([entry], labelKey, labelFallback, options);
  }

  const api = { commit: commit, writeValue: writeValue, writeValues: writeValues };
  window.SheetStructuredCommit = api;
  S.writeValue = writeValue;
  S.writeValues = writeValues;
})();
