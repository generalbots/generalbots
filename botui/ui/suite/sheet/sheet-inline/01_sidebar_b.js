async function saveSheet(arg) {
    var ctx = _sheetCtx(arg);
    // #4133 — a Ctrl+S or close hook fired from another app's window must not
    // save (and re-list) this workbook there.
    if (ctx.foreign) return false;
    // #4137 — the receipt belongs to the window that started the save, even if
    // the user switched windows (or this one closed) before the reply landed.
    var originRoot = ctx.body || null;
    if (ctx.inst && ctx.inst.loadError) {
        sheetNotify('Not saved: this window has no document — the file failed to load.', true);
        return;
    }
    if (!ctx.inst && window.__SHEET_LOAD_ERROR) {
        sheetNotify('Not saved: this window has no document — the file failed to load.', true);
        return;
    }
    var nameInput = _q(ctx, '#sheetName') || document.getElementById('sheetName');
    var name = nameInput ? nameInput.value : 'Untitled Spreadsheet';
    var id = getLiveSheetId(ctx);
    var payload = { name: name, action: 'save' };
    if (id) payload.id = id;
    var grid = ctx.inst ? ctx.inst.grid : window.SheetVirtualGrid;
    if (grid && grid.editingCell) grid.editingCell.blur();
    try {
        var api = window.SheetDefaults && window.SheetDefaults.SheetAPI;
        if (api && api.flush) await api.flush(id);
    } catch (err) {
        sheetNotify(err.message, true);
        return false;
    }
    function stillOpen() {
        if (ctx.inst) return id === ((ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) || ctx.inst.sheetId || null);
        return id === getLiveSheetId(ctx);
    }
    if (!stillOpen()) return false;
    var revisions = window.SheetDefaults && window.SheetDefaults.dirtyRevisions;
    var revision = revisions && revisions.get(id);
    return fetch('/api/sheet/save', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload)
    }).then(function(r) {
        return r.json().then(function(j) {
            if (!r.ok) {
                // #4690 — a 502 save reply still carries write_back, source_update
                // and calculation. Render the real status before throwing so the
                // editor never reduces it to a generic failure.
                if (window.SheetSaveStatus && typeof window.SheetSaveStatus.report === "function") {
                    window.SheetSaveStatus.report(j || {}, ctx, { status: r.status });
                }
                var error = new Error((j && (j.error || j.message)) || 'save failed');
                error.responseBody = j || null;
                throw error;
            }
            return j;
        });
    }).then(function(j) {
        if (!stillOpen()) return false;
        if (!j || j.success === false) {
            if (window.SheetSaveStatus && typeof window.SheetSaveStatus.report === "function") {
                window.SheetSaveStatus.report(j || {}, ctx, { status: 200 });
            }
            throw new Error((j && j.message) || "Save failed");
        }
        if (window.SheetSaveStatus && typeof window.SheetSaveStatus.report === "function") {
            window.SheetSaveStatus.report(j || {}, ctx);
        }
        // #3270 — the save response names the file written and the fidelity
        // achieved. Show that instead of a bare "✓ Sheet saved" toast.
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show(j || {}, { app: "sheet", dedupe: true, root: originRoot });
        }

        if (j.fidelity === "not_written") return false;
        if (revisions && revisions.get(id) === revision) revisions.delete(id);
        if (nameInput && nameInput.dataset && nameInput.value === name) delete nameInput.dataset.modified;
        var savedId = j && j.id ? j.id : id;
        if (j && j.id) {
            if (ctx.inst) {
                ctx.inst.sheetId = j.id;
                if (ctx.inst.loadedSheet) ctx.inst.loadedSheet.id = j.id;
            }
            if (!ctx.inst || !window.SheetDefaults.getActiveSheetInstance ||
                    window.SheetDefaults.getActiveSheetInstance() === ctx.inst) {
                window.__SHEET_INITIAL_ID = j.id;
                if (window.__LOADED_SHEET && window.__LOADED_SHEET.id === id) window.__LOADED_SHEET.id = j.id;
            }
        }
        // #3754 — the durable save is acknowledged, so the workbook belongs in
        // this window's My Sheets now. Reconcile the returned id and confirmed
        // display name in place; a list request issued before this save must
        // never replace it with the older catalogue.
        if (typeof _sheetUpsertWorkbookCard === 'function' && typeof _sheetIsRealWorkbookId === 'function' &&
                _sheetIsRealWorkbookId(savedId)) {
            var confirmedName = (j && j.name) || name || _t('sheet-untitled', 'Untitled Spreadsheet');
            var loadedForCount = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET || null;
            // #4156 — a launcher draft has no loadedSheet yet, so the card used
            // to claim "0 sheet(s)" for a workbook whose server copy has one.
            // Prefer the acknowledged count, then the loaded model, then the
            // count the boot draft carried.
            var worksheetCount = j && typeof j.worksheet_count === 'number'
                ? j.worksheet_count
                : ((loadedForCount && loadedForCount.worksheets) ? loadedForCount.worksheets.length
                    : ((ctx.inst && typeof ctx.inst.worksheetCount === 'number') ? ctx.inst.worksheetCount : 0));
            _sheetUpsertWorkbookCard(ctx, {
                id: savedId,
                name: confirmedName,
                updated_at: (j && j.updated_at) || new Date().toISOString(),
                worksheet_count: worksheetCount
            }, id !== savedId ? id : null);
        }
        if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "save");
        return true;
    }).catch(function(err) {
        if (window.GBOfficeSaveNotice) {
          var failedBody = (err && err.responseBody)
            ? Object.assign({}, err.responseBody, { success: false })
            : { success: false, message: (err && err.message) ? err.message : null };
          window.GBOfficeSaveNotice.show(failedBody, { app: "sheet", root: originRoot });
        }
        sheetNotify('Save failed: ' + (err && err.message ? err.message : 'unknown error'), true);
    });
}
function GBSheetRefreshNamedRanges(sheetId) {
    var ctx = _sheetCtx();
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
        headers = security.buildAuthHeaders(headers);
    }
    fetch("/suite/sheet/fragments/named-ranges", {
        method: "POST",
        headers: headers,
        body: JSON.stringify({ id: sheetId || getLiveSheetId(ctx) }),
    })
        .then(function (response) { return response.text(); })
        .then(function (html) {
            var current = _q(ctx, "#named-ranges-panel") || document.getElementById("named-ranges-panel");
            if (!current) return;
            var holder = document.createElement("div");
            holder.innerHTML = html.trim();
            var next = holder.firstElementChild;
            if (next) current.replaceWith(next);
        })
        .catch(function (err) {
            console.debug("[gb-sheet] Named ranges refresh failed:", err);
        });
}
window.GBSheetRefreshNamedRanges = GBSheetRefreshNamedRanges;
function GBSheetCreateNamedRange(sheetId) {
    var ctx = _sheetCtx();
    var message = (typeof gbT === 'function')
        ? gbT('sheet-named-range-prompt', 'Name this range:')
        : 'Name this range:';
    var asked = (window.GBModal && typeof window.GBModal.prompt === 'function')
        ? window.GBModal.prompt(message, { defaultValue: '', title: message })
        : Promise.resolve(null);
    return asked.then(function (entered) {
        if (!entered || !String(entered).trim()) return;
        GBSheetApplyNamedRange(ctx, sheetId, String(entered).trim());
    });
}
function GBSheetApplyNamedRange(ctx, sheetId, name) {
    var sel = window.SheetAdvanced && window.SheetAdvanced.getSelection
        ? window.SheetAdvanced.getSelection() : null;
    if (!sel) {
        sheetNotify("Selecione as células do intervalo primeiro.", true);
        return;
    }
    var inst = ctx.inst || (window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance ? window.SheetDefaults.getActiveSheetInstance() : null);
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
        headers = security.buildAuthHeaders(headers);
    }
    fetch("/api/sheet/named-range", {
        method: "POST",
        headers: headers,
        body: JSON.stringify({
            sheet_id: sheetId || getLiveSheetId(ctx),
            name: name,
            scope: "workbook",
            worksheet_index: inst && typeof inst.worksheetIndex === "number" ? inst.worksheetIndex : (window.SheetCore ? window.SheetCore.wsIndex() : 0),
            start_row: sel.startRow,
            start_col: sel.startCol,
            end_row: sel.endRow,
            end_col: sel.endCol,
        }),
    })
        .then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            GBSheetRefreshNamedRanges(sheetId || getLiveSheetId(ctx));
        })
        .catch(function (error) {
            sheetNotify("Could not create the named range: " + error.message, true);
        });
}
window.GBSheetCreateNamedRange = GBSheetCreateNamedRange;

