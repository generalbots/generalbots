(function(){
  var D = window.SheetDefaults = window.SheetDefaults || {};
  window.__SHEET_INSTANCES__ = window.__SHEET_INSTANCES__ || {};
  var bodyEl = document.currentScript ? document.currentScript.closest('[id^="window-body-"]') : null;
  var winId = bodyEl ? (bodyEl.dataset.windowId || bodyEl.id.replace('window-body-', '')) : '';
  var sheetDataMap = window.__SHEET_DATA_MAP = window.__SHEET_DATA_MAP || {};
  var sheetData = sheetDataMap[winId];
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
      if ('openState' in obj) inst.openState = obj.openState;
      if (D.setActiveSheetInstance) D.setActiveSheetInstance(inst);
    }
    if ('openState' in obj) window.__SHEET_OPEN_STATE__ = obj.openState;
    if (!keepBinding) return;
    if ('loadedSheet' in obj) window.__LOADED_SHEET = obj.loadedSheet;
    if ('sheetId' in obj) window.__SHEET_INITIAL_ID = obj.sheetId;
    if ('bootPromise' in obj) window.__SHEET_BOOT = obj.bootPromise;
    if ('loadError' in obj) window.__SHEET_LOAD_ERROR = obj.loadError;
    if ('bootCell' in obj) window.__SHEET_BOOT_CELL = obj.bootCell;
  }
  function tokenHeader() {
    var token = (typeof window.getGBAccessToken === 'function' && window.getGBAccessToken()) || '';
    return token ? { Authorization: 'Bearer ' + token } : {};
  }
  function sheetHttpError(r, body) {
    var err = new Error((body && (body.error || body.message)) || ('HTTP ' + r.status));
    err.status = r.status;
    err.code = (body && body.code) || '';
    return err;
  }
  function refreshShell(sheet, nameInput, fallbackName) {
    if (window.SheetCore && window.SheetCore.refreshWidths) window.SheetCore.refreshWidths();
    var nameField = nameInput || q('.sheet-name-input') || q('#sheetName');
    if (nameField && sheet && sheet.name) nameField.value = sheet.name;
    else if (nameField && fallbackName && !nameField.value) nameField.value = fallbackName;
  }
  function bindLoadedSheet(sheet, nameInput, fallbackName) {
    if (!sheet || !sheet.id) throw new Error('The response named no workbook');
    setState({ loadedSheet: sheet, sheetId: sheet.id, loadError: null, openState: 'loaded' });
    if (inst) {
      inst.loadError = null;
      inst.lastLoadedSheet = sheet;
    }
    refreshShell(sheet, nameInput, fallbackName);
    return sheet;
  }
  function createDriveEntry(bucket, path, fileName, existing) {
    var entry = existing || sheetDataMap[winId] || {};
    entry.urlParams = entry.urlParams || ((window.__SHEET_URL_PARAMS || window.location.search || '').replace(/^\?/, ''));
    entry.fileName = entry.fileName || fileName;
    entry.requestedBucket = bucket;
    entry.requestedPath = path;
    entry.state = entry.state || 'loading';
    if (!entry.cancel) {
      entry.cancel = function () {
        entry.cancelled = true;
        entry.requestSeq = (entry.requestSeq || 0) + 1;
        entry.state = 'cancelled';
        if (entry._controller) {
          try { entry._controller.abort(); } catch (_) { /* older engines */ }
        }
      };
    }
    if (!entry.reload) {
      entry.reload = function () {
        entry.cancelled = false;
        var seq = entry.requestSeq = (entry.requestSeq || 0) + 1;
        entry.state = 'loading';
        entry.loadError = null;
        entry.loadErrorStatus = 0;
        entry.loadErrorCode = '';
        entry.loadedSheet = null;
        if (entry._controller) {
          try { entry._controller.abort(); } catch (_) { /* older engines */ }
        }
        entry._controller = null;
        try { if (typeof AbortController === 'function') entry._controller = new AbortController(); } catch (_) { entry._controller = null; }
        var options = {
          method: 'POST',
          headers: Object.assign({ 'Content-Type': 'application/json' }, tokenHeader()),
          body: JSON.stringify({ bucket: bucket, path: path })
        };
        if (entry._controller) options.signal = entry._controller.signal;
        var request = fetch('/api/sheet/load-from-drive', options)
          .then(function (r) {
            return r.json().catch(function () { return null; }).then(function (body) {
              if (!r.ok) throw sheetHttpError(r, body);
              return body;
            });
          })
          .then(function (sheet) {
            if (entry.cancelled || seq !== entry.requestSeq) return null;
            if (!sheet || !sheet.id) throw new Error('The response named no workbook');
            entry.loadedSheet = sheet;
            entry.loadError = null;
            entry.loadErrorStatus = 0;
            entry.loadErrorCode = '';
            entry.state = 'loaded';
            return sheet;
          })
          .catch(function (err) {
            if (entry.cancelled || seq !== entry.requestSeq) return null;
            entry.loadedSheet = null;
            entry.state = 'error';
            entry.loadError = typeof _t === 'function'
              ? _t('sheet-drive-open-failed', 'Could not open {file} from Drive ({error}).', {
                  file: fileName || _t('common.spreadsheet', 'Spreadsheet'),
                  error: err && err.message ? err.message : 'network error',
                })
              : 'Could not open ' + (fileName || 'file') + ' from Drive (' +
                (err && err.message ? err.message : 'network error') + ').';
            entry.loadErrorStatus = (err && err.status) || 0;
            entry.loadErrorCode = (err && err.code) || '';
            return null;
          });
        entry.boot = request;
        return request;
      };
    }
    if (!entry.boot && entry.state !== 'loaded' && entry.state !== 'error') {
      entry.boot = entry.reload();
    } else if (entry.state === 'error' && !entry.boot) {
      entry.boot = Promise.resolve(null);
    }
    sheetDataMap[winId] = entry;
    return entry;
  }

  // #4180 — one per-window open request. It owns the generation token,
  // loading/error state, abortable fetch and retry closure, and deduplicates
  // the same target so a second boot pass never posts a second workbook/draft.
  function startWindowOpen(options) {
    var De = window.SheetDefaults || {};
    var existing = inst && inst.sheetOpenRequest;
    if (existing && existing.key === options.key && existing.state === 'pending') {
      setState({ bootPromise: existing.promise, openState: 'loading' });
      return existing.promise;
    }
    if (existing && typeof existing.cancel === 'function') existing.cancel();
    var request = {
      key: options.key,
      target: options.target,
      state: 'pending',
      cancelled: false,
      promise: null
    };
    var openToken = (typeof De.beginSheetOpen === 'function') ? De.beginSheetOpen(inst, options.target) : null;
    function isCurrent() {
      if (request.cancelled) return false;
      if (openToken != null && typeof De.isSheetOpenCurrent === 'function' &&
          !De.isSheetOpenCurrent(inst, openToken, options.target)) return false;
      return true;
    }
    var controller = null;
    try { if (typeof AbortController === 'function') controller = new AbortController(); } catch (_) { controller = null; }
    request.isCurrent = isCurrent;
    request.cancel = function () {
      if (request.cancelled) return;
      request.cancelled = true;
      request.state = 'cancelled';
      if (controller) { try { controller.abort(); } catch (_) { /* older engines */ } }
      if (typeof options.onCancel === 'function') {
        try { options.onCancel(request); } catch (_) { /* cancellation is best effort */ }
      }
      if (inst && inst.sheetOpenRequest === request) inst.sheetOpenRequest = null;
    };
    if (inst) inst.sheetOpenRequest = request;
    setState({
      sheetId: options.loadingSheetId != null ? options.loadingSheetId : 'loading',
      loadError: null,
      openState: 'loading'
    });
    function retry() {
      return startWindowOpen(Object.assign({}, options, { force: true }));
    }
    function handleFailure(err) {
      if (request.cancelled) return undefined;
      if (!isCurrent()) {
        request.state = 'error';
        if (inst && inst.sheetOpenRequest === request) inst.sheetOpenRequest = null;
        return undefined;
      }
      if (request.state === 'error') return undefined;
      request.state = 'error';
      if (inst && inst.sheetOpenRequest === request) inst.sheetOpenRequest = null;
      if (typeof De.endSheetOpen === 'function') De.endSheetOpen(inst, openToken);
      var message = (err && err.message) ? err.message : 'load failed';
      var info = {
        message: message,
        status: (err && err.status) || 0,
        code: (err && err.code) || '',
        onRetry: retry
      };
      if (options.errorContext) Object.assign(info, options.errorContext);
      if (inst) {
        if (typeof De.clearSheetBinding === 'function') De.clearSheetBinding(inst);
        inst.loadError = info;
        inst.openState = 'error';
      }
      window.__SHEET_LOAD_ERROR = info;
      setState({ loadError: info, sheetId: null, openState: 'error' });
      return undefined;
    }
    var promise = Promise.resolve()
      .then(function () {
        return options.run(request, isCurrent, controller ? { signal: controller.signal } : {});
      })
      .then(function (sheet) {
        if (typeof options.validate === 'function') return options.validate(sheet, request);
        return sheet;
      })
      .then(function (sheet) {
        if (!isCurrent()) return null;
        request.state = 'done';
        if (inst && inst.sheetOpenRequest === request) inst.sheetOpenRequest = null;
        if (typeof De.endSheetOpen === 'function') De.endSheetOpen(inst, openToken);
        return options.onSuccess ? options.onSuccess(sheet, request) : sheet;
      })
      .then(null, handleFailure)
      .catch(handleFailure);
    request.promise = promise;
    setState({ bootPromise: promise });
    return promise;
  }

  function runDriveEntry(entry, bucket, path, fileName, nameInput) {
    if (!entry.reload) entry = createDriveEntry(bucket, path, fileName, entry);
    return startWindowOpen({
      key: 'drive:' + bucket + '|' + path,
      target: path,
      loadingSheetId: 'loading',
      run: function (request, isCurrent) {
        if (entry.cancelled) {
          if (typeof request.cancel === 'function') request.cancel();
          return null;
        }
        var boot = entry.boot;
        if (entry.state === 'error' && typeof entry.reload === 'function') {
          boot = entry.reload();
        } else if (!boot && typeof entry.reload === 'function') {
          boot = entry.reload();
        }
        return Promise.resolve(boot).then(function (result) {
          if (entry.cancelled) {
            if (typeof request.cancel === 'function') request.cancel();
            return null;
          }
          if (entry.loadError || entry.state === 'error') {
            var loadError = new Error(entry.loadError || 'load failed');
            loadError.status = entry.loadErrorStatus || 0;
            loadError.code = entry.loadErrorCode || '';
            throw loadError;
          }
          var sheet = entry.loadedSheet || result;
          if (!sheet || !sheet.id) throw new Error('The response named no workbook');
          return sheet;
        }, function (err) {
          if (entry && !entry.cancelled) {
            entry.state = 'error';
            entry.loadError = (err && err.message) ? err.message : 'load failed';
            entry.loadErrorStatus = (err && err.status) || 0;
            entry.loadErrorCode = (err && err.code) || '';
          }
          throw err;
        });
      },
      validate: function (sheet) {
        if (!sheet || !sheet.id) throw new Error('The response named no workbook');
        return sheet;
      },
      onSuccess: function (sheet) {
        entry.loadedSheet = sheet;
        entry.loadError = null;
        entry.loadErrorStatus = 0;
        entry.loadErrorCode = '';
        entry.state = 'loaded';
        return bindLoadedSheet(sheet, nameInput, fileName);
      },
      onCancel: function () {
        if (entry && entry.state === 'loading' && typeof entry.cancel === 'function') entry.cancel();
      },
      errorContext: { bucket: bucket, path: path }
    });
  }

  function consumeExistingEntry(entry, nameInput, fileName) {
    if (!entry) return false;
    if (entry.loadedSheet) {
      var sidebar = q('#sheet-sidebar');
      if (sidebar) sidebar.style.display = 'none';
      try {
        bindLoadedSheet(entry.loadedSheet, nameInput, fileName);
      } catch (_) {
        setState({ loadError: { message: 'The response named no workbook' }, sheetId: null, openState: 'error', bootPromise: Promise.resolve() });
        return true;
      }
      setState({ bootPromise: Promise.resolve(), openState: 'loaded' });
      return true;
    }
    if (entry.loadError || entry.state === 'cancelled') {
      var retry = function () {
        if (!entry.requestedBucket || !entry.requestedPath) return;
        var e = createDriveEntry(entry.requestedBucket, entry.requestedPath, fileName, entry);
        runDriveEntry(e, e.requestedBucket, e.requestedPath, fileName, nameInput);
      };
      var message = typeof entry.loadError === 'string'
        ? entry.loadError
        : ((entry.loadError && entry.loadError.message) || 'load failed');
      var info = {
        message: message,
        status: entry.loadErrorStatus || 0,
        code: entry.loadErrorCode || '',
        bucket: entry.requestedBucket || '',
        path: entry.requestedPath || '',
        onRetry: retry
      };
      setState({ loadError: info, sheetId: null, openState: 'error', bootPromise: Promise.resolve() });
      return true;
    }
    if (entry.boot && typeof entry.boot.then === 'function') {
      var bucket = entry.requestedBucket || '';
      var path = entry.requestedPath || '';
      if (bucket && path) {
        runDriveEntry(entry, bucket, path, fileName, nameInput);
        return true;
      }
    }
    return false;
  }

  if (sheetData && consumeExistingEntry(sheetData, null, null)) {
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
  var fileName = path ? (path.split('/').pop() || 'Spreadsheet') : '';
  var nameInput = q('.sheet-name-input') || q('#sheetName');
  if (nameInput && fileName && !nameInput.value) nameInput.value = fileName;

  if (!bucket && !path && sheetRef) {
    startWindowOpen({
      key: 'id:' + sheetRef,
      target: sheetRef,
      loadingSheetId: sheetRef,
      run: function (request, isCurrent, init) {
        var headers = tokenHeader();
        return fetch('/api/sheet/load?id=' + encodeURIComponent(sheetRef), {
          headers: headers,
          signal: init && init.signal
        }).then(function (r) {
          return r.json().catch(function () { return null; }).then(function (body) {
            if (!r.ok) throw sheetHttpError(r, body);
            return body;
          });
        });
      },
      onSuccess: function (sheet) {
        return bindLoadedSheet(sheet, nameInput);
      },
      errorContext: { id: sheetRef }
    });
    loadFilesSidebar();
    return;
  }

  if (!bucket || !path) {
    // #3754 — My Sheets only lists real workbook ids. A window opened from the
    // launcher used to boot the sentinel `current`; a second boot pass or a
    // superseded request must not create another draft workbook.
    var existingBound = inst && typeof D.boundSheetId === 'function' ? D.boundSheetId(inst) : (inst && inst.sheetId);
    if (existingBound && typeof D.isRealSheetId === 'function' && D.isRealSheetId(existingBound) && !(inst && inst.loadError)) {
      setState({ bootPromise: Promise.resolve(), openState: 'loaded' });
      return;
    }
    var draftKey = 'draft:' + winId;
    var draftInput = nameInput;
    function stillScratch() {
      if (!inst) return true;
      var bound = typeof D.boundSheetId === 'function' ? D.boundSheetId(inst) : (inst.sheetId || '');
      return !(typeof D.isRealSheetId === 'function' && D.isRealSheetId(bound));
    }
    startWindowOpen({
      key: draftKey,
      target: 'current',
      loadingSheetId: 'current',
      run: function (request, isCurrent, init) {
        return fetch('/api/sheet/new', { method: 'GET', signal: init && init.signal })
          .then(function (r) {
            if (!r.ok) {
              var err = new Error('HTTP ' + r.status);
              err.status = r.status;
              throw err;
            }
            return r.json();
          });
      },
      validate: function (draft) {
        if (!draft || !draft.id) throw new Error('The response named no draft');
        return draft;
      },
      onSuccess: function (draft) {
        // A workbook opened while this call was in flight wins over the draft.
        if (!draft || !draft.id || !stillScratch()) return draft;
        setState({ sheetId: draft.id, loadError: null, openState: 'loaded' });
        // #4156 — the draft model names its first worksheet even though the grid
        // binds by id only. Keep the count so an immediate rename/save card does
        // not claim the workbook has no sheets.
        if (inst && draft.worksheets && draft.worksheets.length) {
          inst.worksheetCount = draft.worksheets.length;
        }
        if (draftInput && !draftInput.dataset.modified) draftInput.value = draft.name || draftInput.value;
        if (window.__gbSheetInitCollab) window.__gbSheetInitCollab(inst);
        return draft;
      },
      errorContext: {}
    });
    loadFilesSidebar();
    return;
  }

  var entry = createDriveEntry(bucket, path, fileName, sheetData);
  runDriveEntry(entry, bucket, path, fileName, nameInput);
  loadFilesSidebar();
})();
