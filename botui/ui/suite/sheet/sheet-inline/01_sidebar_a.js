function _t(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    var text = fallback || key;
    if (params) {
        Object.keys(params).forEach(function (p) { text = text.split('{' + p + '}').join(params[p]); });
    }
    return text;
}
function _sheetOwnsBody(body) {
    if (!body) return false;
    if (body.querySelector && (body.querySelector('#sheet-content') || body.querySelector('#sheet-sidebar'))) return true;
    var id = (body.dataset && body.dataset.windowId) || String(body.id || '').replace('window-body-', '');
    var D = window.SheetDefaults || {};
    return !!(id && D.getSheetInstance && D.getSheetInstance(id));
}
function _sheetCtx(arg) {
    var D = window.SheetDefaults || {};
    var ev = (typeof event !== 'undefined') ? event : null;
    var node = arg;
    if (node && node.target) node = node.target;
    if (!node || !node.closest) node = ev && ev.target;
    if (!node || !node.closest) node = document.activeElement;
    var body = node && node.closest
        ? (node.closest('[data-window-id]') || node.closest('[id^="window-body-"]'))
        : null;
    if (!body && arg && arg.windowBody) body = arg.windowBody;
    if (!body && arg && arg.body) body = arg.body;
    // #4133 — Slides, Docs and Chat live in the same desktop document and also
    // expose a Files panel. An event or async reply that originated in another
    // app's window must never resolve to this window's workbook.
    if (body && !_sheetOwnsBody(body)) return { body: null, inst: null, winId: null, foreign: true };
    var winId = body ? (body.dataset.windowId || body.id.replace('window-body-', '')) : null;
    var inst = winId && D.getSheetInstance ? D.getSheetInstance(winId) : null;
    if (!inst && D.getActiveSheetInstance) {
        var activeInst = D.getActiveSheetInstance();
        if (!winId || (activeInst && activeInst.body === body)) inst = activeInst;
    }
    if (!body && inst) body = inst.body;
    if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    return { body: body, inst: inst, winId: winId || (inst && inst.windowId) || null };
}
function _q(ctx, sel) { return ctx && ctx.body ? ctx.body.querySelector(sel) : null; }
function gbSheetParseA1(ref) {
    var m = /^\$?([A-Za-z]+)\$?(\d+)$/.exec(String(ref || '').trim());
    if (!m) return null;
    var letters = m[1].toUpperCase();
    var col = 0;
    for (var i = 0; i < letters.length; i++) {
        col = col * 26 + (letters.charCodeAt(i) - 64);
    }
    var row = parseInt(m[2], 10);
    if (!row || col < 1) return null;
    return { row: row - 1, col: col - 1 };
}
function gbSheetApplyCell(pos, ctx) {
    var inst = ctx && (ctx.inst || ctx.grid ? ctx : null);
    if (ctx && ctx.instance) inst = ctx.instance;
    var grid = (inst && inst.grid) || (ctx && ctx.grid) || (window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance && (window.SheetDefaults.getActiveSheetInstance() || {}).grid) || window.SheetVirtualGrid;
    if (!grid || typeof grid.selectCell !== 'function') return false;
    grid.selectCell(pos.row, pos.col);
    return true;
}
function gbSheetGotoCell(ref, ctx) {
    var pos = gbSheetParseA1(ref);
    if (!pos) {
        console.warn('[sheet] ignoring malformed cell reference:', ref);
        return false;
    }
    var inst = ctx && (ctx.inst || ctx);
    if (inst && inst.windowId && window.__SHEET_INSTANCES__ && window.__SHEET_INSTANCES__[inst.windowId]) inst = window.__SHEET_INSTANCES__[inst.windowId];
    if (inst && inst.grid) {
        inst.pendingCell = ref;
        return gbSheetApplyCell(pos, inst);
    }
    window.__SHEET_PENDING_CELL = ref;
    return gbSheetApplyCell(pos, ctx);
}
function gbSheetConsumePendingCell() {
    var ref = window.__SHEET_PENDING_CELL;
    if (!ref) return false;
    window.__SHEET_PENDING_CELL = null;
    var pos = gbSheetParseA1(ref);
    return pos ? gbSheetApplyCell(pos) : false;
}
function newSheet(arg) {
    var ctx = _sheetCtx(arg);
    var D = window.SheetDefaults || {};
    if (!ctx.inst || !ctx.body || ctx.foreign) return Promise.resolve(false);
    // A New request is scoped to its window. A later click supersedes an
    // earlier request, while a failed request leaves that window untouched.
    var inst = ctx.inst;
    var body = ctx.body;
    var requestSeq = inst.newSheetRequestSeq = (inst.newSheetRequestSeq || 0) + 1;
    function isCurrent() {
        return inst.newSheetRequestSeq === requestSeq && inst.body === body &&
            body.isConnected !== false &&
            (!D.getSheetInstance || D.getSheetInstance(ctx.winId || inst.windowId) === inst);
    }
    fetch('/api/sheet/new').then(function(r){
        return r.json().catch(function () { return {}; }).then(function(s) {
            if (!r.ok) {
                var err = new Error((s && s.error) || ('HTTP ' + r.status));
                err.status = r.status;
                err.code = (s && s.code) || '';
                throw err;
            }
            if (!s || typeof s !== 'object' || Array.isArray(s) ||
                    typeof s.id !== 'string' || !s.id.trim() ||
                    s.id === 'current' || s.id === 'loading' ||
                    typeof s.name !== 'string' || !Array.isArray(s.worksheets) ||
                    !s.worksheets.length || s.worksheets.some(function (ws) {
                        return !ws || typeof ws !== 'object' || Array.isArray(ws) ||
                            typeof ws.name !== 'string' || !ws.name.trim() ||
                            !ws.data || typeof ws.data !== 'object' || Array.isArray(ws.data);
                    })) {
                throw new Error('The response did not contain a valid workbook');
            }
            return s;
        });
    }).then(function(s){
        if (!isCurrent()) return;
        var host = _q(ctx, '#sheet-content');
        if (!host) return;
        if (typeof D.bindSheet === 'function') {
            if (D.bindSheet(inst, s.id, s) === false) return;
        } else { inst.loadedSheet = s; inst.sheetId = s.id; }
        inst.loadError = null;
        inst.openState = 'loaded';
        inst.lastLoadedSheet = s;
        var map = window.__SHEET_DATA_MAP || {};
        var entry = map[ctx.winId || inst.windowId];
        if (entry) { entry.loadError = null; entry.state = 'loaded'; entry.loadedSheet = s; }
        var titleField = _q(ctx, '#sheetName');
        if (titleField) titleField.value = s.name;
        var recoveringBoot = body.dataset && body.dataset.__sheetBootFailed === '1';
        if (recoveringBoot) delete body.dataset.__sheetBootFailed;
        host.dataset.sheetId = s.id;
        host.innerHTML = '';
        var VG = inst.grid;
        if (!VG && D.createVirtualGrid) {
            VG = D.createVirtualGrid();
            inst.grid = VG;
            VG.instance = inst;
        }
        var active = !D.getActiveSheetInstance || D.getActiveSheetInstance() === inst;
        if (VG) {
            VG.cells = new Map();
            VG.pool = [];
            VG.usedCount = 0;
            VG.requestSeq = (VG.requestSeq || 0) + 1;
            VG.lastRenderedRange = null;
            VG.selectedRow = 0;
            VG.selectedCol = 0;
            VG.editingCell = null;
            VG.selectionOverlay = null;
            VG.headerColPool = [];
            VG.init(host);
            if (active) {
                window.SheetVirtualGrid = VG;
                window.SheetAPI = D.SheetAPI || window.SheetAPI;
                if (window.SheetUndo && typeof window.SheetUndo.bindDocument === 'function') {
                    window.SheetUndo.bindDocument();
                    if (window.SheetUndo.updateButtons) window.SheetUndo.updateButtons();
                }
            }
            if (window.SheetOpenPipeline && window.SheetOpenPipeline.prime) {
                window.SheetOpenPipeline.prime(s, VG, { worksheetIndex: 0, reset: true });
            } else {
                var worksheet = s.worksheets[0];
                Object.keys(worksheet.data).forEach(function (key) { VG.cells.set(key, worksheet.data[key]); });
            }
            VG.requestSeq = (VG.requestSeq || 0) + 1;
            VG.totalRows = Math.max(VG.totalRows || 0, 50);
            VG.render();
            document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: 0, windowId: ctx.winId }, bubbles: true }));
            if (active && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
            if (active) {
                if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
                if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
                if (window.SheetNotes && window.SheetNotes.wire) window.SheetNotes.wire();
            }
        }
        if (active) {
            window.__LOADED_SHEET = s;
            window.__SHEET_INITIAL_ID = s.id;
            window.__SHEET_LOAD_ERROR = null;
            window.__SHEET_OPEN_STATE__ = 'loaded';
        }
        if (recoveringBoot) {
            if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(inst);
            if (window.SheetAdvanced && window.SheetAdvanced.init) {
                inst.advanced = window.SheetAdvanced.init(host, { sheetId: s.id });
            }
        }
    })
      .catch(function (fetchError) {
        if (!isCurrent()) return;
        window.gbLogError ? gbLogError(fetchError, "newSheet")
                            : console.error("newSheet", fetchError);
        var host = _q(ctx, '#sheet-content');
        if (host && typeof gbSheetShowLoadError === 'function') {
            gbSheetShowLoadError(host, {
                message: fetchError && fetchError.message ? fetchError.message : '',
                status: (fetchError && fetchError.status) || 0,
                code: (fetchError && fetchError.code) || '',
                onRetry: function () { newSheet(arg); }
            });
        }
      });
}
function _sheetCatalogState(body) {
    if (!body) return null;
    if (!body.__gbSheetCatalog) {
        body.__gbSheetCatalog = {
            items: null,
            listSeq: 0,
            listError: null,
            persisted: Object.create(null)
        };
    }
    return body.__gbSheetCatalog;
}
function _sheetIsRealWorkbookId(id) {
    var value = String(id == null ? "" : id).trim();
    return value !== "" && value !== "current" && value !== "loading";
}
function _sheetUpdatedAtMs(item) {
    var raw = item && (item.updated_at || item.updatedAt);
    var time = raw ? Date.parse(raw) : NaN;
    return isNaN(time) ? 0 : time;
}
function _sheetSortWorkbooks(items) {
    items.sort(function (a, b) {
        var byTime = _sheetUpdatedAtMs(b) - _sheetUpdatedAtMs(a);
        if (byTime) return byTime;
        var byName = String((a && a.name) || "").localeCompare(String((b && b.name) || ""));
        if (byName) return byName;
        return String((a && a.id) || "").localeCompare(String((b && b.id) || ""));
    });
    return items;
}
function _sheetNormalizeWorkbooks(items) {
    var out = [];
    var seen = Object.create(null);
    (Array.isArray(items) ? items : []).forEach(function (item) {
        if (!item || !_sheetIsRealWorkbookId(item.id)) return;
        var copy = {};
        Object.keys(item).forEach(function (key) { copy[key] = item[key]; });
        copy.id = String(copy.id);
        if (!seen[copy.id]) {
            out.push(copy);
        } else {
            for (var i = 0; i < out.length; i += 1) {
                if (out[i].id === copy.id) { out[i] = copy; break; }
            }
        }
        seen[copy.id] = true;
    });
    return out;
}
function _sheetMergePersistedWorkbooks(state, items) {
    var merged = _sheetNormalizeWorkbooks(items);
    if (!state || !state.persisted) return _sheetSortWorkbooks(merged);
    Object.keys(state.persisted).forEach(function (id) {
        var saved = state.persisted[id];
        if (!saved || !_sheetIsRealWorkbookId(saved.id)) {
            delete state.persisted[id];
            return;
        }
        // The save already invalidates list requests that were in flight. This
        // one-shot merge only covers the first catalogue read issued after the
        // save, which may still lag the sidecar write. It expires immediately
        // after, so a later delete can never be undone by this cache.
        if ((state.listSeq || 0) - (saved.__savedAtSeq || 0) > 1) {
            delete state.persisted[id];
            return;
        }
        var found = -1;
        for (var i = 0; i < merged.length; i += 1) {
            if (merged[i].id === saved.id) { found = i; break; }
        }
        if (found < 0) {
            merged.push(saved);
        } else if (_sheetUpdatedAtMs(saved) >= _sheetUpdatedAtMs(merged[found])) {
            merged[found] = saved;
        } else {
            // The catalogue is at least as new as the acknowledged save; it is
            // authoritative now and the optimistic entry can retire.
            delete state.persisted[id];
        }
    });
    return _sheetSortWorkbooks(merged);
}
function _sheetSidebarHeader() {
    return '<div class="ss-sidebar-header" style="display:flex;justify-content:space-between;align-items:center;padding:12px;border-bottom:1px solid var(--sheet-border, var(--id-ink));"><h3 style="margin:0;color:var(--sheet-fg, var(--id-gray-100));font-size: var(--id-text-sm);">' + _t('sheet-my-sheets', 'My Sheets') + '</h3><button class="btn-icon" onclick="newSheet()" style="background:var(--id-success);color:white;border:none;padding:4px 10px;border-radius: var(--id-radius-sm);cursor:pointer;font-size: var(--id-text-xs);">' + _t('sheet-new', '+ New') + '</button></div>';
}
function _sheetWorkbookCardHtml(m) {
    var id = escHtml(m.id);
    return '<div class="ss-metadata-card" role="button" tabindex="0" data-sheet-id="' + id + '" data-updated-at="' + escHtml(m.updated_at || '') + '" onclick="loadSheet(\'' + id + '\')" style="padding:12px;border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);background:var(--sheet-bg-elevated, var(--id-ink));cursor:pointer;"><div class="ss-card-name" style="font-weight:600;color:var(--sheet-fg, var(--id-gray-100));overflow-wrap:anywhere;">' + escHtml(m.name || m.id) + '</div><div style="font-size: var(--id-text-xs);color:var(--sheet-muted, var(--id-gray-400));margin-top:4px;">' + _t('sheet-sheets-count', '{0} sheet(s)', { count: m.worksheet_count || 0 }) + '</div></div>';
}
function _sheetRenderSidebar(ctx, state) {
    var el = _q(ctx, '#sidebar-files');
    if (!el) return;
    var oldBody = el.querySelector('.ss-sidebar-body');
    var scrollTop = oldBody ? oldBody.scrollTop : 0;
    var active = document.activeElement;
    var focusId = active && active.getAttribute ? active.getAttribute('data-sheet-id') : null;
    var items = _sheetSortWorkbooks(_sheetNormalizeWorkbooks((state && state.items) || []));
    var html = '<div class="ss-sidebar">' + _sheetSidebarHeader();
    html += '<div class="ss-sidebar-body" style="padding:8px;display:flex;flex-direction:column;gap:8px;max-height:calc(100vh - 200px);overflow-y:auto;">';
    if (!items.length) {
        html += '<div class="ss-empty-hint" style="padding:24px;text-align:center;color:var(--sheet-muted, var(--id-gray-400));font-style:italic;">' + _t('sheet-none', 'No spreadsheets yet. Create one to start.') + '</div>';
    } else {
        for (var i = 0; i < items.length; i += 1) html += _sheetWorkbookCardHtml(items[i]);
    }
    html += '</div>';
    if (state && state.listError) {
        html += '<div class="ss-list-error" role="alert" style="margin:8px;padding:10px;border-radius:var(--id-radius-sm);border:1px solid var(--id-danger-border, var(--sheet-border, var(--id-ink)));color:var(--id-danger-icon);font-size:var(--id-text-xs);display:flex;align-items:center;justify-content:space-between;gap:8px;"><span>' + escHtml(state.listError.message || _t('sheet-sidebar-load-error', 'Error loading sheets.')) + '</span><button type="button" class="ss-list-retry" style="padding:4px 8px;border-radius:var(--id-radius-sm);border:1px solid var(--sheet-border, var(--id-ink));background:var(--sheet-bg-elevated, transparent);color:inherit;cursor:pointer;">' + _t('action-retry', 'Retry') + '</button></div>';
    }
    html += '</div>';
    el.innerHTML = html;
    var nextBody = el.querySelector('.ss-sidebar-body');
    if (nextBody) nextBody.scrollTop = scrollTop;
    var retry = el.querySelector('.ss-list-retry');
    if (retry) retry.addEventListener('click', function () {
        loadSidebar({ body: ctx.body, windowBody: ctx.body });
    });
    var cards = el.querySelectorAll('.ss-metadata-card');
    for (var c = 0; c < cards.length; c += 1) {
        (function (card) {
            card.addEventListener('keydown', function (event) {
                if (event.key === 'Enter' || event.key === ' ' || event.key === 'Spacebar') {
                    event.preventDefault();
                    loadSheet(card.getAttribute('data-sheet-id'));
                }
            });
        })(cards[c]);
    }
    if (focusId) {
        var focused = el.querySelector('[data-sheet-id="' + focusId + '"]');
        if (focused && focused.focus) focused.focus();
    }
}
function _sheetUpsertWorkbookCard(ctx, item, previousId) {
    var state = _sheetCatalogState(ctx && ctx.body);
    if (!state || !item || !_sheetIsRealWorkbookId(item.id)) return false;
    var copy = {};
    Object.keys(item).forEach(function (key) { copy[key] = item[key]; });
    copy.id = String(copy.id);
    if (!copy.name) copy.name = copy.id;
    if (!copy.updated_at) copy.updated_at = new Date().toISOString();
    if (typeof copy.worksheet_count !== 'number') copy.worksheet_count = 0;
    state.items = _sheetNormalizeWorkbooks(state.items || []);
    if (previousId && previousId !== copy.id) {
        delete state.persisted[previousId];
        state.items = state.items.filter(function (entry) { return entry.id !== previousId; });
    }
    var replaced = false;
    for (var i = 0; i < state.items.length; i += 1) {
        if (state.items[i].id === copy.id) { state.items[i] = copy; replaced = true; break; }
    }
    if (!replaced) state.items.push(copy);
    state.listError = null;
    // Any list request already in flight predates this acknowledged save.
    // Ignoring it is what keeps a stale catalogue from dropping the new row.
    state.listSeq = (state.listSeq || 0) + 1;
    copy.__savedAtSeq = state.listSeq;
    state.persisted[copy.id] = copy;
    _sheetSortWorkbooks(state.items);
    _sheetRenderSidebar(ctx, state);
    return true;
}
function _sheetRemoveWorkbookCard(ctx, id) {
    var state = _sheetCatalogState(ctx && ctx.body);
    if (!state || !id) return false;
    state.items = _sheetNormalizeWorkbooks(state.items || []).filter(function (entry) { return entry.id !== id; });
    delete state.persisted[id];
    state.listSeq = (state.listSeq || 0) + 1;
    _sheetRenderSidebar(ctx, state);
    return true;
}
function loadSidebar(arg) {
    var ctx = _sheetCtx(arg);
    var el = _q(ctx, '#sidebar-files');
    if (!el) return;
    var state = _sheetCatalogState(ctx.body);
    if (!state) return;
    var seq = (state.listSeq || 0) + 1;
    state.listSeq = seq;
    fetch('/api/sheet/list').then(function(r){
        return r.json().then(function(items){
            if (!r.ok) throw new Error((items && items.error) || ('HTTP ' + r.status));
            return items;
        });
    }).then(function(items){
        if (!state || state.listSeq !== seq) return;
        state.items = _sheetMergePersistedWorkbooks(state, items);
        state.listError = null;
        _sheetRenderSidebar(ctx, state);
    }).catch(function(error){
        if (!state || state.listSeq !== seq) return;
        // The save may have succeeded even though the catalogue read did not.
        // Keep the cards already shown (including an optimistic save) and
        // offer a Retry that only re-reads the list.
        state.listError = {
            message: (error && error.message)
                ? _t('sheet-sidebar-load-error', 'Error loading sheets.') + ' ' + error.message
                : _t('sheet-sidebar-load-error', 'Error loading sheets.')
        };
        _sheetRenderSidebar(ctx, state);
    });
}
function escHtml(s) { return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;'); }
function openSheetPanel(panel) {
    // #3803 — sidebar tools belong in their own inspector container. The grid
    // stays mounted, and the drawer module drops a stale response when a newer
    // tool, a close or a workbook switch wins.
    if (window.SheetPanelDrawer && typeof window.SheetPanelDrawer.open === 'function') {
        return window.SheetPanelDrawer.open(panel, (typeof event !== 'undefined' ? event : null));
    }
    if (typeof sheetNotify === 'function') sheetNotify(_t('sheet-panel-load-error', 'Error loading panel.'), true);
}
function gbSheetRenderWorkbook(ctx, host, sheet, cell) {
    if (!host) return;
    host.innerHTML = '';
    var VG = (ctx.inst && ctx.inst.grid) || window.SheetVirtualGrid;
    if (!VG) return;
    // #3701 — keep the bounded cell cache from #3702 and let the open pipeline
    // prime only the cells the first viewport can actually show.
    VG.cells = (window.SheetDefaults && window.SheetDefaults.createCellCache)
        ? window.SheetDefaults.createCellCache()
        : new Map();
    VG.pool = [];
    VG.usedCount = 0;
    VG.requestSeq = (VG.requestSeq || 0) + 1;
    VG.lastRenderedRange = null;
    VG.selectedRow = 0;
    VG.selectedCol = 0;
    VG.editingCell = null;
    VG.selectionOverlay = null;
    VG.headerColPool = [];
    var loaded = sheet || (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET;
    var wsIndex = (ctx.inst && typeof ctx.inst.worksheetIndex === "number") ? ctx.inst.worksheetIndex : 0;
    // #4180 — the supplied bounded first tile is already in `loaded`; skip the
    // duplicate first-window/range request while the full model renders.
    if (loaded && window.SheetOpenPipeline &&
        typeof window.SheetOpenPipeline.coversFirstViewport === "function") {
      if (window.SheetOpenPipeline.coversFirstViewport(loaded, VG, { worksheetIndex: wsIndex })) {
        VG.skipFirstRange = true;
      }
    }
    VG.init(host);
    if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
    if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
    if (loaded && loaded.worksheets && loaded.worksheets.length > 0) {
        // #3701 — do not walk every populated cell before the first paint.
        // The open pipeline reads only the visible rectangle out of the model
        // and marks those cells clean, so scrolling fetches bounded ranges.
        if (window.SheetOpenPipeline && typeof window.SheetOpenPipeline.prime === "function") {
            window.SheetOpenPipeline.prime(loaded, VG, { worksheetIndex: wsIndex, reset: true });
        } else {
            var ws = loaded.worksheets[wsIndex] || loaded.worksheets[0];
            if (ws && ws.data) {
                for (var cellRef in ws.data) { VG.cells.set(cellRef, ws.data[cellRef]); }
            }
        }
        VG.requestSeq++;
        VG.totalRows = Math.max(VG.totalRows, 50);
        VG.render();
        if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
        document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: 0, windowId: ctx.winId }, bubbles: true }));
    }
    if (window.SheetNotes && window.SheetNotes.wire) window.SheetNotes.wire();
    if (cell) gbSheetGotoCell(cell, ctx.inst || VG);
}
function loadSheet(id, cell) {
    var ctx = _sheetCtx();
    var D = window.SheetDefaults || {};
    if (typeof D.isRealSheetId === "function" && !D.isRealSheetId(id)) return;
    // #3731/#3764 — a failed read must abort the open, never replace the
    // workbook that is already bound. Remember the last snapshot that actually
    // loaded before the loading state clears it: while an open is in flight
    // loadedSheet is intentionally null so range reads target the new id, but a
    // later failure still has to restore the last good workbook.
    if (ctx.inst && ctx.inst.loadedSheet) ctx.inst.lastLoadedSheet = ctx.inst.loadedSheet;
    var previousPending = !!(ctx.inst && ctx.inst.openPending);
    var previousSheet = (ctx.inst && (ctx.inst.loadedSheet || (previousPending ? ctx.inst.lastLoadedSheet : null)))
        || window.__LOADED_SHEET || null;
    var previousId = "";
    if (previousSheet && previousSheet.id) {
        previousId = String(previousSheet.id).trim();
    } else if (ctx.inst && !previousPending) {
        previousId = typeof D.boundSheetId === "function" ? D.boundSheetId(ctx.inst)
            : ((ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) || ctx.inst.sheetId || "");
    }
    // #3764 — each open gets a per-window generation token tied to its target
    // workbook. Only the newest open may bind, clear or repaint the canvas, or
    // surface an error.
    var openToken = (typeof D.beginSheetOpen === "function") ? D.beginSheetOpen(ctx.inst, id) : null;
    function ownsOpen() {
        if (typeof D.isSheetOpenCurrent !== "function") return true;
        return D.isSheetOpenCurrent(ctx.inst, openToken, id);
    }
    if (ctx.inst) {
        if (typeof D.bindSheet === "function") D.bindSheet(ctx.inst, id, null);
        else { ctx.inst.sheetId = id; ctx.inst.loadedSheet = null; }
        ctx.inst.worksheetIndex = 0;
        if (window.SheetDefaults) window.SheetDefaults.setActiveSheetInstance(ctx.inst);
    }
    window.__SHEET_INITIAL_ID = id;
    var liveGrid = (ctx.inst && ctx.inst.grid) || window.SheetVirtualGrid;
    if (liveGrid) liveGrid.requestSeq = (liveGrid.requestSeq || 0) + 1;
    try { sessionStorage.setItem("sheet_active_index", "0"); } catch (_) { window.gbLogError ? gbLogError(_, "loadSheet") : console.error("loadSheet", _); }
    document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: 0, windowId: ctx.winId }, bubbles: true }));
    var host = _q(ctx, '#sheet-content') || document.getElementById('sheet-content');
    if (host) host.innerHTML = '<div role="status" aria-live="polite" style="padding:20px;color:var(--sheet-muted, var(--id-gray-400));text-align:center;">' + _t('sheet-loading', 'Loading...') + '</div>';
    // #3701 — paint the bounded first window while the whole-workbook read is
    // still in flight, so a large model does not keep the canvas blank until
    // every cell has crossed the wire. The pipeline ignores a superseded open.
    if (host && window.SheetOpenPipeline && typeof window.SheetOpenPipeline.fetchFirstViewport === "function") {
        try {
            window.SheetOpenPipeline.fetchFirstViewport(id, {
                host: host,
                grid: liveGrid,
                instance: ctx.inst,
                worksheetIndex: 0,
                ownsOpen: ownsOpen
            });
        } catch (_) { /* the full read below remains the source of truth */ }
    }
    fetch('/api/sheet/load?id=' + encodeURIComponent(id)).then(function(r){
        return r.json().catch(function () { return {}; }).then(function(j) {
            if (!r.ok) {
                var err = new Error((j && j.error) || ('HTTP ' + r.status));
                err.status = r.status;
                err.code = (j && j.code) || '';
                throw err;
            }
            return j;
        });
    }).then(function(sheet){
        if (!ownsOpen()) return;
        if (ctx.inst) {
            if (typeof D.bindSheet === "function") D.bindSheet(ctx.inst, (sheet && sheet.id) || id, sheet);
            else { ctx.inst.loadedSheet = sheet; ctx.inst.sheetId = (sheet && sheet.id) || id; }
            ctx.inst.loadError = null;
            ctx.inst.lastLoadedSheet = sheet || null;
        }
        if (typeof D.endSheetOpen === "function") D.endSheetOpen(ctx.inst, openToken);
        window.__LOADED_SHEET = sheet;
        window.__SHEET_LOAD_ERROR = null;
        if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(ctx.inst);
        var titleInput = _q(ctx, '#sheetName') || document.getElementById('sheetName');
        if (titleInput && sheet && sheet.name) titleInput.value = sheet.name;
        gbSheetRenderWorkbook(ctx, host, sheet, cell);
    }).catch(function(err){
        var De = window.SheetDefaults || {};
        // #3764 — a failure belongs to the open that started it. If a newer
        // open already owns the window (or has already succeeded), this reply is
        // stale: it must not end the newer open, roll back its binding, repaint
        // its canvas or surface an error/Retry for the older workbook.
        if (typeof De.isSheetOpenCurrent === "function" && !De.isSheetOpenCurrent(ctx.inst, openToken, id)) return;
        if (typeof De.endSheetOpen === "function") De.endSheetOpen(ctx.inst, openToken);
        var message = (err && err.message) ? err.message : "";
        // Restore the previous binding: the failed id must not stay current or
        // the next save/edit would target a workbook this window never loaded.
        if (ctx.inst) {
            var realPrevious = typeof De.isRealSheetId === "function" ? De.isRealSheetId(previousId) : !!previousId;
            if (previousId && realPrevious && typeof De.bindSheet === "function") {
                De.bindSheet(ctx.inst, previousId, previousSheet);
            } else if (typeof De.clearSheetBinding === "function") {
                De.clearSheetBinding(ctx.inst);
            }
        }
        if (previousId) window.__SHEET_INITIAL_ID = previousId;
        else window.__SHEET_INITIAL_ID = null;
        if (previousSheet) {
            if (ctx.inst) ctx.inst.loadError = null;
            window.__LOADED_SHEET = previousSheet;
            window.__SHEET_LOAD_ERROR = null;
        } else {
            var loadError = {
                message: message,
                status: (err && err.status) || 0,
                code: (err && err.code) || '',
                requestedId: id
            };
            if (ctx.inst) ctx.inst.loadError = loadError;
            window.__SHEET_LOAD_ERROR = loadError;
        }
        if (previousSheet) gbSheetRenderWorkbook(ctx, host, previousSheet, null);
        if (!host) return;
        gbSheetShowLoadError(host, {
            message: message || _t('sheet-sidebar-load-error', 'Error loading sheets.'),
            status: (err && err.status) || 0,
            code: (err && err.code) || '',
            preserveHost: !!previousSheet,
            onRetry: function () { loadSheet(id, cell); }
        });
    });
}
function getLiveSheetId(arg) {
    var ctx = _sheetCtx(arg);
    if (ctx.inst) {
        return (ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) || ctx.inst.sheetId || null;
    }
    return (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || window.__SHEET_INITIAL_ID || null;
}
document.addEventListener("htmx:configRequest", function (event) {
    var detail = event.detail || {};
    var parameters = detail.parameters || {};
    if (detail.headers && !detail.headers["X-CSRF-Token"]) {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) detail.headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    var ctx = _sheetCtx(detail.elt);
    // #4133 — do not stamp sheet ids/worksheet indexes on another app's request.
    if (ctx.foreign) return;
    var live = getLiveSheetId(ctx);
    if (live && live !== "current") {
        ["id", "sheet_id"].forEach(function (key) {
            if (parameters[key] === "current") parameters[key] = live;
        });
    }
    if (ctx.inst && typeof ctx.inst.worksheetIndex === "number") {
        parameters.worksheet_index = ctx.inst.worksheetIndex;
    } else if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
        parameters.worksheet_index = window.SheetCore.wsIndex();
    } else {
        var tabs = _q(ctx, "#worksheet-tabs") || document.getElementById("worksheet-tabs");
        if (tabs && tabs.dataset.activeIndex !== undefined) {
            parameters.worksheet_index = parseInt(tabs.dataset.activeIndex, 10) || 0;
        }
    }
});
/* #3844 — the AI answer carries a typed proposal (action + data). Show it as a
 * before/after preview and write only after the user approves it. The generic
 * mutation listener below deliberately skips /api/sheet/ai: an answer is not a
 * workbook change and must never trigger a silent reload. */