function deleteCurrentSheet(arg) {
    var ctx = _sheetCtx(arg);
    var id = getLiveSheetId(ctx);
    var nameInput = _q(ctx, '#sheetName') || document.getElementById('sheetName');
    var name = nameInput ? nameInput.value : '';
    if (!id || id === 'current') {
        sheetNotify('Save the spreadsheet first, then delete it.', true);
        return;
    }
    var done = function () {
        fetch('/api/sheet/delete', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ id: id })
        }).then(function (r) {
            return r.text().then(function (text) {
                if (!r.ok) {
                    var reason = text || ('HTTP ' + r.status);
                    throw new Error(reason.slice(0, 160));
                }
                return text;
            });
        }).then(function () {
            sheetNotify((typeof gbT === 'function' ? gbT('sheet-delete-done', 'Workbook deleted') : 'Workbook deleted'), false);
            var Dd = window.SheetDefaults || {};
            if (Dd.clearSheetBinding) Dd.clearSheetBinding(ctx.inst);
            else if (ctx.inst) { ctx.inst.loadedSheet = null; ctx.inst.sheetId = ""; }
            window.__LOADED_SHEET = null;
            window.__SHEET_INITIAL_ID = null;
            if (nameInput) nameInput.value = (typeof gbT === 'function' ? gbT('sheet-untitled', 'Untitled Spreadsheet') : 'Untitled Spreadsheet');
            // The delete is authoritative: drop the card (and any pending
            // optimistic save) instead of letting a later catalogue fetch
            // resurrect it.
            if (typeof _sheetRemoveWorkbookCard === 'function') _sheetRemoveWorkbookCard(ctx, id);
            if (window.loadSheetSidebar) window.loadSheetSidebar();
            else newSheet(ctx);
        }).catch(function (err) {
            sheetNotify('Delete failed: ' + (err && err.message ? err.message : 'unknown'), true);
        });
    };
    var prompt = typeof gbT === 'function'
        ? gbT('sheet-delete-confirm', 'Delete this workbook for everyone it is shared with?')
        : 'Delete this workbook for everyone it is shared with?';
    if (window.GBModal && window.GBModal.confirm) {
        window.GBModal.confirm(prompt, done);
    } else {
        window.gbLogError ? window.gbLogError(new Error('GBModal unavailable'), 'sheet:delete') : null;
    }
}
document.addEventListener('keydown', function(e) {
    if ((e.ctrlKey || e.metaKey) && e.key === 's') {
        var t = e.target;
        var body = t && t.closest ? t.closest('[id^="window-body-"]') : null;
        // #4133 — Ctrl+S while Slides is foreground belongs to Slides; the
        // sheet handler used to rename the open workbook and paint My Sheets
        // into the Slides Files panel.
        if (!body || !_sheetOwnsBody(body)) return;
        e.preventDefault();
        saveSheet(t);
    }
});
if (typeof htmx === 'undefined') {
    var s = document.createElement('script');
    s.src = '/suite/js/vendor/htmx.min.js';
    document.body.appendChild(s);
}
