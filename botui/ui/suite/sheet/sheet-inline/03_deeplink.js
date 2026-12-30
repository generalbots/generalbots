(function () {
  if (window.__gbSheetDeepLinkBound) return;
  window.__gbSheetDeepLinkBound = true;
  var SHEET_APP_ID = 'sheet';
  function isSheetWindowId(appId) {
    return appId === SHEET_APP_ID || (appId || '').indexOf(SHEET_APP_ID + '-') === 0;
  }
  document.addEventListener('gb:deep-link', function (event) {
    var detail = event.detail || {};
    var appId = detail.appId || '';
    if (!isSheetWindowId(appId)) return;
    var D = window.SheetDefaults || {};
    var body = document.getElementById('window-body-' + appId);
    var inst = D.getSheetInstance ? D.getSheetInstance(appId) : (window.__SHEET_INSTANCES__ || {})[appId];
    if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    var params = detail.params || {};
    var bucket = params.bucket;
    var path = params.file;
    var sheetRef = params.file_id || params.id || '';
    var cell = params.cell || '';
    if (!bucket && !path && sheetRef) {
      if (typeof loadSheet === 'function') loadSheet(sheetRef, cell);
      if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
      return;
    }
    if (!bucket || !path) {
      console.warn('[sheet] deep link names no workbook (file_id/id or bucket+file):', appId, params);
      return;
    }
    // #4180 — the boot block already owns the per-window Drive load (and the
    // Drive open path may have supplied it). Never issue a second POST.
    var existingEntry = window.__SHEET_DATA_MAP && window.__SHEET_DATA_MAP[appId];
    if (existingEntry && existingEntry.state !== 'cancelled' &&
        existingEntry.requestedBucket === bucket &&
        existingEntry.requestedPath === path &&
        (existingEntry.boot || existingEntry.loadedSheet || existingEntry.loadError || existingEntry.state)) {
      if (cell) {
        var wait = existingEntry.boot && typeof existingEntry.boot.then === 'function'
          ? existingEntry.boot : Promise.resolve();
        wait.then(function () {
          if (existingEntry.loadedSheet && typeof gbSheetGotoCell === 'function') {
            if (inst && D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
            gbSheetGotoCell(cell, inst);
          }
        });
      }
      return;
    }
    var openToken = (inst && typeof D.beginSheetOpen === 'function')
      ? D.beginSheetOpen(inst, path) : null;
    function isCurrent() {
      if (openToken == null || typeof D.isSheetOpenCurrent !== 'function') return true;
      return D.isSheetOpenCurrent(inst, openToken, path);
    }
    var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
    fetch('/api/sheet/load-from-drive', {
      method: 'POST',
      headers: Object.assign(
        { 'Content-Type': 'application/json' },
        token ? { Authorization: 'Bearer ' + token } : {}
      ),
      body: JSON.stringify({ bucket: bucket, path: path })
    }).then(function (r) {
      return r.json().catch(function () { return null; }).then(function (body) {
        if (!r.ok) {
          var err = new Error((body && (body.error || body.message)) || ('HTTP ' + r.status));
          err.status = r.status;
          err.code = (body && body.code) || '';
          throw err;
        }
        return body;
      });
    }).then(function (sheet) {
      if (!isCurrent()) return;
      if (!sheet || !sheet.id) throw new Error('no sheet in response');
      if (inst && typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, openToken);
      if (inst) { inst.loadedSheet = sheet; inst.sheetId = sheet.id; }
      window.__LOADED_SHEET = sheet;
      window.__SHEET_INITIAL_ID = sheet.id;
      if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
      if (typeof loadSheet === 'function') loadSheet(sheet.id, cell);
      var nameInput = (body ? body.querySelector('#sheetName') : null) || document.getElementById('sheetName');
      if (nameInput && sheet.name) nameInput.value = sheet.name;
    }).catch(function (err) {
      if (!isCurrent()) return;
      if (inst && typeof D.endSheetOpen === 'function') D.endSheetOpen(inst, openToken);
      console.error('Sheet deep-link load error:', err);
      if (typeof sheetNotify === 'function') {
        var detail = err && err.message ? err.message : 'load failed';
        var status = (err && err.status) || 0;
        var code = (err && err.code) || '';
        var message = (status || code) && typeof gbSheetLoadErrorMessage === 'function'
          ? gbSheetLoadErrorMessage({ message: detail, status: status, code: code })
          : (typeof _t === 'function'
              ? _t('sheet-drive-open-error', 'Could not open the spreadsheet from Drive ({error}).', { error: detail })
              : 'Could not open the spreadsheet from Drive (' + detail + ').');
        sheetNotify(message, true);
      }
    });
  });
})();
