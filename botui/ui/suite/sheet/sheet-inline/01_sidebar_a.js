/* Load sidebar dynamically from JSON API and render as HTML */
function _t(key, fallback, params) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback, params);
    var text = fallback || key;
    if (params) {
        Object.keys(params).forEach(function (p) { text = text.split('{' + p + '}').join(params[p]); });
    }
    return text;
}
function _sheetCtx(arg) {
    var D = window.SheetDefaults || {};
    var ev = (typeof event !== 'undefined') ? event : null;
    var node = arg;
    if (node && node.target) node = node.target;
    if (!node || !node.closest) node = ev && ev.target;
    if (!node || !node.closest) node = document.activeElement;
    var body = node && node.closest ? node.closest('[id^="window-body-"]') : null;
    if (!body && arg && arg.windowBody) body = arg.windowBody;
    if (!body && arg && arg.body) body = arg.body;
    var winId = body ? (body.dataset.windowId || body.id.replace('window-body-', '')) : null;
    var inst = winId && D.getSheetInstance ? D.getSheetInstance(winId) : (D.getActiveSheetInstance ? D.getActiveSheetInstance() : null);
    if (!body && inst) body = inst.body;
    if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    return { body: body, inst: inst, winId: winId || (inst && inst.windowId) || null };
}
function _q(ctx, sel) { return ctx && ctx.body ? ctx.body.querySelector(sel) : null; }
/* A1 reference ("B7", "$B$7") → zero-based {row, col}. Deep links carry the
   cell the bot is talking about, while the grid API addresses cells by index. */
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
/* Select and scroll to a zero-based grid position. */
function gbSheetApplyCell(pos, ctx) {
    var inst = ctx && (ctx.inst || ctx.grid ? ctx : null);
    if (ctx && ctx.instance) inst = ctx.instance;
    var grid = (inst && inst.grid) || (ctx && ctx.grid) || (window.SheetDefaults && window.SheetDefaults.getActiveSheetInstance && (window.SheetDefaults.getActiveSheetInstance() || {}).grid) || window.SheetVirtualGrid;
    if (!grid || typeof grid.selectCell !== 'function') return false;
    grid.selectCell(pos.row, pos.col);
    return true;
}
/* Select and scroll to an A1 reference after a workbook load (#2271). */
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
/* Runs when the grid's deferred default selection fires: a requested cell wins
   over the default A1, and the request is cleared either way. */