function gbSheetAiColName(index) {
    var n = Number(index);
    var name = "";
    if (!isFinite(n) || n < 0) return "A";
    n += 1;
    while (n > 0) {
        var remainder = (n - 1) % 26;
        name = String.fromCharCode(65 + remainder) + name;
        n = Math.floor((n - 1) / 26);
    }
    return name;
}
function gbSheetAiRange(ref) {
    var parts = String(ref || "").trim().split(":");
    var start = gbSheetParseA1(parts[0]);
    if (!start) return null;
    var end = gbSheetParseA1(parts[1] || parts[0]) || start;
    return {
        startRow: Math.min(start.row, end.row),
        startCol: Math.min(start.col, end.col),
        endRow: Math.max(start.row, end.row),
        endCol: Math.max(start.col, end.col)
    };
}
function gbSheetAiCell(ctx, row, col) {
    var inst = (ctx && ctx.inst) || (window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance && window.SheetDefaults.getActiveSheetInstance()) || null;
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    var key = row + "," + col;
    var data = null;
    if (grid && grid.cells && typeof grid.cells.get === "function") data = grid.cells.get(key) || null;
    if (!data && inst && inst.loadedSheet) {
        var ws = inst.loadedSheet.worksheets && inst.loadedSheet.worksheets[inst.worksheetIndex];
        if (ws && ws.data) data = ws.data[key] || null;
    }
    if (!data) return { value: "", formula: "" };
    return {
        value: data.value != null ? String(data.value) : (data.v != null ? String(data.v) : ""),
        formula: data.formula != null ? String(data.formula) : (data.f != null ? String(data.f) : "")
    };
}
function gbSheetAiText(cell) {
    return cell && (cell.formula || cell.value) ? String(cell.formula || cell.value) : "";
}
function gbSheetAiChanges(action, data, ctx) {
    if (!data || typeof data !== "object") return { error: "invalid" };
    var inst = (ctx && ctx.inst) || (window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance && window.SheetDefaults.getActiveSheetInstance()) || null;
    var sheetId = String((inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || window.__LOADED_SHEET && window.__LOADED_SHEET.id || "");
    var declared = data.file_id || data.sheet_id;
    if (declared && sheetId && String(declared) !== sheetId) return { error: "workbook" };
    if (data.worksheet_index != null && inst && typeof inst.worksheetIndex === "number" &&
        Number(data.worksheet_index) !== inst.worksheetIndex) return { error: "workbook" };
    var changes = [];
    var seen = Object.create(null);
    function add(ref, value, formula) {
        var pos = gbSheetParseA1(ref);
        if (!pos) return false;
        var before = gbSheetAiCell(ctx, pos.row, pos.col);
        var address = gbSheetAiColName(pos.col) + (pos.row + 1);
        if (seen[address]) return true;
        seen[address] = true;
        changes.push({
            ref: address,
            row: pos.row,
            col: pos.col,
            before: gbSheetAiText(before),
            after: String(value),
            formula: !!formula
        });
        return true;
    }
    if (action === "sheet.cell.set") {
        if (!data.cell || !add(data.cell, data.value == null ? "" : data.value, false)) return { error: "invalid" };
    } else if (action === "sheet.formula.set") {
        if (!data.cell || !add(data.cell, data.formula == null ? "" : data.formula, true)) return { error: "invalid" };
    } else if (action === "sheet.range.set" || action === "sheet.cells.set") {
        var range = gbSheetAiRange(data.range || data.cell);
        var rows = data.values != null ? data.values : data.rows;
        if (!range || !Array.isArray(rows) || !rows.length) return { error: "invalid" };
        var matrix = Array.isArray(rows[0]) ? rows : [rows];
        for (var r = 0; r < matrix.length; r += 1) {
            var row = matrix[r];
            if (!Array.isArray(row)) return { error: "invalid" };
            for (var c = 0; c < row.length; c += 1) {
                add(gbSheetAiColName(range.startCol + c) + (range.startRow + r + 1), row[c] == null ? "" : row[c], false);
            }
        }
        if (data.value != null && !changes.length) add(data.cell, data.value, false);
    } else {
        return { error: "unsupported" };
    }
    if (!changes.length) return { error: "invalid" };
    return { changes: changes };
}
function gbSheetAiWriteLocal(ctx, change, text) {
    var inst = (ctx && ctx.inst) || null;
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    if (!grid || !grid.cells || typeof grid.cells.set !== "function") return;
    var value = text == null ? "" : String(text);
    var isFormula = value.charAt(0) === "=";
    if (window.SheetClipboard && typeof window.SheetClipboard.writeCell === "function") {
        window.SheetClipboard.writeCell(grid, change.row, change.col, value, isFormula);
    } else {
        grid.cells.set(change.row + "," + change.col, isFormula ? { value: "", formula: value } : { value: value });
    }
    var node = grid.bodyInner ? grid.bodyInner.querySelector('[data-row="' + change.row + '"][data-col="' + change.col + '"]') : null;
    if (node) node.textContent = value;
}
/* #3844 — only an acknowledged write may claim that the proposal was applied.
 * The shared editor commit (#3851, `commitCellEdit` in js/constants/06_boot.js)
 * defines the contract: queued (offline), stale and unrecognised replies never
 * count as a save. A queued write still owns its local value (the retry queue
 * replays it) but the proposal must stay pending instead of announcing an edit
 * the workbook never stored. */
function gbSheetAiWriteState(result) {
    if (!result || typeof result !== "object") return "rejected";
    if (result.queued === true) return "queued";
    if (result.stale === true) return "stale";
    if (result.ok === false || result.success === false) return "rejected";
    if (result.ok === true || result.success === true) return "committed";
    return "rejected";
}
function gbSheetAiRepaint(ctx) {
    var inst = (ctx && ctx.inst) || null;
    var grid = (inst && inst.grid) || window.SheetVirtualGrid;
    if (!grid) return;
    grid.lastRenderedRange = null;
    if (typeof grid.requestRange === "function") {
        try { grid.requestRange(window.SheetDefaults && window.SheetDefaults.markSheetRecalc); } catch (error) { /* repaint is best effort */ }
    }
}
function gbSheetAiCommit(ctx, changes, options) {
    var inst = (ctx && ctx.inst) || null;
    var api = window.SheetAPI || (window.SheetDefaults && window.SheetDefaults.SheetAPI);
    if (!api || typeof api.updateCell !== "function") return Promise.reject(new Error("SheetAPI unavailable"));
    var undo = options && options.recordUndo ? window.SheetUndo : null;
    var keys = changes.map(function (change) { return change.row + "," + change.col; });
    var bulk = !!(undo && typeof undo.beforeBulk === "function" && typeof undo.recordBulk === "function");
    if (bulk) undo.beforeBulk("AI edit", keys);
    if (bulk && typeof undo.suspend === "function") undo.suspend();
    changes.forEach(function (change) { gbSheetAiWriteLocal(ctx, change, options && options.before ? change.before : change.after); });
    var requests = [];
    try {
        requests = changes.map(function (change) {
            return api.updateCell(change.ref, options && options.before ? change.before : change.after, inst);
        });
    } catch (error) {
        if (bulk && typeof undo.resume === "function") undo.resume();
        if (bulk && typeof undo.cancelBulk === "function") undo.cancelBulk();
        changes.forEach(function (change) { gbSheetAiWriteLocal(ctx, change, change.before); });
        return Promise.reject(error);
    }
    return Promise.all(requests).then(function (results) {
        if (bulk && typeof undo.resume === "function") undo.resume();
        var failed = [];
        var queued = [];
        results.forEach(function (result, index) {
            var state = gbSheetAiWriteState(result);
            if (state === "committed") return;
            // An undo that merely queued did not revert the workbook yet, so it
            // stays a failure like any other unacknowledged write.
            if (state === "queued" && !(options && options.before)) {
                queued.push({ result: result, change: changes[index], state: state });
                return;
            }
            failed.push({ result: result, change: changes[index], state: state });
        });
        if (failed.length || queued.length) {
            if (bulk && typeof undo.cancelBulk === "function") undo.cancelBulk();
            failed.forEach(function (item) { gbSheetAiWriteLocal(ctx, item.change, item.change.before); });
            gbSheetAiRepaint(ctx);
            var first = failed[0] || queued[0];
            var error = new Error((first.result && (first.result.error || first.result.code)) || "write failed");
            error.state = first.state;
            error.ref = first.change.ref;
            throw error;
        }
        if (bulk) undo.recordBulk();
        if (undo && typeof undo.updateButtons === "function") undo.updateButtons();
        gbSheetAiRepaint(ctx);
        return results;
    }, function (error) {
        if (bulk && typeof undo.resume === "function") undo.resume();
        if (bulk && typeof undo.cancelBulk === "function") undo.cancelBulk();
        changes.forEach(function (change) { gbSheetAiWriteLocal(ctx, change, change.before); });
        gbSheetAiRepaint(ctx);
        throw error;
    });
}
function gbSheetAiButtons(proposal, panel) {
    var box = proposal.element.querySelector("[data-sheet-ai-actions]");
    if (!box) return null;
    return box;
}
function gbSheetAiSetStatus(proposal, message, state) {
    var status = proposal.element && proposal.element.querySelector("[data-sheet-ai-status]");
    if (status) status.textContent = message || "";
    if (proposal.element && state) proposal.element.setAttribute("data-state", state);
}
function gbSheetAiCreateButton(proposal, labelKey, fallback, marker, handler) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "ss-ai-action";
    button.setAttribute("data-sheet-ai-" + marker, "");
    button.style.cssText = "min-height:44px;padding:8px 14px;border-radius:var(--id-radius-sm);border:1px solid var(--sheet-border, #334155);background:var(--sheet-bg-elevated, #1e293b);color:inherit;cursor:pointer;font:inherit;";
    button.textContent = _t(labelKey, fallback);
    button.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        handler();
    });
    return button;
}
function gbSheetAiRender(proposal, panel) {
    var old = panel && panel.querySelector ? panel.querySelector("[data-sheet-ai-proposal]") : null;
    if (old) old.remove ? old.remove() : old.parentNode.removeChild(old);
    var box = document.createElement("div");
    box.className = "ss-ai-proposal";
    box.setAttribute("data-sheet-ai-proposal", "");
    box.setAttribute("data-state", "pending");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", _t("sheet-ai-proposal", "Proposed change"));
    var heading = document.createElement("div");
    heading.className = "ss-ai-proposal-heading";
    heading.textContent = _t("sheet-ai-proposal", "Proposed change");
    box.appendChild(heading);
    var diff = document.createElement("div");
    diff.className = "ss-ai-diff";
    diff.setAttribute("data-sheet-ai-diff", "");
    proposal.changes.forEach(function (change) {
        var line = document.createElement("div");
        line.className = "ss-ai-diff-line";
        line.setAttribute("data-sheet-ai-change", change.ref);
        line.textContent = change.ref + " · " + (change.before || _t("sheet-ai-empty-cell", "(empty)")) + " → " + change.after;
        diff.appendChild(line);
    });
    box.appendChild(diff);
    var actions = document.createElement("div");
    actions.className = "ss-ai-proposal-actions";
    actions.setAttribute("data-sheet-ai-actions", "");
    var apply = gbSheetAiCreateButton(proposal, "action-apply", "Apply", "apply", function () { gbSheetAiApply(proposal); });
    var discard = gbSheetAiCreateButton(proposal, "sheet-ai-discard", "Discard", "discard", function () { gbSheetAiDiscard(proposal); });
    var undo = gbSheetAiCreateButton(proposal, "action-undo", "Undo", "undo", function () { gbSheetAiUndo(proposal); });
    undo.disabled = true;
    undo.setAttribute("disabled", "");
    actions.appendChild(apply);
    actions.appendChild(discard);
    actions.appendChild(undo);
    box.appendChild(actions);
    var status = document.createElement("div");
    status.className = "ss-ai-proposal-status";
    status.setAttribute("data-sheet-ai-status", "");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    box.appendChild(status);
    proposal.element = box;
    panel.appendChild(box);
    return box;
}
function gbSheetAiRefresh(proposal) {
    var ctx = _sheetCtx(proposal.panel);
    var parsed = gbSheetAiChanges(proposal.action, proposal.data, ctx);
    if (parsed.error || !gbSheetAiBound(proposal, ctx)) {
        gbSheetAiSetStatus(proposal, _t("sheet-ai-stale-workbook", "This AI request belongs to another workbook. Close and reopen the assistant."), "stale");
        return;
    }
    proposal.changes = parsed.changes;
    proposal.revision = gbSheetAiRevision(proposal.sheetId);
    proposal.state = "pending";
    gbSheetAiRender(proposal, proposal.renderHost || proposal.panel);
    var apply = proposal.element.querySelector("[data-sheet-ai-apply]");
    if (apply) apply.disabled = false;
    gbSheetAiSetStatus(proposal, "", "pending");
}
function gbSheetAiRevision(sheetId) {
    var version = window.SheetVersion;
    return version && typeof version.cursor === "function" ? version.cursor(sheetId) : null;
}
function gbSheetAiBound(proposal, ctx) {
    var inst = (ctx && ctx.inst) || proposal.inst || null;
    var live = String((inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "");
    if (proposal.sheetId && live && proposal.sheetId !== live) return false;
    if (inst && typeof inst.worksheetIndex === "number" && proposal.worksheetIndex != null &&
        Number(inst.worksheetIndex) !== Number(proposal.worksheetIndex)) return false;
    return true;
}
function gbSheetAiStale(proposal) {
    proposal.state = "stale";
    proposal.applying = false;
    var apply = proposal.element.querySelector("[data-sheet-ai-apply]");
    if (apply) apply.disabled = true;
    if (apply) apply.setAttribute("disabled", "");
    var refresh = proposal.element.querySelector("[data-sheet-ai-refresh]");
    if (!refresh) {
        refresh = gbSheetAiCreateButton(proposal, "sheet-ai-refresh-proposal", "Refresh proposal", "refresh", function () { gbSheetAiRefresh(proposal); });
        var box = gbSheetAiButtons(proposal);
        if (box) box.appendChild(refresh);
    }
    gbSheetAiSetStatus(proposal, _t("sheet-ai-stale-preview", "The cell changed while the proposal waited. Refresh it before applying."), "stale");
}
function gbSheetAiApply(proposal) {
    if (!proposal || proposal.state !== "pending" || proposal.applying) return;
    var ctx = _sheetCtx(proposal.panel);
    if (!gbSheetAiBound(proposal, ctx)) {
        gbSheetAiStale(proposal);
        return;
    }
    if (proposal.revision != null) {
        var liveRevision = gbSheetAiRevision(proposal.sheetId);
        if (liveRevision != null && liveRevision !== proposal.revision) {
            gbSheetAiStale(proposal);
            return;
        }
    }
    for (var i = 0; i < proposal.changes.length; i += 1) {
        if (gbSheetAiText(gbSheetAiCell(ctx, proposal.changes[i].row, proposal.changes[i].col)) !== proposal.changes[i].before) {
            gbSheetAiStale(proposal);
            return;
        }
    }
    var apply = proposal.element.querySelector("[data-sheet-ai-apply]");
    var discard = proposal.element.querySelector("[data-sheet-ai-discard]");
    if (apply) apply.disabled = true;
    if (discard) discard.disabled = true;
    proposal.applying = true;
    gbSheetAiSetStatus(proposal, _t("sheet-ai-applying", "Applying the proposed change…"), "applying");
    gbSheetAiCommit(ctx, proposal.changes, { recordUndo: true }).then(function () {
        proposal.applying = false;
        proposal.state = "applied";
        proposal.element.setAttribute("data-state", "applied");
        var undo = proposal.element.querySelector("[data-sheet-ai-undo]");
        if (undo) { undo.disabled = false; undo.removeAttribute("disabled"); }
        if (discard) discard.disabled = false;
        gbSheetAiSetStatus(proposal, _t("sheet-ai-applied", "Change applied."), "applied");
    }, function (error) {
        proposal.applying = false;
        // The workbook refused because it changed first: the preview is no
        // longer the truth, so offer a refresh instead of a blind retry.
        if (error && error.state === "stale") {
            gbSheetAiStale(proposal);
            return;
        }
        proposal.state = "pending";
        if (apply) { apply.disabled = false; apply.removeAttribute("disabled"); }
        if (discard) discard.disabled = false;
        if (error && error.state === "queued") {
            var queuedRef = error.ref || (proposal.changes[0] && proposal.changes[0].ref) || "";
            gbSheetAiSetStatus(proposal, _t("sheet-cell-update-queued",
                "{cell} was not saved yet — the change is queued for the next connection.",
                { cell: queuedRef }), "queued");
            return;
        }
        gbSheetAiSetStatus(proposal, _t("sheet-ai-apply-failed", "The change was not saved. Try again.") + (error && error.message ? " (" + error.message + ")" : ""), "error");
    });
}
function gbSheetAiUndo(proposal) {
    if (!proposal || proposal.state !== "applied" || proposal.applying) return;
    var ctx = _sheetCtx(proposal.panel);
    var undo = window.SheetUndo;
    var handled = false;
    if (undo && typeof undo.undo === "function") {
        try { handled = undo.undo() === true; } catch (error) { handled = false; }
    }
    if (handled) {
        proposal.state = "undone";
        gbSheetAiSetStatus(proposal, _t("sheet-ai-undone", "Change undone."), "undone");
        return;
    }
    proposal.applying = true;
    gbSheetAiSetStatus(proposal, _t("sheet-ai-applying", "Applying the proposed change…"), "applying");
    gbSheetAiCommit(ctx, proposal.changes, { recordUndo: false, before: true }).then(function () {
        proposal.applying = false;
        proposal.state = "undone";
        gbSheetAiSetStatus(proposal, _t("sheet-ai-undone", "Change undone."), "undone");
        var button = proposal.element.querySelector("[data-sheet-ai-undo]");
        if (button) { button.disabled = true; button.setAttribute("disabled", ""); }
    }, function () {
        proposal.applying = false;
        gbSheetAiSetStatus(proposal, _t("sheet-ai-undo-failed", "The change could not be undone. Try again."), "error");
    });
}
function gbSheetAiDiscard(proposal) {
    if (!proposal || proposal.applying) return;
    proposal.state = "discarded";
    if (proposal.element && proposal.element.parentNode) proposal.element.parentNode.removeChild(proposal.element);
    var field = proposal.panel && proposal.panel.querySelector ? proposal.panel.querySelector("textarea, input[name='command']") : null;
    if (field && typeof field.focus === "function") field.focus();
    var notice = proposal.panel && proposal.panel.querySelector ? proposal.panel.querySelector("[data-sheet-ai-discard-note]") : null;
    if (!notice && proposal.panel) {
        notice = document.createElement("div");
        notice.setAttribute("data-sheet-ai-discard-note", "");
        notice.setAttribute("role", "status");
        notice.setAttribute("aria-live", "polite");
        proposal.panel.appendChild(notice);
    }
    if (notice) notice.textContent = _t("sheet-ai-discarded", "Proposal discarded.");
}
function gbSheetAiPanelFor(target) {
    if (!target) return null;
    if (target.closest) return target.closest("#ai-panel") || target;
    return target;
}
function gbSheetAiResultSnapshot(detail) {
    var elt = detail && detail.elt;
    var form = elt && elt.tagName === "FORM"
        ? elt
        : (elt && elt.closest ? elt.closest("form") : null);
    return form && form.__sheetAiSnapshot ? form.__sheetAiSnapshot : null;
}
function gbSheetAiHandleResult(detail) {
    var ctx = _sheetCtx(detail.elt);
    var target = _q(ctx, "#ai-response") || document.getElementById("ai-response");
    if (!target) return;
    // #3841 — the answer belongs to the workbook/worksheet/range captured when
    // the dialog opened. If the user switched tabs or workbooks while the model
    // was running, never render an Apply proposal against the new surface.
    var snapshot = gbSheetAiResultSnapshot(detail);
    var stale = snapshot && window.SheetAI && typeof window.SheetAI.staleReason === "function"
        ? window.SheetAI.staleReason(snapshot, detail.elt)
        : "";
    if (stale) {
        var staleProposal = target.querySelector ? target.querySelector("[data-sheet-ai-proposal]") : null;
        if (staleProposal && staleProposal.parentNode) staleProposal.parentNode.removeChild(staleProposal);
        target.setAttribute("role", "alert");
        target.setAttribute("aria-live", "assertive");
        target.setAttribute("data-state", "stale");
        target.textContent = stale;
        return;
    }
    var raw = detail.xhr && detail.xhr.responseText ? detail.xhr.responseText : "";
    var data = null;
    try { data = raw ? JSON.parse(raw) : null; } catch (error) { data = null; }
    var text = data && (data.response || data.result) ? String(data.response || data.result) : raw;
    target.textContent = text;
    var previous = target.querySelector ? target.querySelector("[data-sheet-ai-proposal]") : null;
    if (previous) previous.remove ? previous.remove() : previous.parentNode.removeChild(previous);
    if (!data || (!data.action && !data.data)) return;
    var panel = gbSheetAiPanelFor(target);
    var inst = ctx.inst || null;
    var parsed = gbSheetAiChanges(data.action, data.data, ctx);
    if (parsed.error) {
        var message = parsed.error === "unsupported"
            ? _t("sheet-ai-unsupported", "The assistant proposed a change this dialog cannot apply.")
            : _t("sheet-ai-invalid-proposal", "The assistant's proposal could not be read.");
        var note = document.createElement("div");
        note.className = "ss-ai-proposal-note";
        note.setAttribute("data-sheet-ai-proposal-note", parsed.error);
        note.setAttribute("role", "status");
        note.setAttribute("aria-live", "polite");
        note.textContent = message;
        target.appendChild(note);
        return;
    }
    var proposal = {
        action: data.action,
        data: data.data,
        changes: parsed.changes,
        inst: inst,
        panel: panel,
        renderHost: target,
        sheetId: String((snapshot && snapshot.sheetId) || (inst && ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId)) || (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || ""),
        worksheetIndex: snapshot && snapshot.worksheetIndex != null
            ? snapshot.worksheetIndex
            : (inst && typeof inst.worksheetIndex === "number" ? inst.worksheetIndex : null),
        range: snapshot && snapshot.selection ? snapshot.selection.range : "",
        state: "pending",
        applying: false
    };
    proposal.revision = gbSheetAiRevision(proposal.sheetId);
    gbSheetAiRender(proposal, target);
    target.setAttribute("aria-live", "polite");
}

document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path !== "/api/sheet/ai" || !detail.successful) return;
    gbSheetAiHandleResult(detail);
});

