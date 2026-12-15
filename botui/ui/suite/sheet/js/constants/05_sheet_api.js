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
  const edits = D.closeEdits || (D.closeEdits = new Map());
  function track(id, key, send, value) {
    const workbook = edits.get(id) || new Map();
    edits.set(id, workbook);
    const edit = { send: send, value: value, failed: false, retryable: true, revision: revisions.get(id) };
    workbook.set(key, edit);
    const request = Promise.resolve().then(send);
    const pending = writes.get(id) || new Set();
    writes.set(id, pending);
    pending.add(request);
    function done(result) {
      pending.delete(request);
      if (!pending.size) writes.delete(id);
      const saved = result && result.success === true;
      if (saved) revisions.set(id, (revisions.get(id) || 0) + 1);
      if (workbook.get(key) !== edit) return;
      if (saved) workbook.delete(key);
      else {
        edit.failed = true;
        // A conflict needs the existing resolution UI; an offline edit
        // already belongs to the collaboration replay queue.
        edit.stale = !!(result && result.stale);
        edit.queued = !!(result && result.queued);
        edit.retryable = !(edit.stale || edit.queued);
      }
      if (!workbook.size) edits.delete(id);
    }
    request.then(done, function () { done(null); });
    return request;
  }
  function settleCell(id, key, reason, value) {
    const workbook = edits.get(id);
    const edit = workbook && workbook.get(key);
    if (!edit || !edit[reason] || String(edit.value ?? "") !== String(value ?? "")) return false;
    workbook.delete(key);
    if (!workbook.size) edits.delete(id);
    return true;
  }
  async function drain(id) {
    while (writes.has(id)) {
      const pending = writes.get(id);
      if (!pending.size) {
        writes.delete(id);
        return;
      }
      await Promise.allSettled(pending);
    }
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
      await drain(id);
      if (edits.has(id)) {
        throw new Error(window.gbT ? window.gbT("docs-save-failed", "Save failed") : "Save failed");
      }
    },
    format: function (body) {
      const key = JSON.stringify(["format", body.worksheet_index, body.start_row, body.start_col,
        body.end_row, body.end_col, Object.keys(body.style || {}).sort()]);
      return track(body.sheet_id, key, function () {
        return post("/api/sheet/format", body).then(async function (response) {
          const result = await response.json();
          if (!response.ok || !result.success) throw new Error(result.error || "Format failed");
          return result;
        });
      });
    },
    updateCell: function (ref, value, ctx) {
      const p = parseCellRef(ref);
      if (!p) return Promise.resolve(null);
      const key = p.row + "," + p.col;
      const sheetId = sheetIdFor(ctx);
      const input = cellInput(value);
      // #3208 — send the version this browser last applied. The server rejects
      // a write based on an older version instead of overwriting silently.
      const body = {
        sheet_id: sheetId,
        worksheet_index: wsIndexFor(ctx),
        row: p.row,
        col: p.col,
        value: input.value
      };
      // #4139 — mark the input kind explicitly. `formula` carries the raw
      // formula; `text` forces literal text for a quote-prefixed entry.
      if (input.formula) body.formula = input.formula;
      if (input.text) body.text = true;
      if (window.SheetVersion && window.SheetVersion.hasCursor(sheetId)) {
        body.since = window.SheetVersion.cursor(sheetId);
      }
      return track(sheetId, JSON.stringify(["cell", body.worksheet_index, key]), function () {
        return post("/api/sheet/cell", body).then(function (r) {
            if (r.ok) return r.json();
            return r.json().then(function (body) {
              const out = { ok: false };
              if (body && typeof body.error === "string") out.error = body.error;
              if (body && body.code === "sheet_write_stale" && body.conflict) {
                out.stale = true;
                out.code = body.code;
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
            return out;
          }).catch(function () {
            // Offline: keep the edit instead of swallowing it. The queue replays on
            // reconnect and rebases local intent above this browser's last clock.
            if (window.GBUndoEngine && typeof window.GBUndoEngine.enqueue === "function") {
              window.GBUndoEngine.setOnline(false);
              window.GBUndoEngine.enqueue(key, value == null ? "" : String(value));
            }
            return { ok: false, queued: !!(window.GBUndoEngine &&
              typeof window.GBUndoEngine.enqueue === "function") };
          });
      }, value);
    },

    acceptRemoteCell: function (ref, value, ctx) {
      const point = parseCellRef(ref);
      if (!point) return;
      const id = sheetIdFor(ctx);
      const key = JSON.stringify(["cell", wsIndexFor(ctx), point.row + "," + point.col]);
      settleCell(id, key, "stale", value);
    },

    acknowledgeReplay: function (id, cell) {
      const key = JSON.stringify(["cell", cell.worksheet_index, cell.row + "," + cell.col]);
      if (settleCell(id, key, "queued", cell.value)) {
        revisions.set(id, (revisions.get(id) || 0) + 1);
      }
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

  async function retryEdits(id) {
    await drain(id);
    const workbook = edits.get(id);
    if (!workbook) return;
    const revision = revisions.get(id);
    for (const [key, edit] of Array.from(workbook)) {
      // Avoid replaying superseded edits over an intervening acknowledged save.
      if (edit.failed && edit.retryable && edit.revision === revision) {
        await Promise.allSettled([track(id, key, edit.send, edit.value)]);
      }
    }
  }

  D.SheetAPI = SheetAPI;
  if (document.querySelectorAll) document.querySelectorAll('[data-gb-app="sheets"]').forEach(function (app) {
    if (app.gbBeforeClose) return;
    var titleInput = app.querySelector("#sheetName");
    if (titleInput) titleInput.addEventListener("input", function () { titleInput.dataset.modified = "true"; });
    function hasUnsaved(id) {
      return writes.has(id) || edits.has(id) || revisions.has(id) ||
        !!(titleInput && titleInput.dataset.modified);
    }
    app.gbHasUnsaved = function () {
      return hasUnsaved(sheetIdFor(D.getSheetInstance && D.getSheetInstance(app)));
    };
    app.gbBeforeClose = async function () {
      var inst = D.getSheetInstance && D.getSheetInstance(app);
      var id = sheetIdFor(inst);
      var save = async function (retry) {
        if (!hasUnsaved(id)) return true;
        if (retry) await retryEdits(id);
        if (await window.saveSheet(app) !== true) return false;
        return !hasUnsaved(id) && !app.gbHasUnsaved();
      };
      var modal = window.GBModal;
      if (!modal || typeof modal.saveAndClose !== "function") return save(false);
      return modal.saveAndClose(save, function () {
        var title = window.gbT ? window.gbT("sheet-close-title", "Close spreadsheet?") : "Close spreadsheet?";
        var status = window.gbT
          ? window.gbT("sheet-close-unsaved", "Changes could not be saved. Closing now discards them.")
          : "Changes could not be saved. Closing now discards them.";
        return { title: title, message: sheetCloseName(app, inst) + " — " + status };
      }, function () {
        edits.delete(id);
        revisions.delete(id);
      });
    };
  });
})();