function gbSheetConsumePendingCell() {
    var ref = window.__SHEET_PENDING_CELL;
    if (!ref) return false;
    window.__SHEET_PENDING_CELL = null;
    var pos = gbSheetParseA1(ref);
    return pos ? gbSheetApplyCell(pos) : false;
}
function newSheet(arg) {
    var ctx = _sheetCtx(arg);
    // #3052 — the previous workbook must not answer currentSheetId while the
    // new one is being created.
    if (ctx.inst) ctx.inst.loadedSheet = null;
    fetch('/api/sheet/new').then(function(r){ return r.json(); }).then(function(s){
        if (ctx.inst) {
            // #3052 — one write path, and the title must follow the new id: the
            // deleted/previous workbook's name used to stay in #sheetName over
            // a fresh blank draft.
            if (window.SheetDefaults && window.SheetDefaults.bindSheet) window.SheetDefaults.bindSheet(ctx.inst, s.id, s);
            else { ctx.inst.loadedSheet = s; ctx.inst.sheetId = s.id; }
            if (window.SheetDefaults) window.SheetDefaults.setActiveSheetInstance(ctx.inst);
        }
        var titleField = _q(ctx, '#sheetName') || document.getElementById('sheetName');
        if (titleField) titleField.value = (s && s.name) || _t('sheet-untitled', 'Untitled Spreadsheet');
        window.__LOADED_SHEET = s;
        window.__SHEET_INITIAL_ID = s.id;
        if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(ctx.inst);
        var host = _q(ctx, '#sheet-content') || document.getElementById('sheet-content');
        if (!host) return;
        host.innerHTML = '';
        var VG = (ctx.inst && ctx.inst.grid) || window.SheetVirtualGrid;
        if (VG) {
            VG.cells = new Map();
            VG.pool = [];
            VG.usedCount = 0;
            // #3052 — keep the sequence monotonic: a range read issued for the
            // previous workbook must never be applied to this one, and resetting
            // the counter to 0 let both use the same seq.
            VG.requestSeq = (VG.requestSeq || 0) + 1;
            VG.lastRenderedRange = null;
            VG.selectedRow = 0;
            VG.selectedCol = 0;
            VG.editingCell = null;
            VG.selectionOverlay = null;
            VG.headerColPool = [];
            VG.init(host);
            if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
            if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
            if (window.SheetNotes && window.SheetNotes.wire) window.SheetNotes.wire();
        }
    })
      .catch(function (fetchError) {
        window.gbLogError ? gbLogError(fetchError, "newSheet")
                            : console.error("newSheet", fetchError);
      });
}
function loadSidebar(arg) {
    var ctx = _sheetCtx(arg);
    var el = _q(ctx, '#sidebar-files') || document.getElementById('sidebar-files');
    if (!el) return;
    fetch('/api/sheet/list').then(function(r){ return r.json(); }).then(function(items){
        if (!items || items.length === 0) {
            el.innerHTML = '<div class="ss-empty-hint" style="padding:24px;text-align:center;color:var(--sheet-muted, var(--id-gray-400));font-style:italic;">' + _t('sheet-none', 'No spreadsheets yet. Create one to start.') + '</div>';
            return;
        }
        var html = '<div class="ss-sidebar"><div class="ss-sidebar-header" style="display:flex;justify-content:space-between;align-items:center;padding:12px;border-bottom:1px solid var(--sheet-border, var(--id-ink));"><h3 style="margin:0;color:var(--sheet-fg, var(--id-gray-100));font-size: var(--id-text-sm);">' + _t('sheet-my-sheets', 'My Sheets') + '</h3><button class="btn-icon" onclick="newSheet()" style="background:var(--id-success);color:white;border:none;padding:4px 10px;border-radius: var(--id-radius-sm);cursor:pointer;font-size: var(--id-text-xs);">' + _t('sheet-new', '+ New') + '</button></div><div class="ss-sidebar-body" style="padding:8px;display:flex;flex-direction:column;gap:8px;max-height:calc(100vh - 200px);overflow-y:auto;">';
        for (var i = 0; i < items.length; i++) {
            var m = items[i];
            html += '<div class="ss-metadata-card" onclick="loadSheet(\'' + m.id + '\')" style="padding:12px;border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);background:var(--sheet-bg-elevated, var(--id-ink));cursor:pointer;"><div style="font-weight:600;color:var(--sheet-fg, var(--id-gray-100));">' + escHtml(m.name) + '</div><div style="font-size: var(--id-text-xs);color:var(--sheet-muted, var(--id-gray-400));margin-top:4px;">' + _t('sheet-sheets-count', '{0} sheet(s)', { count: m.worksheet_count || 0 }) + '</div></div>';
        }
        html += '</div></div>';
        el.innerHTML = html;
    }).catch(function(){
        el.innerHTML = '<div style="padding:24px;text-align:center;color:var(--sheet-muted, var(--id-gray-400));font-style:italic;">' + _t('sheet-sidebar-load-error', 'Error loading sheets.') + '</div>';
    });
}
function escHtml(s) { return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;'); }
function openSheetPanel(panel) {
    var ctx = _sheetCtx();
    var sheet = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET;
    if (!sheet) {
        var host = _q(ctx, '#sheet-content') || document.getElementById('sheet-content');
        if (host) host.innerHTML = '<div style="padding:20px;color:var(--id-danger-icon);text-align:center;">' + _t('sheet-sidebar-load-first', 'Load a spreadsheet first.') + '</div>';
        return;
    }
    var panelHost = _q(ctx, '#sheet-content') || document.getElementById('sheet-content');
    if (!panelHost) return;
    if (window.GBSheetRefreshPanel) {
        window.GBSheetRefreshPanel(panel).catch(function () {
            panelHost.innerHTML = '<div style="padding:20px;color:var(--id-danger-icon);text-align:center;">' + _t('sheet-panel-load-error', 'Error loading panel.') + '</div>';
        });
        return;
    }
    fetch('/suite/sheet/fragments/' + panel, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(sheet)
    }).then(function(r){ return r.text(); }).then(function(html){ panelHost.innerHTML = html; })
    .catch(function(){ panelHost.innerHTML = '<div style="padding:20px;color:var(--id-danger-icon);text-align:center;">' + _t('sheet-panel-load-error', 'Error loading panel.') + '</div>'; });
}
function loadSheet(id, cell) {
    var ctx = _sheetCtx();
    var D = window.SheetDefaults || {};
    // #3052 — "current"/"loading" are boot placeholders, not documents. A late
    // caller that resolved one (the post-HTMLX reload path did) reset a window
    // that already showed a workbook, and every later read then targeted
    // /api/sheet/current/window. Never load a placeholder into a window.
    if (typeof D.isRealSheetId === "function" && !D.isRealSheetId(id)) return;
    var openToken = (typeof D.beginSheetOpen === "function") ? D.beginSheetOpen(ctx.inst, id) : null;
    if (ctx.inst) {
        // #3052 — keep the id monotonic and drop the previous snapshot:
        // currentSheetId() prefers loadedSheet.id, so keeping it made every read
        // during the load target the workbook that was being replaced.
        if (typeof D.bindSheet === "function") D.bindSheet(ctx.inst, id, null);
        else { ctx.inst.sheetId = id; ctx.inst.loadedSheet = null; }
        ctx.inst.worksheetIndex = 0;
        if (window.SheetDefaults) window.SheetDefaults.setActiveSheetInstance(ctx.inst);
    }
    window.__SHEET_INITIAL_ID = id;
    // #3052 — invalidate any in-flight read for the workbook being replaced
    // before the fetch, not only once the new one has rendered.
    var liveGrid = (ctx.inst && ctx.inst.grid) || window.SheetVirtualGrid;
    if (liveGrid) liveGrid.requestSeq = (liveGrid.requestSeq || 0) + 1;
    try { sessionStorage.setItem("sheet_active_index", "0"); } catch (_) { window.gbLogError ? gbLogError(_, "loadSheet") : console.error("loadSheet", _); }
    document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: 0, windowId: ctx.winId }, bubbles: true }));
    var host = _q(ctx, '#sheet-content') || document.getElementById('sheet-content');
    if (host) host.innerHTML = '<div style="padding:20px;color:var(--sheet-muted, var(--id-gray-400));text-align:center;">' + _t('sheet-loading', 'Loading...') + '</div>';
    fetch('/api/sheet/load?id=' + encodeURIComponent(id)).then(function(r){
        return r.json().then(function(j) {
            if (!r.ok) throw new Error((j && j.error) || ('HTTP ' + r.status));
            return j;
        });
    }).then(function(sheet){
        // #3052 — a newer open owns the window now; this reply is stale.
        if (typeof D.isSheetOpenCurrent === "function" && !D.isSheetOpenCurrent(ctx.inst, openToken)) return;
        if (ctx.inst) {
            if (typeof D.bindSheet === "function") D.bindSheet(ctx.inst, (sheet && sheet.id) || id, sheet);
            else { ctx.inst.loadedSheet = sheet; ctx.inst.sheetId = (sheet && sheet.id) || id; }
        }
        if (typeof D.endSheetOpen === "function") D.endSheetOpen(ctx.inst, openToken);
        window.__LOADED_SHEET = sheet;
        if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(ctx.inst);
        var titleInput = _q(ctx, '#sheetName') || document.getElementById('sheetName');
        if (titleInput && sheet && sheet.name) titleInput.value = sheet.name;
        if (!host) return;
        host.innerHTML = '';
        var VG = (ctx.inst && ctx.inst.grid) || window.SheetVirtualGrid;
        if (VG) {
            VG.cells = new Map();
            VG.pool = [];
            VG.usedCount = 0;
            // #3052 — keep the sequence monotonic: a range read issued for the
            // previous workbook must never be applied to this one, and resetting
            // the counter to 0 let both use the same seq.
            VG.requestSeq = (VG.requestSeq || 0) + 1;
            VG.lastRenderedRange = null;
            VG.selectedRow = 0;
            VG.selectedCol = 0;
            VG.editingCell = null;
            VG.selectionOverlay = null;
            VG.headerColPool = [];
            VG.init(host);
            if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
            if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
            var loaded = (ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET;
            if (loaded && loaded.worksheets && loaded.worksheets.length > 0) {
                var ws = loaded.worksheets[0];
                if (ws.data) {
                    for (var cellRef in ws.data) { VG.cells.set(cellRef, ws.data[cellRef]); }
                }
                VG.requestSeq++;
                VG.totalRows = Math.max(VG.totalRows, 50);
                VG.render();
                if (window.SheetAdvanced && window.SheetAdvanced.sync) window.SheetAdvanced.sync();
                document.dispatchEvent(new CustomEvent("gb-sheet-tab", { detail: { index: 0, windowId: ctx.winId }, bubbles: true }));
            }
            // #3052 — the context menu binds to the grid body, so it must run
            // after VG.init/render replaced the old one.
            if (window.SheetNotes && window.SheetNotes.wire) window.SheetNotes.wire();
            if (cell) gbSheetGotoCell(cell, ctx.inst || VG);
        }
    }).catch(function(){
        var De = window.SheetDefaults || {};
        if (typeof De.endSheetOpen === "function") De.endSheetOpen(ctx.inst, openToken);
        if (host) host.innerHTML = '<div style="padding:20px;color:var(--id-danger-icon);text-align:center;">Error loading sheet.</div>';
    });
}
function getLiveSheetId(arg) {
    var ctx = _sheetCtx(arg);
    if (ctx.inst) {
        return (ctx.inst.loadedSheet && ctx.inst.loadedSheet.id) || ctx.inst.sheetId || null;
    }
    return (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || window.__SHEET_INITIAL_ID || null;
}
// Toolbar modals hardcode id="current"; rewrite it to the live sheet id once
// per HTMX request so the modal/form targets the open workbook (#2270).
document.addEventListener("htmx:configRequest", function (event) {
    var parameters = (event.detail && event.detail.parameters) || {};
    var ctx = _sheetCtx(event.detail && event.detail.elt);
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
// Sheet AI answers are JSON; render the text in #ai-response in that window.
document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path !== "/api/sheet/ai" || !detail.successful) return;
    var text = "";
    try {
        var data = JSON.parse(detail.xhr.responseText);
        text = data.response || data.result || "";
    } catch (error) {
        text = detail.xhr.responseText;
    }
    var ctx = _sheetCtx(detail.elt);
    var target = _q(ctx, "#ai-response") || document.getElementById("ai-response");
    if (target) target.textContent = text;
});