document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    if (!detail.successful) return;
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path.indexOf("/api/sheet/") !== 0) return;
    if (path === "/api/sheet/load" || path === "/api/sheet/load-from-drive") return;
    // #3844 — an AI answer is a proposal, not a sheet mutation: never reload
    // the workbook (and drop unsaved cells) when the assistant answers.
    if (path === "/api/sheet/ai") return;
    var ctx = _sheetCtx(detail.elt);
    if (ctx.foreign || !ctx.inst) return;
    var live = getLiveSheetId(ctx);
    if (live && typeof loadSheet === "function") {
        if (ctx.inst && window.SheetDefaults) window.SheetDefaults.setActiveSheetInstance(ctx.inst);
        loadSheet(live);
    }
});
function withResolvedSheetId(id, cb) {
    if (id && id !== 'current' && id !== 'loading') { cb(id); return; }
    var ctx = _sheetCtx();
    var bound = (ctx.inst && ((ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) || ctx.inst.sheetId)) || null;
    cb(bound && bound !== 'current' && bound !== 'loading' ? bound : null);
}
function openSheetComments() {
    if (!window.GBCollabComments) return;
    var ctx = _sheetCtx();
    var id = getLiveSheetId(ctx);
    withResolvedSheetId(id, function (resolved) {
        if (!resolved) {
            GBModal.alert('Save the spreadsheet first, then open comments.');
            return;
        }
        window.GBCollabComments.open({
            resourceType: 'sheet',
            resourceId: String(resolved),
            title: 'Spreadsheet comments',
            includeChildren: true,
        });
    });
}
function renameSheet(arg) {
    var ctx = _sheetCtx(arg);
    var nameInput = _q(ctx, '#sheetName') || document.getElementById('sheetName');
    if (!nameInput) return;
    var name = nameInput.value.trim();
    var loaded = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET;
    if (!name) { nameInput.value = loaded ? loaded.name : 'Untitled Spreadsheet'; return; }
    var id = getLiveSheetId(ctx);
    if (!id || id === 'current') {
        if (ctx.inst && ctx.inst.loadedSheet) ctx.inst.loadedSheet.name = name;
        if (window.__LOADED_SHEET) window.__LOADED_SHEET.name = name;
        return;
    }
    fetch('/api/sheet/save', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id: id, name: name, action: 'rename' })
    }).then(function(r) {
        return r.json().then(function(j) {
            if (!r.ok) throw new Error((j && j.error) || 'rename failed');
            return j;
        });
    }).then(function(j) {
        if (j && j.success === false) throw new Error((j && j.message) || 'rename failed');
        var renamedId = (j && j.id) || id;
        if (ctx.inst && ctx.inst.loadedSheet) {
            ctx.inst.loadedSheet.name = name;
            ctx.inst.loadedSheet.id = renamedId;
        }
        if (ctx.inst) ctx.inst.sheetId = renamedId;
        if (window.__LOADED_SHEET) {
            window.__LOADED_SHEET.name = name;
            window.__LOADED_SHEET.id = renamedId;
        }
        // A rejected rename never reaches this branch. A successful one is
        // durable, so the card shows the new title immediately (and no old
        // title is left behind) without waiting for a catalogue refresh.
        if (typeof _sheetUpsertWorkbookCard === 'function' && typeof _sheetIsRealWorkbookId === 'function' &&
                _sheetIsRealWorkbookId(renamedId)) {
            var loadedForCount = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET || null;
            var renamedCount = j && typeof j.worksheet_count === 'number'
                ? j.worksheet_count
                : ((loadedForCount && loadedForCount.worksheets) ? loadedForCount.worksheets.length
                    : ((ctx.inst && typeof ctx.inst.worksheetCount === 'number') ? ctx.inst.worksheetCount : 0));
            _sheetUpsertWorkbookCard(ctx, {
                id: renamedId,
                name: name,
                updated_at: (j && j.updated_at) || new Date().toISOString(),
                worksheet_count: renamedCount
            }, id !== renamedId ? id : null);
        }
        sheetNotify('Renamed');
    }).catch(function(err) {
        sheetNotify('Rename failed: ' + (err && err.message ? err.message : 'unknown error'), true);
    });
}

