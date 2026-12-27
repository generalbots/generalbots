var __gbSheetPendingSaves = window.__GBSheetPendingSaves || (window.__GBSheetPendingSaves = {});
var __gbSheetTabId = window.__GBSheetTabId || (window.__GBSheetTabId = "tab-" + Date.now() + "-" + Math.random().toString(36).slice(2));
function _broadcastSheetSaved(id) {
    if (!id) return;
    var payload = JSON.stringify({ id: String(id), at: Date.now(), tab: __gbSheetTabId });
    try { if (window.localStorage) window.localStorage.setItem("gb-sheet-saved:" + id, payload); } catch (_) {}
    try {
        if (typeof BroadcastChannel === "function") {
            var channel = new BroadcastChannel("gb-sheet-saves");
            channel.postMessage({ id: String(id), at: Date.now(), tab: __gbSheetTabId });
            channel.close();
        }
    } catch (_) {}
}
function _onExternalSheetSaved(event) {
    if (!event || !event.key || event.key.indexOf("gb-sheet-saved:") !== 0) return;
    var msg = null;
    try { msg = JSON.parse(event.newValue || "{}"); } catch (_) { return; }
    if (!msg || !msg.id || msg.tab === __gbSheetTabId) return;
    var D = window.SheetDefaults || (window.SheetDefaults = {});
    D.externalSaveAt = D.externalSaveAt || {};
    D.externalSaveAt[String(msg.id)] = msg.at || Date.now();
    if (window.SheetVersion && typeof window.SheetVersion.markStale === "function") {
        window.SheetVersion.markStale(String(msg.id));
    }
    var active = typeof D.currentSheetId === "function" ? String(D.currentSheetId()) : "";
    if (active && active === String(msg.id)) {
        var text = typeof window.gbT === "function"
            ? window.gbT("sheet-save-status-external-tab", "This workbook was saved in another tab. Reload before saving again.")
            : "This workbook was saved in another tab. Reload before saving again.";
        if (typeof sheetNotify === "function") sheetNotify(text, true);
    }
}
if (!window.__GBSheetSaveTabBound) {
    window.__GBSheetSaveTabBound = true;
    if (window.addEventListener) window.addEventListener("storage", _onExternalSheetSaved);
}
function saveSheet(arg) {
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
    var saveKey = (id && id !== "current" && id !== "loading") ? String(id) : "win:" + (ctx.inst && ctx.inst.windowId ? ctx.inst.windowId : "current");
    if (__gbSheetPendingSaves[saveKey]) return __gbSheetPendingSaves[saveKey];
    var saveBody = async function () {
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
    var controller = typeof AbortController === "function" ? new AbortController() : null;
    var saveTimer = null;
    var fetchOpts = {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload)
    };
    if (controller) {
        fetchOpts.signal = controller.signal;
        if (typeof setTimeout === 'function') {
            saveTimer = setTimeout(function () { try { controller.abort(); } catch (_) {} }, 60000);
        }
    }
    function clearSaveTimer() {
        if (saveTimer != null && typeof clearTimeout === 'function') clearTimeout(saveTimer);
        saveTimer = null;
    }
    var request = fetch('/api/sheet/save', fetchOpts).then(function(r) {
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
        _broadcastSheetSaved(savedId);
        return true;
    }).catch(function(err) {
        if (window.GBOfficeSaveNotice) {
          var failedBody = (err && err.responseBody)
            ? Object.assign({}, err.responseBody, { success: false })
            : { success: false, message: (err && err.message) ? err.message : null };
          window.GBOfficeSaveNotice.show(failedBody, { app: "sheet", root: originRoot });
        }
        sheetNotify('Save failed: ' + (err && err.message ? err.message : 'unknown error'), true);
        return false;
    });
    return request.then(function (result) {
        clearSaveTimer();
        return result;
    }, function (error) {
        clearSaveTimer();
        throw error;
    });
    };
    var tracked = saveBody().then(function (result) {
        delete __gbSheetPendingSaves[saveKey];
        return result;
    }, function (error) {
        delete __gbSheetPendingSaves[saveKey];
        throw error;
    });
    __gbSheetPendingSaves[saveKey] = tracked;
    return tracked;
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