document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    if (!detail.successful) return;
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path.indexOf("/api/sheet/") !== 0) return;
    if (path === "/api/sheet/load" || path === "/api/sheet/load-from-drive") return;
    var ctx = _sheetCtx(detail.elt);
    var live = getLiveSheetId(ctx);
    if (live && typeof loadSheet === "function") {
        // preserve context by setting active before reloading this window
        if (ctx.inst && window.SheetDefaults) window.SheetDefaults.setActiveSheetInstance(ctx.inst);
        loadSheet(live);
    }
});
/* #3052 — "current" is the boot placeholder, not a workbook. Asking the server
   to resolve it picked the caller's newest workbook, so a panel opened from a
   freshly opened shared workbook acted on the wrong document. Resolve from the
   live instance only and refuse while the window is still unbound. */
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
    }).then(function() {
        if (ctx.inst && ctx.inst.loadedSheet) ctx.inst.loadedSheet.name = name;
        if (window.__LOADED_SHEET) window.__LOADED_SHEET.name = name;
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
function gbSheetShowLoadError(host, info) {
    info = info || {};
    if (!host) return;
    host.innerHTML = '';
    var box = document.createElement('div');
    box.className = 'gb-sheet-load-error';
    box.style.cssText = 'padding:24px;text-align:center;color:#f87171;';
    var title = document.createElement('div');
    title.style.cssText = 'font-weight:600;margin-bottom:8px;';
    title.textContent = info.message || 'The spreadsheet could not be loaded.';
    var hint = document.createElement('div');
    hint.style.cssText = 'font-size: var(--id-text-xs);color:var(--sheet-muted, #94a3b8);margin-bottom:16px;';
    hint.textContent = (typeof window.gbT === "function" ? window.gbT("sheet-save-nothing-open", "Nothing was opened and nothing can be saved. The Drive file is unchanged.") : "Nothing was opened and nothing can be saved. The Drive file is unchanged.");
    box.appendChild(title);
    box.appendChild(hint);
    if (info.bucket && info.path && window.WindowManager && window.WindowManager.openDeepLink) {
        var retry = document.createElement('button');
        retry.textContent = (typeof window.gbT === "function" ? window.gbT("action-retry", "Retry") : "Retry");
        retry.style.cssText = 'padding:6px 14px;border-radius: var(--id-radius-sm);border:1px solid var(--sheet-border, #334155);' +
            'background:var(--sheet-bg-elevated, #1e293b);color:inherit;cursor:pointer;';
        retry.addEventListener('click', function () {
            window.__SHEET_LOAD_ERROR = null;
            window.WindowManager.openDeepLink('sheet', { bucket: info.bucket, file: info.path });
        });
        box.appendChild(retry);
    }
    host.appendChild(box);
}