function sheetNotify(message, isError) {
    var notif = document.createElement('div');
    notif.style.cssText = 'position:fixed;bottom:20px;right:20px;background:' +
        (isError ? '#ef4444' : '#10b981') +
        ';color:white;padding:10px 20px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);box-shadow:0 4px 12px rgba(0,0,0,0.3);';
    notif.textContent = message;
    document.body.appendChild(notif);
    setTimeout(function() { notif.remove(); }, isError ? 5000 : 2000);
}
function gbSheetLoadErrorMessage(info) {
    info = info || {};
    var status = Number(info.status) || 0;
    var code = String(info.code || '');
    var message = info.message ? String(info.message) : '';
    if (!status) {
        var httpMatch = /\bHTTP\s*(\d{3})\b/i.exec(message);
        if (httpMatch) status = parseInt(httpMatch[1], 10);
    }
    if (!status) {
        var statusMatch = /(?:^|\b)(401|403|404)(?:\b|$)/.exec(message);
        if (statusMatch) status = parseInt(statusMatch[1], 10);
    }
    if (!code) {
        if (/\bsheet[_\s-]?not[_\s-]?found\b|\bworkbook[_\s-]?not[_\s-]?found\b/i.test(message)) {
            code = 'sheet_not_found';
            if (!status) status = 404;
        } else if (/\bsheet[_\s-]?permission[_\s-]?denied\b|\bpermission denied\b|\bforbidden\b/i.test(message)) {
            code = 'sheet_permission_denied';
            if (!status) status = 403;
        } else if (/\bsheet[_\s-]?unauthenticated\b|\bunauthenticated\b|\bunauthorized\b/i.test(message)) {
            code = 'sheet_unauthenticated';
            if (!status) status = 401;
        }
    }
    var key = 'sheet-load-failed';
    var fallback = 'The spreadsheet could not be loaded.';
    if (code === 'sheet_unauthenticated' || status === 401) {
        key = 'sheet-permission-signin';
        fallback = 'Sign in to open this workbook.';
    } else if (status === 403 || code === 'sheet_permission_denied') {
        key = 'sheet-permission-denied';
        fallback = 'You do not have permission to open this workbook.';
    } else if (status === 404 || code === 'sheet_not_found') {
        key = 'sheet-not-found';
        fallback = 'This workbook was not found.';
    }
    if (status || code) {
        var mapped = typeof _t === 'function' ? _t(key, fallback) : fallback;
        if (mapped && mapped !== key) return mapped;
        return fallback;
    }
    if (message) return message;
    var localized = typeof _t === 'function' ? _t(key, fallback) : fallback;
    return localized && localized !== key ? localized : fallback;
}
function gbSheetShowLoadError(host, info) {
    info = info || {};
    if (!host) return;
    if (!info.preserveHost) host.innerHTML = '';
    var box = document.createElement('div');
    box.className = 'gb-sheet-load-error';
    box.setAttribute('role', 'alert');
    box.style.cssText = 'padding:24px;text-align:center;color:#f87171;' +
        (info.preserveHost ? 'position:sticky;top:0;z-index:10;background:var(--sheet-bg, var(--id-paper));' : '');
    var title = document.createElement('div');
    title.style.cssText = 'font-weight:600;margin-bottom:8px;';
    var hint = document.createElement('div');
    hint.style.cssText = 'font-size: var(--id-text-xs);color:var(--sheet-muted, #94a3b8);margin-bottom:16px;';
    box.appendChild(title);
    box.appendChild(hint);
    var retryButton = null;
    function addRetry(handler) {
        var button = document.createElement('button');
        button.style.cssText = 'padding:6px 14px;border-radius: var(--id-radius-sm);border:1px solid var(--sheet-border, #334155);' +
            'background:var(--sheet-bg-elevated, #1e293b);color:inherit;cursor:pointer;';
        button.addEventListener('click', handler);
        box.appendChild(button);
        retryButton = button;
    }
    if (typeof info.onRetry === 'function') {
        addRetry(function () { info.onRetry(); });
    } else if (info.id && typeof window.loadSheet === 'function') {
        addRetry(function () {
            window.__SHEET_LOAD_ERROR = null;
            window.loadSheet(info.id);
        });
    } else if (info.bucket && info.path && window.WindowManager && window.WindowManager.openDeepLink) {
        addRetry(function () {
            window.__SHEET_LOAD_ERROR = null;
            window.WindowManager.openDeepLink('sheet', { bucket: info.bucket, file: info.path });
        });
    }
    function translate(key, fallback) {
        return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
    }
    function paint() {
        title.textContent = gbSheetLoadErrorMessage(info);
        // #3731 — when the previous workbook is still bound and unchanged, say so;
        // otherwise the historical "nothing was opened" message is accurate.
        hint.textContent = info.preserveHost
            ? translate("sheet-open-failed-kept", "The previous workbook is still open and was not changed. Retry to open the requested file.")
            : translate("sheet-save-nothing-open", "Nothing was opened and nothing can be saved. The Drive file is unchanged.");
        if (retryButton) retryButton.textContent = translate("action-retry", "Retry");
    }
    function relocalize() {
        if (box.isConnected === false) {
            if (document.removeEventListener) {
                document.removeEventListener("localeChanged", relocalize);
                document.removeEventListener("i18n:localeChanged", relocalize);
                document.removeEventListener("gb-sheet-locale", relocalize);
            }
            if (window.removeEventListener) {
                window.removeEventListener("localeChanged", relocalize);
                window.removeEventListener("i18n:localeChanged", relocalize);
                window.removeEventListener("gb-sheet-locale", relocalize);
            }
            return;
        }
        paint();
    }
    if (document.addEventListener) {
        document.addEventListener("localeChanged", relocalize);
        document.addEventListener("i18n:localeChanged", relocalize);
        document.addEventListener("gb-sheet-locale", relocalize);
    }
    if (window.addEventListener) {
        window.addEventListener("localeChanged", relocalize);
        window.addEventListener("i18n:localeChanged", relocalize);
        window.addEventListener("gb-sheet-locale", relocalize);
    }
    paint();
    host.appendChild(box);
}
