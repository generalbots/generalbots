"use strict";

(function () {
  var D = window.SheetDefaults;
  var parseCellRef = D.parseCellRef;

  function ctxOf(ctx) {
    if (ctx && typeof ctx === "object" && (ctx.sheetId || ctx.windowId || ctx.host || ctx.body)) return ctx;
    return D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
  }
  function sheetIdFor(ctx) {
    if (ctx && ctx.sheetId) return ctx.sheetId;
    if (ctx && typeof ctx.id === "string" && Array.isArray(ctx.worksheets)) return ctx.id;
    var inst = ctxOf(ctx);
    if (inst) {
      if (inst.loadedSheet && inst.loadedSheet.id) return inst.loadedSheet.id;
      if (inst.sheetId) return inst.sheetId;
    }
    return D.currentSheetId(ctx || inst);
  }
  function wsIndexFor(ctx) {
    if (ctx && typeof ctx.worksheetIndex === "number") return ctx.worksheetIndex;
    var inst = ctxOf(ctx);
    if (inst && typeof inst.worksheetIndex === "number") return inst.worksheetIndex;
    return D.WORKSHEET_INDEX;
  }

  // Wait for acknowledged edits before writing the workbook snapshot.
  // Key by workbook so other windows can save independently.
  const writes = D.pendingWrites || (D.pendingWrites = new Map());
  const revisions = D.dirtyRevisions || (D.dirtyRevisions = new Map());
  // #4156 — a cell write is in flight from the moment the editor submits it,
  // including while it waits behind an earlier write to the same cell.
  const cellWrites = D.pendingCellWrites || (D.pendingCellWrites = new Map());
  function acknowledged(result) {
    return !!result && (result.success === true || result.ok === true);
  }
  function track(id, request) {
    const pending = writes.get(id) || new Set();
    writes.set(id, pending);
    pending.add(request);
    function done() {
      pending.delete(request);
      if (!pending.size) writes.delete(id);
    }
    request.then(function (result) {
      if (acknowledged(result)) revisions.set(id, (revisions.get(id) || 0) + 1);
      done();
    }, done);
    return request;
  }
  function post(url, body) {
    const options = {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    };
    return window.GBSession && window.GBSession.fetch
      ? window.GBSession.fetch(url, options) : fetch(url, options);
  }
  // #4139 — keep the input kind on the wire instead of making the server
  // guess from a display string. An unescaped '=' is a formula; a leading
  // apostrophe is Excel's "store this as text" escape and is not persisted.
  function cellInput(value) {
    const text = value == null ? "" : String(value);
    if (text.charAt(0) === "'") {
      return { value: text.slice(1), text: true, formula: null };
    }
    if (text.charAt(0) === "=") {
      return { value: text, text: false, formula: text };
    }
    return { value: text, text: false, formula: null };
  }

  const SheetAPI = {
    flush: async function (id) {
      // #4156 — Save must wait for every cell commit the editor queued. A
      // commit is tracked from the moment it is submitted, even when it waits
      // behind an earlier write to the same cell.
      while (writes.has(id)) {
        const results = await Promise.all(writes.get(id));
        if (results.some(function (result) { return !acknowledged(result); })) {
          throw new Error("An edit was not saved. Review the affected cells.");
        }
      }
    },
    format: function (body) {
      return track(body.sheet_id, post("/api/sheet/format", body).then(async function (response) {
        const result = await response.json();
        if (!response.ok || !result.success) throw new Error(result.error || "Format failed");
        return result;
      }));
    },
    updateCell: function (ref, value, ctx) {
      const p = parseCellRef(ref);
      if (!p) return Promise.resolve(null);
      const key = p.row + "," + p.col;
      const sheetId = sheetIdFor(ctx);
      const wsIndex = wsIndexFor(ctx);
      const input = cellInput(value);
      // #4156 — Enter on the formula bar and the blur/change of the same editor
      // submit the same value twice. The duplicate raced the first write, was
      // rejected with an older version, and made Save's flush wait on a write
      // that had already been applied. One in-flight write per cell is enough.
      // #3705 — while that write is in flight, further edits to the same cell
      // coalesce into one pending write carrying the newest value instead of
      // queueing every intermediate value behind it. The pending promise is
      // still tracked immediately so Save's flush waits for it.
      const writeKey = sheetId + "|" + wsIndex + "|" + key;
      const sameInput = function (entry, wanted) {
        return !!entry && entry.value === wanted.value &&
          entry.formula === (wanted.formula || null) && entry.text === !!wanted.text;
      };
      function performWrite(entry) {
        const body = {
          sheet_id: sheetId,
          worksheet_index: wsIndex,
          row: p.row,
          col: p.col,
          value: entry.value
        };
        // #4139 — mark the input kind explicitly. `formula` carries the raw
        // formula; `text` forces literal text for a quote-prefixed entry.
        if (entry.formula) body.formula = entry.formula;
        if (entry.text) body.text = true;
        // #3208 — send the version this browser last applied. The server rejects
        // a write based on an older version instead of overwriting silently.
        // Read it at send time so a chained edit uses the version the previous
        // acknowledgement advanced.
        if (window.SheetVersion && window.SheetVersion.hasCursor(sheetId)) {
          body.since = window.SheetVersion.cursor(sheetId);
        }
        return post("/api/sheet/cell", body).then(function (r) {
          if (r.ok) return r.json();
          return r.json().then(function (body) {
            const out = { ok: false };
            if (body && typeof body.error === "string") out.error = body.error;
            if (body && typeof body.code === "string") out.code = body.code;
            if (body && typeof body.reason === "string") out.reason = body.reason;
            if (body && typeof body.worksheet === "string") out.worksheet = body.worksheet;
            if (body && typeof body.address === "string") out.address = body.address;
            if (body && typeof body.worksheet_index === "number") out.worksheet_index = body.worksheet_index;
            if (body && typeof body.row === "number") out.row = body.row;
            if (body && typeof body.col === "number") out.col = body.col;
            if (body && body.advisory === true) out.advisory = true;
            if (body && body.unresolved === true) out.unresolved = true;
            if (body && Array.isArray(body.violations)) out.violations = body.violations;
            if (body && body.code === "sheet_write_stale" && body.conflict) {
              out.stale = true;
              out.conflict = body.conflict;
            }
            return out;
          }).catch(function () { return { ok: false }; });
        }).then(function (out) {
          // #3309 — the cap does not refuse the edit: the cells it did not
          // reach keep their previous value and the reply carries them in
          // `recalc.skipped`. Surface that report instead of losing it.
          if (window.SheetRecalcWarning && typeof window.SheetRecalcWarning.report === "function") {
            window.SheetRecalcWarning.report(out);
          }
          // The accepted write advanced the sheet version: move the cursor to it
          // and remember the cell's own version, so a late (older) peer frame
          // cannot overwrite this edit.
          if (window.SheetVersion && out && typeof out.seq === "number") {
            window.SheetVersion.observe(sheetId, out.seq);
            window.SheetVersion.markApplied(sheetId, key, out.seq);
          }
          if (acknowledged(out)) D.notifyChartDataChanged?.(sheetId);
          return out;
        }).catch(function () {
          // Offline: keep the edit instead of swallowing it. The queue replays on
          // reconnect and rebases local intent above this browser's last clock.
          if (window.GBUndoEngine && typeof window.GBUndoEngine.enqueue === "function") {
            window.GBUndoEngine.setOnline(false);
            window.GBUndoEngine.enqueue(key, value == null ? "" : String(value));
          }
          return { ok: false, queued: true };
        });
      }

      let state = cellWrites.get(writeKey);
      if (!state) {
        state = { running: null, pending: null };
        cellWrites.set(writeKey, state);
      }
      function clearIfIdle() {
        if (cellWrites.get(writeKey) === state && !state.running && !state.pending) {
          cellWrites.delete(writeKey);
        }
      }
      function finishEntry(entry, request) {
        entry.request = request;
        request.then(function () {
          if (state.running === entry) state.running = null;
          clearIfIdle();
        }, function () {
          if (state.running === entry) state.running = null;
          clearIfIdle();
        });
        return request;
      }

      // A duplicate of the latest queued or in-flight value shares its write.
      if (state.pending && sameInput(state.pending, input)) return state.pending.request;
      if (!state.pending && state.running && sameInput(state.running, input)) return state.running.request;
      if (state.pending) {
        // Newest edit wins: update the queued value in place, no extra write.
        state.pending.value = input.value;
        state.pending.formula = input.formula || null;
        state.pending.text = !!input.text;
        return state.pending.request;
      }
      if (state.running) {
        const prev = state.running;
        const entry = {
          value: input.value,
          formula: input.formula || null,
          text: !!input.text,
          request: null
        };
        state.pending = entry;
        // Track from submission so flush waits even while this waits behind the
        // in-flight write for the same cell.
        const request = track(sheetId, prev.request.catch(function () { return null; }).then(function () {
          state.running = entry;
          if (state.pending === entry) state.pending = null;
          return performWrite(entry);
        }));
        return finishEntry(entry, request);
      }
      const entry = {
        value: input.value,
        formula: input.formula || null,
        text: !!input.text,
        request: null
      };
      state.running = entry;
      const request = track(sheetId, Promise.resolve().then(function () {
        return performWrite(entry);
      }));
      return finishEntry(entry, request);
    },

    /** Version of the live workbook, used to seed the client cursor. */
    sheetVersion: function (id) {
      return fetch("/api/sheet/" + encodeURIComponent(id) + "/version")
        .then(function (r) { return r.ok ? r.json() : null; })
        .catch(function () { return null; });
    },

    evaluateFormula: function (formula, ctx) {
      return fetch("/api/sheet/formula", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: sheetIdFor(ctx),
          worksheet_index: wsIndexFor(ctx),
          formula: formula
        })
      })
        .then(function (r) { return r.json(); })
        .then(function (j) { return j && j.value !== undefined ? j.value : (j && j.error ? "#ERR: " + j.error : ""); })
        .catch(function () { return "#ERR: network"; });
    },

    getRange: function (startRow, startCol, endRow, endCol, ctx) {
      return fetch("/api/sheet/range", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          sheet_id: sheetIdFor(ctx),
          worksheet_index: wsIndexFor(ctx),
          start_row: startRow,
          start_col: startCol,
          end_row: endRow,
          end_col: endCol
        })
      }).then(function (r) {
        // #3702 — a failed request is a failure, not a blank range. Only a
        // successful response may be applied; the grid offers Retry instead.
        if (!r || r.ok === false) {
          var error = new Error("sheet range request failed");
          error.status = r && r.status ? r.status : 0;
          throw error;
        }
        return r.json();
      }).then(function (data) {
        if (!data || typeof data !== "object") {
          throw new Error("sheet range response was not an object");
        }
        // A genuinely empty successful tile still carries `cells: {}`; accept
        // an omitted map as an empty tile without turning it into a failure.
        if (!data.cells || typeof data.cells !== "object") data.cells = {};
        return data;
      });
    },

    load: function (id) {
      const url = "/api/sheet/load" + (id ? "?id=" + encodeURIComponent(id) : "");
      return fetch(url, { method: "GET" })
        .then(function (r) { return r.json(); }).catch(function () { return null; });
    },

    addWorksheet: function (ctx) {
      return fetch("/api/sheet/worksheets/add", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx) })
      }).then(function (r) { return r.text(); });
    },

    switchWorksheet: function (index, ctx) {
      D.WORKSHEET_INDEX = index;
      var inst = ctxOf(ctx);
      if (inst) inst.worksheetIndex = index;
      return fetch("/api/sheet/worksheets/switch", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index })
      }).then(function (r) { return r.text(); });
    },

    deleteWorksheet: function (index, ctx) {
      return fetch("/api/sheet/worksheets/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index })
      }).then(function (r) {
        return r.text().then(function (text) {
          if (r.ok) return { ok: true, status: r.status, text: text };
          var error = "";
          try {
            var body = JSON.parse(text);
            if (body && typeof body.error === "string") error = body.error;
          } catch (_) {
            error = "";
          }
          return { ok: false, status: r.status, error: error, text: text };
        });
      }).catch(function (e) {
        return { ok: false, offline: true, status: 0, error: e && e.message ? e.message : "" };
      });
    },

    renameWorksheet: function (index, name, ctx) {
      return fetch("/api/sheet/worksheets/rename", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: sheetIdFor(ctx), index: index, name: name })
      }).then(function (r) {
        return r.text().then(function (text) {
          var body = null;
          try { body = JSON.parse(text); } catch (_) { body = null; }
          if (r.ok) return { ok: true, status: r.status, name: name, text: text, body: body };
          var error = "";
          if (body && typeof body.error === "string") error = body.error;
          return { ok: false, status: r.status, error: error, text: text };
        });
      }).catch(function (e) {
        return { ok: false, offline: true, status: 0, error: e && e.message ? e.message : "" };
      });
    }
  };

  window.addEventListener("gb-sheet-tab", function (e) {
    const idx = e && e.detail && typeof e.detail.index === "number" ? e.detail.index : 0;
    D.WORKSHEET_INDEX = idx;
    var inst = D.getActiveSheetInstance ? D.getActiveSheetInstance() : null;
    if (inst) inst.worksheetIndex = idx;
    try { sessionStorage.setItem("sheet_active_index", String(idx)); } catch (_) { window.gbLogError ? gbLogError(_, "renameWorksheet") : console.error("renameWorksheet", _); }
  });

  try {
    const saved = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
    if (!isNaN(saved) && saved >= 0) D.WORKSHEET_INDEX = saved;
  } catch (_) { window.gbLogError ? gbLogError(_, "renameWorksheet") : console.error("renameWorksheet", _); }

  // #3799 — the close guard names the spreadsheet and the failed save, offers
  // an explicit destructive verb and keeps Cancel as the safe default.
  function sheetCloseName(app, inst) {
    var input = app && app.querySelector ? app.querySelector("#sheetName") : null;
    var name = input && typeof input.value === "string" ? input.value.trim() : "";
    if (!name && inst && inst.loadedSheet && inst.loadedSheet.name) {
      name = String(inst.loadedSheet.name).trim();
    }
    if (!name) {
      name = window.gbT ? window.gbT("sheet-untitled", "Untitled Spreadsheet") : "Untitled Spreadsheet";
    }
    return name;
  }

  function sheetConfirmClose(app, inst, id) {
    var status = window.gbT
      ? window.gbT("sheet-close-unsaved", "Changes could not be saved. Closing now discards them.")
      : "Changes could not be saved. Closing now discards them.";
    var title = window.gbT ? window.gbT("sheet-close-title", "Close spreadsheet?") : "Close spreadsheet?";
    var confirmLabel = window.gbT ? window.gbT("office-close-discard", "Close without saving") : "Close without saving";
    var cancelLabel = window.gbT ? window.gbT("office-close-keep", "Keep editing") : "Keep editing";
    var description = sheetCloseName(app, inst) + " — " + status;
    if (window.GBOfficeTaskDialog && typeof window.GBOfficeTaskDialog.open === "function") {
      return window.GBOfficeTaskDialog.open({
        id: "sheet-close-" + (id || "current"),
        title: title,
        description: description,
        confirmLabel: confirmLabel,
        cancelLabel: cancelLabel,
        destructive: true
      }).then(function (result) { return !!(result && result.confirmed); });
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return window.GBModal.confirm(description, {
        title: title,
        confirmLabel: confirmLabel,
        cancelLabel: cancelLabel,
        destructive: true
      }).then(function (confirmed) { return confirmed === true; });
    }
    return Promise.resolve(false);
  }

  D.SheetAPI = SheetAPI;
  if (document.querySelectorAll) document.querySelectorAll('[data-gb-app="sheets"]').forEach(function (app) {
    if (app.gbBeforeClose) return;
    var titleInput = app.querySelector("#sheetName");
    if (titleInput) titleInput.addEventListener("input", function () { titleInput.dataset.modified = "true"; });
    app.gbBeforeClose = async function () {
      var inst = D.getSheetInstance && D.getSheetInstance(app);
      var id = sheetIdFor(inst);
      if (!writes.has(id) && !revisions.has(id) && !(titleInput && titleInput.dataset.modified)) return true;
      var saved = false;
      try {
        saved = await window.saveSheet(app) === true;
      } catch (error) {
        saved = false;
      }
      if (saved) return true;
      return await sheetConfirmClose(app, inst, id);
    };
  });
})();
