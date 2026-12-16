(function(){
  var D = window.SheetDefaults = window.SheetDefaults || {};
  window.__SHEET_INSTANCES__ = window.__SHEET_INSTANCES__ || {};
  var bodyEl = document.currentScript ? document.currentScript.closest('[id^="window-body-"]') : null;
  var winId = bodyEl ? (bodyEl.dataset.windowId || bodyEl.id.replace('window-body-', '')) : '';
  var sheetData = (window.__SHEET_DATA_MAP || {})[winId];
  var inst = null;
  if (winId && D.ensureSheetInstance) {
    inst = D.ensureSheetInstance(winId);
    inst.body = bodyEl;
  } else if (winId) {
    inst = window.__SHEET_INSTANCES__[winId] = window.__SHEET_INSTANCES__[winId] || { windowId: winId, body: bodyEl, worksheetIndex: 0 };
  }
  function q(sel) { return bodyEl ? bodyEl.querySelector(sel) : document.querySelector(sel); }
  function loadFilesSidebar() {
    setTimeout(function () {
      if (typeof loadSidebar === 'function') loadSidebar(bodyEl || inst);
    }, 100);
  }
  function setState(obj) {
    var D = window.SheetDefaults || {};
    var keepBinding = true;
    if (inst && ('loadedSheet' in obj || 'sheetId' in obj)) {
      var nextId = ('sheetId' in obj) ? obj.sheetId : inst.sheetId;
      var nextLoaded = ('loadedSheet' in obj) ? obj.loadedSheet : undefined;
      var landed = true;
      if (typeof D.bindSheet === 'function') {
        landed = D.bindSheet(inst, nextId, nextLoaded);
      } else {
        var realNext = !(nextId === '' || nextId === 'current' || nextId === 'loading' || nextId == null);
        var realCur = !!(inst.loadedSheet && inst.loadedSheet.id) || !(inst.sheetId === '' || inst.sheetId === 'current' || inst.sheetId === 'loading' || !inst.sheetId);
        if (!realNext && realCur) landed = false;
        if (landed) {
          inst.sheetId = nextId;
          if (nextLoaded !== undefined) inst.loadedSheet = nextLoaded || null;
        }
      }
      if (!landed) {
        delete obj.sheetId;
        delete obj.loadedSheet;
        keepBinding = false;
      }
    }
    if (inst) {
      if ('bootPromise' in obj) inst.bootPromise = obj.bootPromise;
      if ('loadError' in obj) inst.loadError = obj.loadError;
      if ('bootCell' in obj) inst.bootCell = obj.bootCell;
      if (D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    }
    if (!keepBinding) return;
    if ('loadedSheet' in obj) window.__LOADED_SHEET = obj.loadedSheet;
    if ('sheetId' in obj) window.__SHEET_INITIAL_ID = obj.sheetId;
    if ('bootPromise' in obj) window.__SHEET_BOOT = obj.bootPromise;
    if ('loadError' in obj) window.__SHEET_LOAD_ERROR = obj.loadError;
    if ('bootCell' in obj) window.__SHEET_BOOT_CELL = obj.bootCell;
  }

  if (sheetData && sheetData.loadError) {
    setState({
      loadError: { message: sheetData.loadError, bucket: sheetData.requestedBucket || '', path: sheetData.requestedPath || '' },
      sheetId: null,
      bootPromise: Promise.resolve()
    });
    return;
  }

  if (sheetData && sheetData.loadedSheet) {
    var sidebar = q('#sheet-sidebar');
    if (sidebar) sidebar.style.display = 'none';
    var ls = sheetData.loadedSheet;
    setState({ loadedSheet: ls, sheetId: ls.id, bootPromise: Promise.resolve() });
    if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
    var nameInput = q('.sheet-name-input') || q('#sheetName');
    if (nameInput && ls.name) nameInput.value = ls.name;
    return;
  }

  var qs = (sheetData && sheetData.urlParams) || window.__SHEET_URL_PARAMS || window.location.search;
  if (qs && !qs.startsWith('?')) qs = '?' + qs;
  var gp = window.__gbAppParams__ || {};
  var params = new URLSearchParams(qs);
  var bucket = params.get('bucket') || gp.bucket;
  var path = params.get('path') || gp.file;

  var sheetRef = params.get('file_id') || params.get('id') || gp.file_id || gp.id || '';
  var bootCell = params.get('cell') || gp.cell || '';
  if (bootCell) setState({ bootCell: bootCell });
  if (!bucket && !path && sheetRef) {
    // #3764 — the boot read is an open like any other. If a newer open takes
    // the window while this reply is in flight, drop it instead of binding,
    // clearing or showing an error over the workbook the user chose.
    var refBootToken = (typeof D.beginSheetOpen === 'function') ? D.beginSheetOpen(inst, sheetRef) : null;
    setState({ sheetId: sheetRef });
    var refToken = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
    setState({ bootPromise: fetch('/api/sheet/load?id=' + encodeURIComponent(sheetRef), {
      headers: refToken ? { Authorization: 'Bearer ' + refToken } : {}
    }).then(function (r) {
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function (sheet) {
      if (typeof D.isSheetOpenCurrent === 'function' && !D.isSheetOpenCurrent(inst, refBootToken, sheetRef)) return;
      if (typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, refBootToken);
      setState({ loadedSheet: sheet, sheetId: (sheet && sheet.id) || sheetRef });
      if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
      var refNameInput = q('.sheet-name-input') || q('#sheetName');
      if (refNameInput && sheet && sheet.name) refNameInput.value = sheet.name;
    }).catch(function (err) {
      console.error('Sheet load error:', err);
      if (typeof D.isSheetOpenCurrent === 'function' && !D.isSheetOpenCurrent(inst, refBootToken, sheetRef)) return;
      if (typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, refBootToken);
      // #3731 — keep the failure visible instead of silently opening a blank
      // scratch workbook: the boot callback renders this as a retryable error.
      // Clear the binding so no later save can target a workbook never loaded.
      var Db = window.SheetDefaults || {};
      if (inst && typeof Db.clearSheetBinding === "function") Db.clearSheetBinding(inst);
      window.__SHEET_INITIAL_ID = null;
      setState({ loadError: { message: (err && err.message) || 'load failed', id: sheetRef } });
    }) });
    loadFilesSidebar();
    return;
  }

  if (!bucket || !path) {
    setState({ sheetId: "current", bootPromise: Promise.resolve() });
    loadFilesSidebar();
    // #3754 — My Sheets only lists real workbook ids. A window opened from the
    // launcher used to boot the sentinel `current`, so its first Save wrote a
    // `current.json` that the catalogue hides and no window reopens: the
    // workbook never appeared in My Sheets. Open a real draft (the same call
    // "+ New" makes) and bind it before the grid boots.
    var draftInput = q('.sheet-name-input') || q('#sheetName');
    function stillScratch() {
      if (!inst) return true;
      var bound = typeof D.boundSheetId === 'function' ? D.boundSheetId(inst) : (inst.sheetId || '');
      return !(typeof D.isRealSheetId === 'function' && D.isRealSheetId(bound));
    }
    setState({ bootPromise: fetch('/api/sheet/new', { method: 'GET' }).then(function (r) {
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function (draft) {
      // A workbook opened while this call was in flight wins over the draft.
      if (!draft || !draft.id || !stillScratch()) return;
      setState({ sheetId: draft.id });
      // #4156 — the draft model names its first worksheet even though the grid
      // binds by id only. Keep the count so an immediate rename/save card does
      // not claim the workbook has no sheets.
      if (inst && draft.worksheets && draft.worksheets.length) {
        inst.worksheetCount = draft.worksheets.length;
      }
      if (draftInput && !draftInput.dataset.modified) draftInput.value = draft.name || draftInput.value;
      if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(inst);
    }).catch(function (error) {
      console.error('Sheet draft open error:', error);
    }) });
    return;
  }

  // #3764 — same ownership guard for the Drive-file boot read.
  var driveBootToken = (typeof D.beginSheetOpen === 'function') ? D.beginSheetOpen(inst, path) : null;
  setState({ sheetId: "loading" });
  loadFilesSidebar();
  var fileName = path.split('/').pop() || 'Spreadsheet';
  var nameInput = q('.sheet-name-input') || q('#sheetName');
  if (nameInput) nameInput.value = fileName;

  setState({ bootPromise: fetch('/api/sheet/load-from-drive', {
    method: 'POST',
    headers: Object.assign(
      { 'Content-Type': 'application/json' },
      (function () {
        var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
        return token ? { Authorization: 'Bearer ' + token } : {};
      })()
    ),
    body: JSON.stringify({ bucket: bucket, path: path })
  }).then(function(r){
    // #3731 — a non-2xx body is an error, not a workbook. Treating it as one
    // left the window "bound" to a document that had no id or cells.
    return r.json().then(function(body){
      if (!r.ok) throw new Error((body && (body.error || body.message)) || ('HTTP ' + r.status));
      if (!body || !body.id) throw new Error('The response named no workbook');
      return body;
    });
  }).then(function(sheet){
    if (typeof D.isSheetOpenCurrent === 'function' && !D.isSheetOpenCurrent(inst, driveBootToken, path)) return;
    if (typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, driveBootToken);
    setState({ loadedSheet: sheet, sheetId: sheet.id });
    if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
    if (nameInput) nameInput.value = sheet.name || fileName;
  }).catch(function(err){
    console.error('Sheet load error:', err);
    if (typeof D.isSheetOpenCurrent === 'function' && !D.isSheetOpenCurrent(inst, driveBootToken, path)) return;
    if (typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, driveBootToken);
    // #3731 — never fall back to the "current" scratch workbook after a failed
    // read: it looks empty and its next save/flush could target the wrong
    // document. Show the failure with a Retry instead.
    setState({
      loadError: { message: (err && err.message) || 'load failed', bucket: bucket, path: path },
      sheetId: null
    });
  }) });
})();
