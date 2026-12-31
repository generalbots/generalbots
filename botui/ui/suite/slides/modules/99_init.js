"use strict";

function slidesCsrfHeaders(base) {
  var headers = Object.assign({}, base || {});
  if (!headers['X-CSRF-Token']) {
    var match = String(document.cookie || '').match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) headers['X-CSRF-Token'] = decodeURIComponent(match[1]);
  }
  return headers;
}

function deckRefFromParams(params, gp) {
  return params.get('deck_id') || params.get('file_id') || params.get('id') ||
    gp.deck_id || gp.file_id || gp.id || '';
}

function slidesScope() {
  return document.querySelector('[id^="window-body-slides"]') || document;
}

function isDriveOfficePath(value) {
  if (!value) return false;
  if (value.indexOf('/') !== -1) return true;
  return /\.(pptx|ppt|odp|key|pdf)$/i.test(value);
}

function deckFileStem(file) {
  var base = String(file || '').split('/').pop() || '';
  return base.replace(/\.(pptx|ppt|odp|key|pdf)$/i, '');
}

function deckDisplayName(presentation, fallbackFile) {
  var name = presentation && typeof presentation.name === 'string'
    ? presentation.name.trim()
    : '';
  var defaultTitle = slidesT('slides-default-title', 'Untitled Presentation');
  var placeholder = !name || name === 'Untitled Presentation' ||
    name === 'Imported Presentation' || name === defaultTitle;
  if (!placeholder) return name;
  var fromFile = deckFileStem(fallbackFile);
  if (fromFile) return fromFile;
  return defaultTitle;
}

function slidesDefaultTitle() {
  return slidesT('slides-default-title', 'Untitled Presentation');
}

function invalidateSlidesBoot() {
  if (typeof window.gbSlidesInvalidateBoot === 'function') {
    try { window.gbSlidesInvalidateBoot(); } catch (_) { /* boot module optional */ }
  }
}

function slidesT(key, fallback, params) {
  var text = typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback;
  if (text == null || text === key) text = fallback || key;
  if (params && typeof text === 'string') {
    Object.keys(params).forEach(function (name) {
      text = String(text).split('{' + name + '}').join(String(params[name]))
        .split('{ $' + name + ' }').join(String(params[name]));
    });
  }
  return text;
}

/// #4197/#4200 — one source/target record per open deck. The header renders
/// this and commands that need persistence read it before touching the server.
function slidesDeckMeta() {
  if (!slidesOpenState.deckMeta) {
    slidesOpenState.deckMeta = {
      id: '', persisted: true, source: null, saveTarget: null, notice: '', localOnlyObjects: [],
      compatibilityWarnings: [], revision: null
    };
  }
  return slidesOpenState.deckMeta;
}
function slidesDeckRevision(presentation) {
  if (window.GBSlidesClose && typeof window.GBSlidesClose.revisionOf === 'function') {
    return window.GBSlidesClose.revisionOf(presentation);
  }
  if (!presentation) return null;
  var raw = presentation.model_revision;
  if (typeof raw === 'number' && isFinite(raw) && raw >= 0) return Math.floor(raw);
  if (typeof raw === 'string' && /^\d+$/.test(raw.trim())) {
    var numeric = Number(raw.trim());
    return isFinite(numeric) && numeric >= 0 ? Math.floor(numeric) : null;
  }
  if (presentation.updated_at) {
    var millis = Date.parse(presentation.updated_at);
    if (isFinite(millis) && millis >= 0) return Math.floor(millis);
  }
  return null;
}
function slidesDeckIsLocal() {
  var meta = slidesDeckMeta();
  if (meta.persisted === false) return true;
  if (meta.id && meta.persisted === true) return false;
  return !!(window.GBSlidesClose && typeof window.GBSlidesClose.notPersisted === 'function' &&
    window.GBSlidesClose.notPersisted());
}
function slidesSetDeckMeta(next) {
  var meta = slidesDeckMeta();
  Object.keys(next || {}).forEach(function (key) { meta[key] = next[key]; });
  updateSlidesDeckHeader();
  return meta;
}
function slidesSourceLabel(meta) {
  var source = (meta && meta.source) || {};
  var file = source.file || source.path || '';
  if (source.kind === 'device') {
    return slidesT('slides-source-device', 'This device · {file}', {
      file: file || slidesT('slides-source-device-file', 'selected file')
    });
  }
  if (source.kind === 'drive') {
    return slidesT('slides-source-drive', 'Drive · {file}', {
      file: file || slidesT('slides-source-drive-file', 'Drive file')
    });
  }
  if (source.kind === 'new') return slidesT('slides-source-new', 'New presentation');
  if (source.kind === 'recent') return slidesT('slides-source-recent', 'Recent presentation');
  return slidesT('slides-source-library', 'My presentations');
}
function slidesTargetLabel(meta) {
  var target = (meta && meta.saveTarget) || {};
  var path = target.path || target.bucket || '';
  if (path) return slidesT('slides-target-drive', 'Drive · {path}', { path: path });
  if (meta && meta.persisted === false) {
    return slidesT('slides-target-local', 'Not saved yet — Save to continue');
  }
  return slidesT('slides-target-library', 'Drive presentations folder');
}

/// Reports the source and actual save target in the document header, never on
/// the slide itself; a separate warning line carries import/export caveats.
function updateSlidesDeckHeader(scope) {
  scope = scope || slidesScope();
  if (!scope || typeof scope.querySelector !== 'function') return;
  var view = renderedDeckView(scope);
  if (!view || typeof view.querySelector !== 'function') return;
  var header = view.querySelector('.sl-view-header');
  if (!header) return;
  var meta = slidesDeckMeta();
  var node = header.querySelector('.sl-deck-state');
  if (!node && document.createElement && typeof header.appendChild === 'function') {
    node = document.createElement('div');
    node.className = 'sl-deck-state';
    node.setAttribute('data-slides-deck-state', '1');
    node.setAttribute('role', 'status');
    node.setAttribute('aria-live', 'polite');
    header.appendChild(node);
  }
  if (node) {
    var target = meta.saveTarget || {};
    node.textContent = slidesT(
      'slides-deck-source-target',
      'Source: {source} · Save target: {target}',
      { source: slidesSourceLabel(meta), target: slidesTargetLabel(meta) }
    );
    node.setAttribute('data-source-kind', (meta.source && meta.source.kind) || 'library');
    node.setAttribute('data-save-target', target.path || target.bucket || '');
    node.setAttribute('data-save-persisted', meta.persisted === false ? 'false' : 'true');
  }
  var warning = header.querySelector('.sl-deck-warning');
  var warningParts = [];
  if (meta.notice) warningParts.push(meta.notice);
  if (meta.localOnlyObjects && meta.localOnlyObjects.length) {
    warningParts.push(slidesT(
      'slides-local-only-objects',
      'Local-only objects (not saved to the server): {objects}',
      { objects: meta.localOnlyObjects.join(', ') }
    ));
  }
  var warningText = warningParts.join(' · ');
  if (warningText) {
    if (!warning) {
      warning = document.createElement('div');
      warning.className = 'sl-deck-warning';
      warning.setAttribute('data-slides-deck-warning', '1');
      warning.setAttribute('role', 'status');
      warning.setAttribute('aria-live', 'polite');
      header.appendChild(warning);
    }
    if (warning) {
      warning.textContent = warningText;
      var warningCodes = Array.isArray(meta.compatibilityWarnings) ? meta.compatibilityWarnings : [];
      if (warningCodes.length) warning.setAttribute('data-slides-deck-warning-codes', warningCodes.join(','));
      else if (typeof warning.removeAttribute === 'function') warning.removeAttribute('data-slides-deck-warning-codes');
    }
  } else if (warning && warning.parentNode) {
    warning.parentNode.removeChild(warning);
  }
}
window.gbSlidesDeckMeta = slidesDeckMeta;
window.gbSlidesSetDeckMeta = slidesSetDeckMeta;
window.gbSlidesDeckIsLocal = slidesDeckIsLocal;
window.gbSlidesUpdateDeckHeader = updateSlidesDeckHeader;
window.gbSlidesSetLocalOnlyContent = function (names) {
  var list = Array.isArray(names) ? names.filter(Boolean) : [];
  slidesSetDeckMeta({ localOnlyObjects: list });
};

function pointDeckAt(id) {
  if (!id || id === 'current' || id === 'new') {
    id = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || id;
  }
  window.__SLIDES_PRESENTATION_ID = id;
  if (slidesDeckIsLocal()) disconnectSlidesCollab();
  else if (window.gbSlidesRebindCollab) window.gbSlidesRebindCollab();
  var titleEl = slidesScope().querySelector('#presTitle');
  if (titleEl) {
    titleEl.setAttribute('hx-vals', JSON.stringify({ id: id, action: 'rename' }));
    if (window.htmx && typeof htmx.process === 'function') htmx.process(titleEl);
  }
}

function bindDeckTitle(id, name, scope) {
  var titleEl = (scope || slidesScope()).querySelector('#presTitle');
  if (!titleEl) return;
  if (name) titleEl.value = name;
  titleEl.setAttribute('hx-vals', JSON.stringify({ id: id, action: 'rename' }));
  // Programmatic binding must not look like a user edit: no input/change
  // event is dispatched, so the close hook does not POST a rename.
  if (window.htmx && typeof htmx.process === 'function') htmx.process(titleEl);
}

function openedDeckStatus(text, scope) {
  var el = (scope || slidesScope()).querySelector('#saveStatus') ||
    (scope || slidesScope()).querySelector('#slides-tools-status');
  if (el) el.textContent = text;
}

/// #3734 — a failed re-open or Drive open reports the retryable failure and
/// keeps a retry control next to the deck the user is editing. The control
/// re-runs the same request; it never retargets the deck by itself.
function openedDeckRetry(message, retry, scope) {
  var host = (scope || slidesScope()).querySelector('#saveStatus') ||
    (scope || slidesScope()).querySelector('#slides-tools-status');
  if (!host) return;
  host.textContent = message;
  host.hidden = false;
  if (typeof host.appendChild !== 'function' || !document.createElement) return;
  var stale = host.querySelector && host.querySelector('.save-status-retry');
  if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
  var button = document.createElement('button');
  button.type = 'button';
  button.className = 'save-status-retry';
  button.textContent = window.gbT
    ? window.gbT('slides-retry-action', 'Try again')
    : 'Try again';
  button.setAttribute('aria-label', button.textContent);
  // Keep the 44 px touch target the status retry already uses.
  button.style.minHeight = '44px';
  button.style.minWidth = '44px';
  button.addEventListener('click', function () {
    host.textContent = '';
    retry();
  });
  host.appendChild(button);
}

/// The one binding used by every successful open (Files card, deep link and
/// Drive/PPTX import). It retargets saves, adopts the verified title and asks
/// for both the canvas and the filmstrip for the same id (#3756).
function closeSlidesExportDialog(scope) {
  scope = scope || slidesScope();
  if (!scope || typeof scope.querySelector !== 'function') return;
  var container = scope.querySelector('#slides-modal-container');
  if (container && container.querySelector && container.querySelector('[data-slides-export-dialog], [data-slides-export-form]')) {
    container.innerHTML = '';
  }
}

function applyOpenedDeck(presentation, id, options) {
  options = options || {};
  var generation = options.generation === undefined
    ? slidesOpenState.generation
    : options.generation;
  if (!deckOpenIsCurrent(generation)) return false;
  var scope = slidesScope();
  closeSlidesExportDialog(scope);
  if (window.GBSlidesClose && typeof window.GBSlidesClose.resetPersistence === 'function') {
    window.GBSlidesClose.resetPersistence();
  }
  slidesOpenState.deckId = id;
  slidesOpenState.viewDeckId = id;
  slidesOpenState.railDeckId = id;
  slidesOpenState.pendingId = id;
  slidesOpenState.viewReady = false;
  slidesOpenState.railReady = false;
  slidesOpenState.ready = false;
  slidesOpenState.pendingOpenGeneration = generation;
  slidesOpenState.pendingReadyStatus = options.readyStatus || '';
  if (scope.dataset) scope.dataset.gbSlidesOpenState = 'opening';
  var openingRoot = scope.querySelector ? scope.querySelector('[data-gb-app="slides"]') : null;
  if (openingRoot && openingRoot.dataset) openingRoot.dataset.openState = 'opening';
  if (slidesOpenState.pendingOpen && slidesOpenState.pendingOpen.generation !== generation) {
    slidesOpenState.pendingOpen = null;
  }
  var source = options.source || { kind: 'library' };
  var target = options.saveTarget || null;
  if (!target && presentation && presentation.source_bucket && presentation.source_path) {
    target = {
      bucket: presentation.source_bucket,
      path: presentation.source_path,
      in_place: true
    };
  }
  if (!target && options.persisted !== false && presentation && presentation.owner_id && id) {
    target = {
      bucket: 'gbo',
      path: 'users/' + presentation.owner_id + '/presentations/' + id + '.json',
      in_place: true
    };
  }
  var compatibilityNotice = importFidelityNotice(presentation);
  var noticeParts = [];
  if (compatibilityNotice) noticeParts.push(compatibilityNotice);
  if (options.notice && options.notice !== compatibilityNotice) noticeParts.push(options.notice);
  if (!options.notice && presentation && (presentation.read_only === true ||
      presentation.permission === 'view' || presentation.permission === 'read-only' ||
      presentation.role === 'viewer' || presentation.role === 'commenter')) {
    noticeParts.push(slidesT('slides-deck-readonly',
      'This presentation is read-only. You can preview it and export a copy, but edits cannot be saved.'));
  }
  slidesSetDeckMeta({
    id: id,
    persisted: options.persisted !== false,
    source: source,
    saveTarget: target,
    revision: slidesDeckRevision(presentation),
    localOnlyObjects: [],
    compatibilityWarnings: compatibilityWarningCodes(presentation),
    notice: noticeParts.join(' · ')
  });
  pointDeckAt(id);
  bindDeckTitle(id, deckDisplayName(presentation, options.fallbackFile), scope);
  if (presentation && typeof presentation === 'object') {
    window.__SLIDES_PRESENTATION__ = presentation;
    window.__SLIDES_CURRENT_DECK__ = presentation;
  }
  if (window.SlidesAnimationPersistence && presentation) {
    if (options.reset) window.SlidesAnimationPersistence.resetDeck();
    else if (typeof window.SlidesAnimationPersistence.hydrate === 'function') {
      window.SlidesAnimationPersistence.hydrate(presentation);
    }
  }
  updateSlidesDeckHeader(scope);
  openedDeckStatus(options.status || slidesT('slides-opened', 'Opened deck'), scope);
  requestDeckView(id, generation);
  requestDeckThumbnails(id, generation);
  return true;
}

/// Adopt a view fragment that htmx already swapped (the metadata-card fallback
/// when the click handler was not installed). Keeps the title field, save
/// target and filmstrip in step with the rendered deck (#3756).
function syncOpenedDeckView(view, requestGeneration) {
  if (!view || !view.dataset) return false;
  var adopted = view.dataset.presentationId;
  if (!adopted || adopted === 'current' || adopted === 'new') return false;
  var token = (requestGeneration === undefined || requestGeneration === null)
    ? slidesSwapGeneration(view)
    : Number(requestGeneration);
  if (token !== null) {
    // Consume the request marker: a later arbitrary fragment must not inherit
    // the generation of the swap that happened before it.
    var swapHost = view.closest ? view.closest('#slides-content') : null;
    if (swapHost && swapHost.dataset) delete swapHost.dataset.gbSlidesOpenGeneration;
  }
  if (token !== null && !deckOpenIsCurrent(token)) return false;
  if (token === null && slidesOpenState.deckId &&
      adopted !== slidesOpenState.deckId) {
    // An untracked fragment is not a new user selection. Put the deck that is
    // actually open back instead of retargeting edits at this response.
    requestDeckView(slidesOpenState.deckId);
    requestDeckThumbnails(slidesOpenState.deckId);
    return false;
  }
  if (slidesOpenState.pendingId && adopted !== slidesOpenState.pendingId) {
    // A stale response for the previous/blank deck finished after an explicit
    // open. Put the requested deck back instead of showing the wrong rail.
    requestDeckView(slidesOpenState.pendingId);
    requestDeckThumbnails(slidesOpenState.pendingId);
    return false;
  }
  if (slidesOpenState.pendingId === adopted) slidesOpenState.pendingId = '';
  // A tracked request or the current deck's own view is user-driven and
  // therefore authoritative.
  if (!slidesOpenState.pendingId) slidesOpenState.deckId = adopted;
  var scope = slidesScope();
  var titleEl = scope.querySelector('#presTitle');
  var heading = view.querySelector && view.querySelector('.sl-view-header h2');
  var rawHeadingName = heading && heading.textContent ? heading.textContent.trim() : '';
  // A stored/server English placeholder must never replace the localized
  // default title (or show literally in the deck heading).
  var headingName = rawHeadingName ? deckDisplayName({ name: rawHeadingName }) : '';
  if (heading && headingName && rawHeadingName !== headingName) {
    heading.textContent = headingName;
  }
  var currentTitle = titleEl && typeof titleEl.value === 'string' ? titleEl.value.trim() : '';
  var firstView = slidesOpenState.viewDeckId !== adopted;
  if (headingName && (firstView || !currentTitle ||
      currentTitle === 'Untitled Presentation' || currentTitle === slidesDefaultTitle())) {
    bindDeckTitle(adopted, headingName, scope);
  }
  slidesOpenState.viewDeckId = adopted;
  slidesOpenState.viewReady = true;
  pointDeckAt(adopted);
  updateSlidesDeckHeader(scope);
  if (slidesOpenState.railDeckId !== adopted) requestDeckThumbnails(adopted);
  maybeMarkDeckReady();
  return true;
}

/// Mark the filmstrip fragment that actually landed. A late blank-deck rail is
/// rejected and the requested deck is loaded again.
function noteOpenedRail(railId) {
  if (!railId) return true;
  if (slidesOpenState.deckId && railId !== slidesOpenState.deckId) {
    requestDeckThumbnails(slidesOpenState.deckId);
    return false;
  }
  slidesOpenState.railDeckId = railId;
  slidesOpenState.railReady = true;
  maybeMarkDeckReady();
  return true;
}

/// #4200 — a deck is open only when its matching first page and rail are both
/// usable; the loading panel follows that state instead of hoping a request
/// succeeded.
function maybeMarkDeckReady() {
  var state = slidesOpenState;
  if (state.ready) return false;
  if (!state.deckId || state.viewDeckId !== state.deckId ||
      state.railDeckId !== state.deckId || !state.viewReady || !state.railReady) {
    return false;
  }
  var scope = slidesScope();
  var view = renderedDeckView(scope);
  if (!view) return false;
  state.ready = true;
  if (scope && scope.dataset) scope.dataset.gbSlidesDeckState = 'ready';
  if (scope && scope.dataset) scope.dataset.gbSlidesOpenState = 'ready';
  if (typeof scope.setAttribute === 'function') {
    scope.setAttribute('data-gb-slides-open-state', 'ready');
  }
  var appRoot = scope && scope.querySelector ? scope.querySelector('[data-gb-app="slides"]') : null;
  if (appRoot && appRoot.dataset) appRoot.dataset.openState = 'ready';
  if (state.pendingReadyStatus) {
    openedDeckStatus(state.pendingReadyStatus, scope);
    state.pendingReadyStatus = '';
  }
  if (slidesDeckMeta().id === state.deckId) {
    hideOpenProgress(state.deckId ? state.pendingOpenGeneration : state.generation);
  }
  updateSlidesDeckHeader(scope);
  try {
    if (typeof window.CustomEvent === 'function' && document.dispatchEvent) {
      document.dispatchEvent(new CustomEvent('gb:slides-deck-open', {
        detail: { id: state.deckId, generation: state.generation }
      }));
    }
  } catch (_) { /* event is optional in offline harnesses */ }
  if (typeof resolveDeckOpenWaiters === 'function') {
    resolveDeckOpenWaiters(state.generation, state.deckId, { ok: true, canvas: true, ready: true });
  }
  return true;
}

function bindDeckCardOpener() {
  if (window.__gbSlidesCardOpenBound || typeof document.addEventListener !== 'function') return;
  window.__gbSlidesCardOpenBound = true;
  document.addEventListener('click', function (event) {
    var node = event.target;
    if (node && node.closest && node.closest('button, a, input, select, textarea')) return;
    var card = node && node.closest ? node.closest('[data-slides-deck-id]') : null;
    if (!card) return;
    var id = card.getAttribute('data-slides-deck-id');
    if (!id) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    loadDeckById(id);
  }, true);
  document.addEventListener('keydown', function (event) {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    var node = event.target;
    if (node && node.closest && node.closest('button, a, input, select, textarea')) return;
    var card = node && node.closest ? node.closest('[data-slides-deck-id]') : null;
    if (!card) return;
    var id = card.getAttribute('data-slides-deck-id');
    if (!id) return;
    if (event.preventDefault) event.preventDefault();
    loadDeckById(id);
  });
}

function deckReadFailure(response) {
  return response.json().catch(function () {
    return {};
  }).then(function (body) {
    var message = (body && (body.message || body.error)) ||
      (response.status === 404
        ? slidesT('slides-deck-not-found', 'Presentation not found')
        : 'HTTP ' + response.status);
    var error = new Error(message);
    error.status = response.status;
    error.code = body && body.code;
    error.body = body || null;
    error.retryable = !!(body && body.retryable) ||
      response.status === 408 || response.status === 429 || response.status >= 500;
    return Promise.reject(error);
  });
}

function renderedDeckView(scope) {
  return scope.querySelector('#slides-content .sl-view') ||
    scope.querySelector('.sl-view[data-presentation-id]');
}

function abortPendingOpenRequest() {
  var controller = slidesOpenState.openAbort;
  if (controller && typeof controller.abort === 'function') {
    try { controller.abort(); } catch (_) { /* already finished */ }
  }
  slidesOpenState.openAbort = null;
  slidesOpenState.inFlightKey = '';
  slidesOpenState.inFlight = null;
}

function loadDeckById(id) {
  if (!id || id === 'current' || id === 'new') return Promise.resolve({ ok: false, reason: 'invalid_id' });
  invalidateSlidesBoot();
  abortPendingOpenRequest();
  var generation = beginDeckOpen();
  var opened = typeof waitForDeckOpen === 'function'
    ? waitForDeckOpen(generation, id)
    : Promise.resolve({ ok: true, id: id });
  slidesOpenState.viewReady = false;
  slidesOpenState.railReady = false;
  slidesOpenState.ready = false;
  var scope = slidesScope();
  var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
    ? window.GBSidebarConvos.authHeaders()
    : {};
  // A first open may point at the deck before the read: there is nothing to
  // preserve. A re-open only retargets after the deck was read (#3734).
  var hasRenderedDeck = !!renderedDeckView(scope);
  if (!hasRenderedDeck) pointDeckAt(id);
  openedDeckStatus('Opening deck…', scope);
  fetch('/api/slides/' + encodeURIComponent(id), { headers: headers })
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      return r.json();
    })
    .then(function (presentation) {
      if (!deckOpenIsCurrent(generation)) return;
      // #3734 — a re-open points at the new deck only after it was read, so a
      // failed re-open never retargets saves away from the edited deck.
      if (hasRenderedDeck) pointDeckAt(id);
      applyOpenedDeck(presentation, id, {
        status: slidesT('slides-opened', 'Opened deck'),
        source: { kind: 'library' },
        persisted: true,
        generation: generation
      });
    })
    .catch(function (err) {
      if (!deckOpenIsCurrent(generation)) return;
      var retryable = !!(err && err.retryable);
      var status = err && err.status ? err.status : 0;
      var message = err && err.message ? String(err.message) : '';
      var missing = status === 404 || /presentation not found|deck not found/i.test(message);
      var msg = retryable
        ? slidesT('slides-deck-read-retry', 'Could not read the presentation. Your current deck was not changed — try again.')
        : missing
          ? slidesT('slides-deck-not-found', 'Presentation not found')
          : (message || slidesT('slides-deck-not-found', 'Deck not found'));
      if (typeof resolveDeckOpenWaiters === 'function') {
        resolveDeckOpenWaiters(generation, id, {
          ok: false,
          retryable: retryable,
          reason: (err && (err.code || err.message)) || 'open_failed'
        });
      }
      openedDeckRetry(msg, function () { loadDeckById(id); }, scope);
      // #3734 — keep the deck the user is editing on screen. Only a first open
      // with nothing rendered may show the error fragment.
      if (renderedDeckView(scope)) return;
      var titleEl = scope.querySelector('#presTitle');
      if (titleEl) titleEl.value = slidesT('slides-deck-not-found', 'Presentation not found');
      if (window.htmx) {
        requestDeckView(id, generation);
        requestDeckThumbnails(id, generation);
      }
    });
  return opened;
}

function loadNewBlankDeck() {
  invalidateSlidesBoot();
  var id = (window.crypto && typeof window.crypto.randomUUID === "function")
    ? window.crypto.randomUUID()
    : "deck-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  abortPendingOpenRequest();
  hideOpenProgress();
  closeSlidesExportDialog(slidesScope());
  var generation = beginDeckOpen();
  slidesOpenState.deckId = id;
  slidesOpenState.viewDeckId = id;
  slidesOpenState.railDeckId = id;
  slidesOpenState.viewReady = false;
  slidesOpenState.railReady = false;
  slidesOpenState.ready = false;
  slidesOpenState.pendingOpenGeneration = generation;
  // A blank deck is not an explicit file open: leave pendingId empty so a
  // later Files selection can adopt its own verified view.
  slidesOpenState.pendingId = '';
  if (window.GBSlidesClose && typeof window.GBSlidesClose.resetPersistence === 'function') {
    window.GBSlidesClose.resetPersistence();
  }
  // #4197/#4200 — a client-minted blank deck has no server object and no
  // collaboration room until the user explicitly saves it.
  slidesSetDeckMeta({
    id: id,
    persisted: false,
    source: { kind: 'new' },
    saveTarget: null,
    revision: null,
    localOnlyObjects: [],
    compatibilityWarnings: [],
    notice: ''
  });
  pointDeckAt(id);
  var titleEl = slidesScope().querySelector('#presTitle');
  if (titleEl) titleEl.value = slidesDefaultTitle();
  window.__SLIDES_PRESENTATION__ = null;
  window.__SLIDES_CURRENT_DECK__ = null;
  if (window.SlidesAnimationPersistence) window.SlidesAnimationPersistence.resetDeck();
  requestDeckView(id, generation, '&new=1');
  requestDeckThumbnails(id, generation, '&new=1');
}

function slidesSignInUrl() {
  var login = window.GB_LOGIN_URL || '/login';
  var href = (window.location && window.location.href) || '';
  if (!href) return login;
  return login + (login.indexOf('?') >= 0 ? '&' : '?') +
    'return_to=' + encodeURIComponent(href);
}

function openProgressHost(scope) {
  scope = scope || slidesScope();
  if (!scope || typeof scope.querySelector !== 'function') return null;
  var existing = scope.querySelector('#gbSlidesOpenProgress');
  if (existing) return existing;
  if (!document.createElement) return null;
  var host = document.createElement('div');
  try {
    host.id = 'gbSlidesOpenProgress';
    host.className = 'sl-open-progress';
    host.setAttribute('data-slides-open-progress', '1');
    host.setAttribute('role', 'status');
    host.setAttribute('aria-live', 'polite');
    host.style.cssText = 'display:flex;align-items:center;gap:10px;flex-wrap:wrap;padding:8px 12px;' +
      'border-bottom:1px solid var(--id-line);background:var(--id-surface-alt);color:var(--id-text);' +
      'font-size:var(--id-text-xs);';
    var main = scope.querySelector('.slides-main');
    if (main && main.parentNode && typeof main.parentNode.insertBefore === 'function') {
      main.parentNode.insertBefore(host, main);
    } else if (typeof scope.appendChild === 'function') {
      scope.appendChild(host);
    } else {
      return null;
    }
  } catch (_) {
    return null;
  }
  return host;
}

function fillOpenProgress(host, fileName, message, percent, state) {
  if (!host || typeof document.createElement !== 'function') return;
  try {
    while (host.firstChild && typeof host.removeChild === 'function') {
      host.removeChild(host.firstChild);
    }
    host.textContent = '';
    if (typeof host.appendChild !== 'function') return;
    var file = document.createElement('strong');
    file.className = 'sl-open-progress-file';
    file.setAttribute('data-slides-open-filename', '1');
    file.textContent = fileName || slidesT('slides-open-file', 'Presentation');
    host.appendChild(file);
    var label = document.createElement('span');
    label.className = 'sl-open-progress-state';
    label.setAttribute('data-slides-open-state', state || 'loading');
    label.textContent = message || slidesT('slides-open-loading', 'Opening {file}…', { file: file.textContent });
    host.appendChild(label);
    if (typeof document.createElement('progress') === 'function' || document.createElement) {
      var bar = document.createElement('progress');
      bar.className = 'sl-open-progress-bar';
      if (bar.setAttribute) {
        bar.setAttribute('max', '100');
        bar.setAttribute('value', String(percent == null ? 10 : percent));
        bar.setAttribute('aria-label', slidesT('slides-open-progress', 'Opening {file}', { file: file.textContent }));
      }
      host.appendChild(bar);
    }
    var cancel = document.createElement('button');
    cancel.type = 'button';
    cancel.className = 'save-status-cancel';
    if (cancel.setAttribute) cancel.setAttribute('data-slides-open-cancel', '1');
    cancel.textContent = slidesT('action-cancel', 'Cancel');
    cancel.style.minHeight = '44px';
    cancel.style.minWidth = '44px';
    if (typeof cancel.addEventListener === 'function') {
      cancel.addEventListener('click', function () { cancelOpenProgress(); });
    }
    host.appendChild(cancel);
    var retry = document.createElement('button');
    retry.type = 'button';
    retry.className = 'save-status-retry';
    if (retry.setAttribute) retry.setAttribute('data-slides-open-retry', '1');
    retry.textContent = slidesT('slides-retry-action', 'Try again');
    retry.style.minHeight = '44px';
    retry.style.minWidth = '44px';
    retry.hidden = true;
    if (typeof retry.addEventListener === 'function') {
      retry.addEventListener('click', function () {
        var pending = slidesOpenState.pendingOpen;
        if (pending && typeof pending.retry === 'function') pending.retry();
      });
    }
    host.appendChild(retry);
    if (host.getAttribute && host.getAttribute('data-slides-open-action') === 'signin') {
      var signin = document.createElement('button');
      signin.type = 'button';
      signin.className = 'save-status-signin';
      if (signin.setAttribute) signin.setAttribute('data-slides-open-signin', '1');
      signin.textContent = slidesT('sidebar-sign-in', 'Sign in');
      signin.style.minHeight = '44px';
      signin.style.minWidth = '44px';
      if (typeof signin.addEventListener === 'function') {
        signin.addEventListener('click', function () {
          if (window.location) window.location.href = slidesSignInUrl();
        });
      }
      host.appendChild(signin);
    }
  } catch (_) { /* the status line remains usable without the progress chrome */ }
}

function showOpenProgress(fileName, generation, retryFn, percent) {
  var scope = slidesScope();
  slidesOpenState.pendingOpen = {
    fileName: fileName,
    generation: generation,
    retry: retryFn,
    percent: percent == null ? 10 : percent
  };
  slidesOpenState.pendingOpenGeneration = generation;
  var host = openProgressHost(scope);
  if (!host) return null;
  host.hidden = false;
  if (host.setAttribute) {
    host.setAttribute('data-slides-open-action', 'loading');
    host.setAttribute('data-slides-open-generation', String(generation));
  }
  fillOpenProgress(host, fileName,
    slidesT('slides-open-loading', 'Opening {file}…', { file: fileName }),
    slidesOpenState.pendingOpen.percent, 'loading');
  return host;
}

function updateOpenProgress(generation, message, percent) {
  var pending = slidesOpenState.pendingOpen;
  if (!pending || pending.generation !== generation) return;
  if (percent != null) pending.percent = percent;
  var scope = slidesScope();
  var host = scope && typeof scope.querySelector === 'function'
    ? scope.querySelector('#gbSlidesOpenProgress') : null;
  if (!host) return;
  fillOpenProgress(host, pending.fileName, message, pending.percent, 'loading');
}

function hideOpenProgress(generation) {
  var scope = slidesScope();
  var host = scope && typeof scope.querySelector === 'function'
    ? scope.querySelector('#gbSlidesOpenProgress') : null;
  if (host && generation !== undefined && generation !== null &&
      host.getAttribute && host.getAttribute('data-slides-open-generation') &&
      host.getAttribute('data-slides-open-generation') !== String(generation)) {
    return;
  }
  if (host && host.parentNode && typeof host.parentNode.removeChild === 'function') {
    host.parentNode.removeChild(host);
  } else if (host) {
    host.hidden = true;
  }
  if (generation === undefined || generation === null ||
      (slidesOpenState.pendingOpen && slidesOpenState.pendingOpen.generation === generation)) {
    if (!slidesOpenState.pendingOpen || slidesOpenState.pendingOpen.generation === generation) {
      slidesOpenState.pendingOpen = null;
    }
  }
}

function cancelOpenProgress() {
  var pending = slidesOpenState.pendingOpen;
  var generation = pending ? pending.generation : slidesOpenState.generation;
  beginDeckOpen();
  if (slidesOpenState.openAbort && typeof slidesOpenState.openAbort.abort === 'function') {
    try { slidesOpenState.openAbort.abort(); } catch (_) { /* ignore */ }
  }
  slidesOpenState.openAbort = null;
  slidesOpenState.pendingOpen = null;
  slidesOpenState.inFlightKey = '';
  slidesOpenState.inFlight = null;
  hideOpenProgress(generation);
  var pendingDeck = slidesOpenState.pendingId;
  if (pendingDeck) slidesOpenState.pendingId = '';
  openedDeckStatus(slidesT('slides-open-cancelled', 'Open cancelled — your current deck was kept.'), slidesScope());
}

function openFailureMessage(file, error, sourceKind) {
  var status = (error && error.status) || 0;
  var label = file || slidesT('slides-open-file', 'The file');
  if (status === 401 || status === 403) {
    return {
      message: slidesT('slides-open-permission', 'Sign in to open {file}. Your current deck was not changed.', { file: label }),
      signIn: true,
      retryable: false
    };
  }
  if (status === 413) {
    return {
      message: slidesT('slides-open-too-large', '{file} is too large to import. Your current deck was not changed.', { file: label }),
      retryable: false
    };
  }
  if (status === 404 && sourceKind === 'drive') {
    return {
      message: slidesT('slides-open-drive-missing', '{file} was not found in Drive. Your current deck was not changed.', { file: label }),
      retryable: true
    };
  }
  if (!status) {
    return {
      message: slidesT('slides-open-offline', 'You appear to be offline. {file} was not opened and your current deck was not changed — try again when connected.', { file: label }),
      retryable: true
    };
  }
  if (status === 400 || status === 415 || status === 422) {
    return {
      message: slidesT('slides-open-invalid', '{file} could not be opened. It may be damaged, password-protected or not a supported presentation file. Your current deck was not changed.', { file: label }),
      retryable: false
    };
  }
  if (status === 408 || status === 429 || status >= 500) {
    return {
      message: slidesT('slides-open-temporary', '{file} could not be opened right now. Your current deck was not changed — try again.', { file: label }),
      retryable: true
    };
  }
  return {
    message: slidesT('slides-open-failed', '{file} could not be opened. Your current deck was not changed.', { file: label }),
    retryable: true
  };
}

function showOpenFailure(file, error, sourceKind, retryFn, scope, generation) {
  var info = openFailureMessage(file, error, sourceKind);
  var targetScope = scope || slidesScope();
  var progressHost = targetScope && typeof targetScope.querySelector === 'function'
    ? targetScope.querySelector('#gbSlidesOpenProgress') : null;
  slidesOpenState.pendingOpen = {
    fileName: file,
    generation: generation,
    retry: retryFn,
    percent: 100
  };
  if (progressHost) {
    if (progressHost.setAttribute) {
      progressHost.setAttribute('data-slides-open-generation', String(generation));
      progressHost.setAttribute('data-slides-open-action', info.signIn ? 'signin' : 'error');
    }
    progressHost.hidden = false;
    fillOpenProgress(progressHost, file, info.message, 100, 'error');
    var retryButton = progressHost.querySelector
      ? progressHost.querySelector('[data-slides-open-retry]') : null;
    if (retryButton) retryButton.hidden = false;
    openedDeckStatus('', targetScope);
    return;
  }
  hideOpenProgress(generation);
  slidesOpenState.pendingOpen = null;
  openedDeckRetry(info.message, retryFn, targetScope);
  if (info.signIn && typeof document.createElement === 'function') {
    var host = targetScope.querySelector && targetScope.querySelector('#saveStatus');
    if (!host) host = targetScope.querySelector && targetScope.querySelector('#slides-tools-status');
    if (host && typeof host.appendChild === 'function') {
      var signIn = document.createElement('button');
      signIn.type = 'button';
      signIn.className = 'save-status-signin';
      signIn.setAttribute('data-slides-open-signin', '1');
      signIn.textContent = slidesT('sidebar-sign-in', 'Sign in');
      signIn.style.minHeight = '44px';
      signIn.style.minWidth = '44px';
      if (typeof signIn.addEventListener === 'function') {
        signIn.addEventListener('click', function () {
          if (window.location) window.location.href = slidesSignInUrl();
        });
      }
      host.appendChild(signIn);
    }
  }
}

// #4186 — unsupported media is represented honestly as a read-only media
// placeholder. Derive the compatibility warning from the stored elements too,
// so reopening an existing deck still warns before edits/export.
function compatibilityFeatureNames(presentation) {
  var slides = presentation && Array.isArray(presentation.slides) ? presentation.slides : [];
  var known = { text: true, title: true, shape: true, image: true, table: true, chart: true };
  var caveats = [];
  function push(value) {
    var text = String(value || '').trim();
    if (text && caveats.indexOf(text) < 0) caveats.push(text);
  }
  slides.forEach(function (slide) {
    if (!slide) return;
    (slide.elements || []).forEach(function (element) {
      var kind = String((element && (element.element_type || element.type)) || 'text').toLowerCase();
      var content = element && element.content ? element.content : {};
      if (kind === 'media') {
        push(content.shape_type || 'media');
      } else if (kind === 'unsupported') {
        push(content.shape_type || kind);
      } else if (!known[kind]) {
        push(kind);
      }
    });
    (slide.media || []).forEach(function (item) {
      var kind = item && item.media_type;
      if (kind && kind !== 'image') push(kind);
    });
  });
  var warnings = presentation && Array.isArray(presentation.compatibility_warnings)
    ? presentation.compatibility_warnings : [];
  warnings.forEach(function (warning) {
    if (!warning) return;
    push(warning.media_type || warning.kind || warning.code);
  });
  return caveats;
}

function compatibilityWarningCodes(presentation) {
  var codes = [];
  var warnings = presentation && Array.isArray(presentation.compatibility_warnings)
    ? presentation.compatibility_warnings : [];
  warnings.forEach(function (warning) {
    var code = warning && warning.code ? String(warning.code) : '';
    if (code && codes.indexOf(code) < 0) codes.push(code);
  });
  var slides = presentation && Array.isArray(presentation.slides) ? presentation.slides : [];
  var hasMedia = false;
  slides.forEach(function (slide) {
    if (!slide) return;
    (slide.elements || []).forEach(function (element) {
      if (!element) return;
      var kind = String(element.element_type || element.type || '').toLowerCase();
      var content = element.content || {};
      var text = String(content.text || '').toLowerCase();
      if (kind === 'media' || (kind === 'unsupported' &&
          (content.shape_type === 'embedded_object' || text.indexOf('embedded object') >= 0 ||
           text.indexOf('ole object') >= 0))) {
        hasMedia = true;
      }
    });
  });
  if (hasMedia && codes.indexOf('unsupported_media_preserved') < 0) {
    codes.push('unsupported_media_preserved');
  }
  return codes;
}

function importFidelityNotice(presentation) {
  var caveats = compatibilityFeatureNames(presentation);
  if (!caveats.length) return '';
  return slidesT(
    'slides-import-export-notice',
    'Some features in this file may be read-only, approximated or left out on export ({features}). Review them before editing.',
    { features: caveats.join(', ') }
  );
}
window.gbSlidesImportFidelityNotice = importFidelityNotice;

function loadDrivePresentationIntoApp(linkParams) {
  var params = new URLSearchParams(window.location.search);
  var gp = linkParams || window.__gbAppParams__ || {};
  var file = params.get('file') || gp.file || gp.path;
  var bucket = params.get('bucket') || gp.bucket;
  var fileIsPath = isDriveOfficePath(file);
  var deckRef = deckRefFromParams(params, gp) || (fileIsPath ? '' : file || '');
  if (deckRef && !fileIsPath) {
    loadDeckById(deckRef);
    return Promise.resolve(false);
  }
  if (!file) return Promise.resolve(false);
  invalidateSlidesBoot();
  var fileName = String(file).split('/').pop() || 'import.pptx';
  var openKey = 'drive:' + String(bucket || '') + ':' + String(file);
  if (slidesOpenState.inFlightKey === openKey && slidesOpenState.inFlight) {
    return slidesOpenState.inFlight;
  }

  abortPendingOpenRequest();
  var generation = beginDeckOpen();
  slidesOpenState.viewReady = false;
  slidesOpenState.railReady = false;
  slidesOpenState.ready = false;
  var scope = document.querySelector('[id^="window-body-slides"]') || document;
  showOpenProgress(fileName, generation, function () {
    loadDrivePresentationIntoApp(linkParams);
  }, 15);
  openedDeckStatus(slidesT('slides-open-loading', 'Opening {file}…', { file: fileName }), scope);
  var controller = typeof window.AbortController === 'function' ? new window.AbortController() : null;
  slidesOpenState.openAbort = controller;
  var requestInit = {
    method: 'POST',
    headers: slidesCsrfHeaders(Object.assign(
      { 'Content-Type': 'application/json' },
      (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders) ? window.GBSidebarConvos.authHeaders() : {}
    )),
    body: JSON.stringify({ bucket: bucket || '', path: file, scope: 'bot' })
  };
  if (controller) requestInit.signal = controller.signal;

  // Open PPTX by its canonical storage identity so the import can retain the
  // storage validator needed for a subsequent in-place save.
  var sourceBucket = bucket || '';
  var sourcePath = file;
  async function resolveImport() {
    if (/\.pptx$/i.test(fileName)) {
      if (sourceBucket) return null;
      var opened = await fetch('/api/files/open', Object.assign({}, requestInit, {
        body: JSON.stringify({ path: file, scope: 'user' })
      }));
      if (!opened.ok) return deckReadFailure(opened);
      var target = await opened.json();
      var source = /^\/suite\/slides\/slides\.html\?bucket=([^&]+)&path=(.+)$/.exec(target.url);
      if (!source) throw new Error('Drive returned no PPTX source');
      sourceBucket = source[1];
      sourcePath = source[2];
      return null;
    }
    return fetch('/api/files/download-inline', requestInit).then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      updateOpenProgress(generation, slidesT('slides-open-importing', 'Importing {file}…', { file: fileName }), 55);
      return r.blob();
    });
  }
  var promise = resolveImport().then(function (blob) {
      var form = new FormData();
      if (blob) form.append('file', blob, fileName);
      form.append('bucket', sourceBucket);
      form.append('path', sourcePath);
      form.append('source_kind', 'drive');
      var importInit = { method: 'POST', body: form, headers: slidesCsrfHeaders() };
      if (controller) importInit.signal = controller.signal;
      updateOpenProgress(generation, slidesT('slides-open-importing', 'Importing {file}…', { file: fileName }), 75);
      return fetch('/api/slides/import', importInit);
    })
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      return r.json();
    })
    .then(function (presentation) {
      if (!deckOpenIsCurrent(generation)) return false;
      var id = presentation && presentation.id;
      if (!id) throw new Error('import returned no id');
      updateOpenProgress(generation, slidesT('slides-open-finalizing', 'Preparing the deck…'), 90);
      return applyOpenedDeck(presentation, id, {
        fallbackFile: file,
        status: slidesT('slides-open-finalizing', 'Preparing the deck…'),
        readyStatus: slidesT('slides-opened-from-drive', 'Opened from Drive'),
        source: { kind: 'drive', file: sourcePath, bucket: sourceBucket, path: sourcePath },
        persisted: true,
        notice: importFidelityNotice(presentation),
        generation: generation
      });
    })
    .catch(function (err) {
      if (!deckOpenIsCurrent(generation)) return false;
      var conflictBody = err && err.body;
      var conflict = conflictBody && (conflictBody.conflict ||
        (conflictBody.code === 'source_changed_conflict' ||
         conflictBody.code === 'source_version_conflict' ? conflictBody : null));
      if (conflict && window.GBSlidesConflict &&
          typeof window.GBSlidesConflict.show === 'function') {
        hideOpenProgress(generation);
        slidesOpenState.pendingOpen = null;
        openedDeckStatus(slidesT('slides-conflict-title', 'Drive file changed'), scope);
        window.GBSlidesConflict.show(conflict, {
          origin: 'open',
          deckId: conflictBody.presentation_id || '',
          file: sourcePath,
          bucket: sourceBucket,
          path: sourcePath,
          body: conflictBody
        });
        return false;
      }
      // #3734 — an import/read failure must not replace the deck being edited.
      // Nothing below this point changes __SLIDES_PRESENTATION_ID or the
      // rendered view; the status line offers the retry.
      showOpenFailure(fileName, err, 'drive', function () {
        loadDrivePresentationIntoApp(linkParams);
      }, scope, generation);
      return false;
    })
    .then(function (result) {
      if (slidesOpenState.inFlight === promise) {
        slidesOpenState.inFlight = null;
        slidesOpenState.inFlightKey = '';
      }
      if (slidesOpenState.openAbort === controller) slidesOpenState.openAbort = null;
      return result;
    });
  slidesOpenState.inFlightKey = openKey;
  slidesOpenState.inFlight = promise;
  return promise;
}

/// #4200 — open a PPTX chosen on this device through the same import endpoint
/// and guards as Drive. The current deck stays on screen until the matching
/// first page and rail are ready; slow double-clicks share one import.
function openDevicePresentation(file) {
  if (!file || !file.name) return Promise.resolve(false);
  var fileName = String(file.name);
  if (!/\.(pptx|md|json)$/i.test(fileName)) {
    var scope = slidesScope();
    var message = slidesT(
      'slides-open-unsupported',
      '{file} is not a supported presentation file. Choose a .pptx file.',
      { file: fileName }
    );
    openedDeckStatus(message, scope);
    return Promise.resolve(false);
  }
  invalidateSlidesBoot();
  var openKey = 'device:' + fileName + ':' + String(file.size || '') + ':' + String(file.lastModified || '');
  if (slidesOpenState.inFlightKey === openKey && slidesOpenState.inFlight) {
    return slidesOpenState.inFlight;
  }
  abortPendingOpenRequest();
  var generation = beginDeckOpen();
  slidesOpenState.viewReady = false;
  slidesOpenState.railReady = false;
  slidesOpenState.ready = false;
  var openScope = slidesScope();
  showOpenProgress(fileName, generation, function () {
    openDevicePresentation(file);
  }, 20);
  openedDeckStatus(slidesT('slides-open-loading', 'Opening {file}…', { file: fileName }), openScope);
  var controller = typeof window.AbortController === 'function' ? new window.AbortController() : null;
  slidesOpenState.openAbort = controller;
  var form = new FormData();
  form.append('file', file, fileName);
  form.append('source_kind', 'device');
  form.append('path', fileName);
  var init = { method: 'POST', body: form, headers: slidesCsrfHeaders() };
  if (controller) init.signal = controller.signal;
  var promise = fetch('/api/slides/import', init)
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      updateOpenProgress(generation, slidesT('slides-open-finalizing', 'Preparing the deck…'), 90);
      return r.json();
    })
    .then(function (presentation) {
      if (!deckOpenIsCurrent(generation)) return false;
      var id = presentation && presentation.id;
      if (!id) throw new Error('import returned no id');
      return applyOpenedDeck(presentation, id, {
        fallbackFile: fileName,
        status: slidesT('slides-open-finalizing', 'Preparing the deck…'),
        readyStatus: slidesT('slides-opened-from-device', 'Opened from device'),
        source: { kind: 'device', file: fileName },
        persisted: true,
        notice: importFidelityNotice(presentation),
        generation: generation
      });
    })
    .catch(function (err) {
      if (!deckOpenIsCurrent(generation)) return false;
      showOpenFailure(fileName, err, 'device', function () {
        openDevicePresentation(file);
      }, openScope, generation);
      return false;
    })
    .then(function (result) {
      if (slidesOpenState.inFlight === promise) {
        slidesOpenState.inFlight = null;
        slidesOpenState.inFlightKey = '';
      }
      if (slidesOpenState.openAbort === controller) slidesOpenState.openAbort = null;
      return result;
    });
  slidesOpenState.inFlightKey = openKey;
  slidesOpenState.inFlight = promise;
  return promise;
}

/// #4197 — local preview runs directly from the scene on screen; it never
/// asks the server for a stored deck or blocks on collaboration.
window.GBSlidesPresent = function (options) {
  options = options || {};
  if (typeof window.GBSlidesStartPresent === 'function') {
    window.GBSlidesStartPresent(options);
  } else {
    return false;
  }
  var meta = slidesDeckMeta();
  if (meta.id && meta.persisted !== false && !slidesDeckIsLocal()) {
    var headers = { 'Content-Type': 'application/json' };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === 'function') {
      headers = security.buildAuthHeaders(headers);
    }
    fetch('/api/slides/presenter/start', {
      method: 'POST',
      headers: headers,
      body: JSON.stringify({ presentation_id: meta.id })
    }).catch(function () { /* local preview already started */ });
  }
  return true;
};

/// #4197 — capture the current scene as a save payload so a local deck can be
/// persisted only after the explicit Save-and-continue destination choice.
/// #4186 — the DOM capture is merged over the loaded deck model so native
/// data (`chart_data`, `table_data`, rich paragraphs/runs, notes, font styles)
/// and off-screen slides survive a full-deck UI save instead of being dropped.
window.gbSlidesCaptureDeckPayload = function (id, titleText) {
  var scope = slidesScope();
  var canvas = (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === 'function' &&
      window.SlideCanvas.activeCanvas()) ||
    (scope && scope.querySelector ? scope.querySelector('#slide-canvas') : null);
  var titleEl = scope && scope.querySelector ? scope.querySelector('#presTitle') : null;
  var name = String(titleText || (titleEl && titleEl.value) || '').trim() || slidesDefaultTitle();
  if ((name === 'Untitled Presentation' || name === slidesDefaultTitle()) && deckDisplayName(null, metaFileName())) {
    name = deckDisplayName(null, metaFileName());
  }
  var modelDeck = window.__SLIDES_PRESENTATION__ || window.__SLIDES_CURRENT_DECK__ || null;
  if (!modelDeck || !Array.isArray(modelDeck.slides)) modelDeck = null;
  function elementsIn(root, modelSlide) {
    var out = [];
    if (!root || typeof root.querySelectorAll !== 'function') return out;
    var list = root.querySelectorAll('.sl-element');
    for (var i = 0; i < list.length; i += 1) out.push(slideElementFromDom(list[i], i, modelSlide));
    return out;
  }
  var currentIndex = canvas && canvas.dataset ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
  var rail = scope && scope.querySelector ? scope.querySelector('#sidebar-thumbs') : null;
  var thumbs = rail && rail.querySelectorAll ? rail.querySelectorAll('.sl-thumb') : [];
  var thumbByIndex = {};
  var maxThumbIndex = -1;
  if (thumbs && thumbs.length) {
    for (var t = 0; t < thumbs.length; t += 1) {
      var rawIndex = thumbs[t].getAttribute && (thumbs[t].getAttribute('data-index') || thumbs[t].getAttribute('data-slide'));
      var thumbIndex = parseInt(rawIndex, 10);
      if (!isFinite(thumbIndex) || thumbIndex < 0) continue;
      thumbByIndex[thumbIndex] = thumbs[t];
      if (thumbIndex > maxThumbIndex) maxThumbIndex = thumbIndex;
    }
  }
  var totalRaw = 0;
  if (rail && rail.getAttribute) {
    totalRaw = parseInt(rail.getAttribute('data-window-total') || rail.getAttribute('data-thumb-total') || '', 10) || 0;
    if (!totalRaw && rail.querySelector) {
      var railNode = rail.querySelector('.sl-thumb-rail[data-thumb-total]');
      if (railNode && railNode.getAttribute) {
        totalRaw = parseInt(railNode.getAttribute('data-thumb-total') || '', 10) || 0;
      }
    }
  }
  if (!totalRaw && thumbs.length && thumbs[0].getAttribute) {
    totalRaw = parseInt(thumbs[0].getAttribute('data-thumb-total') || '', 10) || 0;
  }
  var modelCount = modelDeck ? modelDeck.slides.length : 0;
  var count = Math.max(1, totalRaw || 0, maxThumbIndex + 1, currentIndex + 1, modelCount);
  var currentBg = canvas && canvas.dataset && canvas.dataset.bg ? canvas.dataset.bg : '#ffffff';
  function slideBackground(thumb) {
    if (!thumb || typeof thumb.querySelector !== 'function') return currentBg;
    var preview = thumb.querySelector('.sl-thumb-preview') || thumb.querySelector('.sl-scene');
    if (preview && preview.dataset && preview.dataset.bg) return preview.dataset.bg;
    if (preview && preview.style) {
      if (preview.style.backgroundColor) return preview.style.backgroundColor;
      if (preview.style.background) return preview.style.background;
    }
    return currentBg;
  }
  function slideIdFor(index, thumb) {
    var key = thumb && thumb.getAttribute && (thumb.getAttribute('data-thumb-key') || thumb.getAttribute('data-slide-key'));
    if (key) return String(key);
    if (index === currentIndex && canvas && canvas.getAttribute) {
      var canvasKey = canvas.getAttribute('data-slide-key');
      if (canvasKey) return String(canvasKey);
    }
    if (canvas && canvas.dataset && canvas.dataset.slideId && String(canvas.dataset.slideId) !== '') {
      return 'slide-' + index + '-' + id;
    }
    return 'slide-' + index;
  }
  var slides = [];
  for (var index = 0; index < count; index += 1) {
    var thumb = thumbByIndex[index] || null;
    var source = null;
    if (index === currentIndex && canvas && canvas.querySelectorAll) {
      source = canvas;
    } else if (thumb && typeof thumb.querySelector === 'function') {
      source = thumb.querySelector('.sl-scene') || thumb.querySelector('.sl-thumb-preview') || thumb;
    } else if (index === currentIndex) {
      source = canvas;
    }
    var modelSlide = modelDeck && modelDeck.slides ? modelDeck.slides[index] : null;
    var elements;
    if (source || !modelSlide) {
      elements = elementsIn(source, modelSlide);
    } else {
      elements = [];
    }
    var slide = modelSlide ? slidesCaptureClone(modelSlide) : {
      id: slideIdFor(index, thumb),
      layout: 'blank',
      elements: elements,
      background: { bg_type: 'solid', color: slideBackground(thumb) }
    };
    if (!slide.id) slide.id = slideIdFor(index, thumb);
    if (!slide.layout) slide.layout = 'blank';
    if (!slide.background) slide.background = { bg_type: 'solid', color: slideBackground(thumb) };
    slide.elements = elements;
    if (modelSlide && !source) slide.elements = slidesCaptureClone(modelSlide.elements || []);
    slides.push(slide);
  }
  return { id: id, name: name, slides: slides };
};

function slidesCaptureClone(value) {
  if (value === undefined || value === null) return value;
  try { return JSON.parse(JSON.stringify(value)); } catch (_) { return value; }
}

function slidesCaptureTransparent(value) {
  var text = String(value === null || value === undefined ? '' : value).trim().toLowerCase();
  return !text || text === 'transparent' || text === 'none' ||
    /^rgba\([^)]*,\s*0(?:\.0+)?%?\s*\)$/.test(text) ||
    /^rgba?\([^)]*\/\s*0(?:\.0+)?%?\s*\)$/.test(text);
}

function slidesCaptureHexColor(value) {
  var text = String(value === null || value === undefined ? '' : value).trim();
  if (!text || text === 'transparent' || text === 'none') return '';
  var hex = text.replace(/^#/, '');
  if (/^[0-9a-fA-F]{3}$/.test(hex)) {
    hex = hex.charAt(0) + hex.charAt(0) + hex.charAt(1) + hex.charAt(1) +
      hex.charAt(2) + hex.charAt(2);
  }
  if (/^[0-9a-fA-F]{6}$/.test(hex)) return hex.toLowerCase();
  var match = /^rgba?\(\s*([0-9.]+)\s*(?:,|\s)\s*([0-9.]+)\s*(?:,|\s)\s*([0-9.]+)(?:\s*(?:,|\/)\s*([0-9.]+%?))?\s*\)$/i.exec(text);
  if (!match) return '';
  if (match[4] !== undefined) {
    var alpha = String(match[4]).slice(-1) === '%'
      ? parseFloat(match[4]) / 100
      : parseFloat(match[4]);
    if (!isFinite(alpha) || alpha <= 0) return '';
  }
  var channels = [match[1], match[2], match[3]].map(function (channel) {
    var number = Math.max(0, Math.min(255, Math.round(parseFloat(channel) || 0)));
    return ('0' + number.toString(16)).slice(-2);
  });
  return channels.join('');
}

function slidesCaptureSameColor(left, right) {
  var a = slidesCaptureHexColor(left) || String(left === null || left === undefined ? '' : left).trim().replace(/^#/, '').toLowerCase();
  var b = slidesCaptureHexColor(right) || String(right === null || right === undefined ? '' : right).trim().replace(/^#/, '').toLowerCase();
  return a !== '' && a === b;
}

function slidesCaptureFallbackColor(value) {
  var hex = slidesCaptureHexColor(value);
  return hex === '0f172a' || hex === 'f8fafc';
}

function slidesCaptureStyle(el, modelStyle, type) {
  var style = slidesCaptureClone(modelStyle || {}) || {};
  if (!el || !el.style) return style;
  // Image/media/table/chart style is not authored by the DOM renderer: the
  // inherited typography/colour defaults it writes inline must not become
  // model edits (#4186).
  if (type === 'image' || type === 'media' || type === 'table' || type === 'chart') return style;
  var domColor = slidesCaptureHexColor(el.style.color);
  if (domColor) {
    if (style.color) {
      if (!slidesCaptureSameColor(style.color, domColor)) style.color = '#' + domColor;
    } else if (!slidesCaptureFallbackColor(domColor)) {
      // The renderer paints absent colours with its default ink (#0f172a on a
      // light page, #f8fafc on a dark one); only an authored edit adds colour.
      style.color = '#' + domColor;
    }
  }
  var bg = el.style.backgroundColor || el.style.background || '';
  if (!slidesCaptureTransparent(bg)) {
    var domFill = slidesCaptureHexColor(bg);
    if (domFill) {
      if (!style.fill || !slidesCaptureSameColor(style.fill, domFill)) {
        style.fill = '#' + domFill;
      }
    } else {
      style.fill = bg;
    }
  }
  var fontSize = parseFloat(el.style.fontSize);
  if (isFinite(fontSize)) {
    var modelSize = parseFloat(style.font_size);
    if (isFinite(modelSize)) {
      if (Math.abs(modelSize - fontSize) > 0.01) style.font_size = fontSize;
    } else if (Math.abs(fontSize - 16) > 0.01) {
      style.font_size = fontSize;
    }
  }
  if (el.style.fontFamily) {
    var domFamily = String(el.style.fontFamily).replace(/["']/g, '');
    var domFirst = domFamily.split(',')[0].trim();
    var modelFamily = style.font_family ? String(style.font_family) : '';
    var modelFirst = modelFamily.split(',')[0].trim().replace(/^["']|["']$/g, '').toLowerCase();
    if (modelFamily) {
      if (domFirst.toLowerCase() !== modelFirst) {
        style.font_family = domFirst || domFamily;
      }
    } else if (domFirst && domFirst.toLowerCase() !== 'geist') {
      style.font_family = domFirst || domFamily;
    }
  }
  if (el.style.fontWeight) {
    if (!style.font_weight || String(style.font_weight).toLowerCase() !== String(el.style.fontWeight).toLowerCase()) {
      style.font_weight = el.style.fontWeight;
    }
  }
  if (el.style.fontStyle) {
    if (!style.font_style || String(style.font_style).toLowerCase() !== String(el.style.fontStyle).toLowerCase()) {
      style.font_style = el.style.fontStyle;
    }
  }
  if (el.style.textAlign) {
    var domAlign = String(el.style.textAlign).toLowerCase();
    if (style.text_align) {
      if (String(style.text_align).toLowerCase() !== domAlign) style.text_align = el.style.textAlign;
    } else if (domAlign !== 'left') {
      style.text_align = el.style.textAlign;
    }
  }
  var lineHeight = parseFloat(el.style.lineHeight);
  if (isFinite(lineHeight) && lineHeight > 0) style.line_height = lineHeight;
  var radius = parseFloat(el.style.borderRadius);
  if (isFinite(radius) && radius >= 0) {
    var modelRadius = parseFloat(style.border_radius);
    if (isFinite(modelRadius)) {
      if (Math.abs(modelRadius - radius) > 0.01) style.border_radius = radius;
    } else if (Math.abs(radius - 12) > 0.01) {
      style.border_radius = radius;
    }
  }
  var opacity = parseFloat(el.style.opacity);
  if (isFinite(opacity)) {
    var modelOpacity = parseFloat(style.opacity);
    if (isFinite(modelOpacity)) {
      if (Math.abs(modelOpacity - opacity) > 0.001) {
        style.opacity = Math.max(0, Math.min(1, opacity));
      }
    } else if (opacity < 1) {
      style.opacity = Math.max(0, Math.min(1, opacity));
    }
  }
  if (el.style.alignItems) {
    var align = String(el.style.alignItems).toLowerCase();
    var domVertical = align === 'center' ? 'middle' :
      (align === 'flex-end' || align === 'end' ? 'bottom' : 'top');
    if (style.vertical_align) {
      var modelVertical = String(style.vertical_align).toLowerCase();
      if (modelVertical === 'center') modelVertical = 'middle';
      if (modelVertical === 'end') modelVertical = 'bottom';
      if (modelVertical !== domVertical) style.vertical_align = domVertical;
    } else if (domVertical !== 'middle') {
      style.vertical_align = domVertical;
    }
  }
  if ((el.getAttribute && el.getAttribute('dir') === 'rtl') || el.style.direction === 'rtl') {
    style.rtl = true;
  } else if (el.style.direction === 'ltr') {
    style.rtl = false;
  }
  var bullet = (el.dataset && el.dataset.bullet) || '';
  if (!bullet && el.querySelector) {
    var marker = el.querySelector('[data-bullet]');
    if (marker && marker.getAttribute) bullet = marker.getAttribute('data-bullet') || '';
  }
  if (bullet) style.bullet = bullet;
  return style;
}

function slidesCaptureContent(el, type, modelContent) {
  var model = slidesCaptureClone(modelContent || {}) || {};
  if (type === 'text' || type === 'title' || type === 'shape') {
    var host = el.querySelector ? el.querySelector('.sl-text') : null;
    var payload = window.SlidesUndoPayload;
    var captured = null;
    if (payload && typeof payload.contentFromElement === 'function') {
      try { captured = payload.contentFromElement(el); } catch (_) { captured = null; }
    }
    if (!captured || typeof captured !== 'object') {
      var textHost = host || (el.querySelector ? el.querySelector('p, h1, h2, h3, span') : null);
      captured = {
        text: (textHost ? textHost.textContent : el.textContent) || '',
        html: textHost && textHost.innerHTML ? textHost.innerHTML : ''
      };
    }
    var capturedText = typeof captured.text === 'string' ? captured.text : '';
    var next = Object.assign({}, model);
    next.text = capturedText;
    var modelParagraphs = Array.isArray(model.paragraphs) ? model.paragraphs : [];
    var capturedParagraphs = Array.isArray(captured.paragraphs) ? captured.paragraphs : [];
    if (modelParagraphs.length && (model.text === undefined || model.text === capturedText)) {
      next.paragraphs = slidesCaptureClone(modelParagraphs);
    } else if (capturedParagraphs.length) {
      next.paragraphs = slidesCaptureClone(capturedParagraphs);
    }
    if (captured.text_run && typeof captured.text_run === 'object') {
      next.text_run = slidesCaptureClone(captured.text_run);
    }
    if (captured.html && !next.paragraphs.length) next.html = captured.html;
    else if (next.paragraphs.length) delete next.html;
    if (type === 'shape' && !next.shape_type) {
      next.shape_type = (el.getAttribute && (el.getAttribute('data-shape-type') || el.getAttribute('data-shape'))) || 'rectangle';
    }
    return next;
  }
  // chart/table/image/media: keep the native model payload (chart_data,
  // table_data, src/crop/alt/shape_type). Only fill fields the model lacks.
  var rich = Object.assign({}, model);
  if (type === 'image') {
    if (!rich.src) {
      var img = el.querySelector ? el.querySelector('img') : null;
      rich.src = img && img.getAttribute ? (img.getAttribute('src') || '') : '';
    }
    // Never synthesize text="" for an image: PPTX import leaves it absent and
    // adding an empty label changes the picture signature on round-trip.
  } else if (type === 'media') {
    if (!rich.shape_type) {
      rich.shape_type = (el.getAttribute && (el.getAttribute('data-shape-type') || el.getAttribute('data-shape'))) || '';
    }
    if (!rich.text) {
      var mediaHost = el.querySelector ? el.querySelector('.sl-text') : null;
      rich.text = (mediaHost ? mediaHost.textContent : el.textContent) || '';
    }
  } else if (!Object.keys(rich).length) {
    var fallbackHost = el.querySelector ? el.querySelector('.sl-text') : null;
    rich.text = (fallbackHost ? fallbackHost.textContent : el.textContent) || '';
    if (type === 'shape') {
      rich.shape_type = (el.getAttribute && (el.getAttribute('data-shape-type') || el.getAttribute('data-shape'))) || 'rectangle';
    }
  }
  return rich;
}

function metaFileName() {
  var meta = slidesDeckMeta();
  return (meta.source && (meta.source.file || meta.source.path)) || '';
}

function slidesCaptureModelElement(modelSlide, id) {
  if (!modelSlide || !Array.isArray(modelSlide.elements) || !id) return null;
  for (var i = 0; i < modelSlide.elements.length; i += 1) {
    if (modelSlide.elements[i] && String(modelSlide.elements[i].id) === String(id)) {
      return modelSlide.elements[i];
    }
  }
  return null;
}

function slideElementFromDom(el, index, modelSlide) {
  if (!el) return null;
  var domType = (el.dataset && el.dataset.type) || 'text';
  if (domType === 'title') domType = 'text';
  var id = (el.dataset && (el.dataset.id || el.dataset.previewId)) ||
    (el.getAttribute && (el.getAttribute('data-id') || el.getAttribute('data-preview-id'))) ||
    ('el-' + index);
  var modelElement = slidesCaptureModelElement(modelSlide, id);
  if (el.__gbTableLastElement && el.__gbTableLastElement.content &&
      (domType === 'table' || el.__gbTableLastElement.element_type === 'table')) {
    modelElement = slidesCaptureClone(el.__gbTableLastElement);
  }
  var base = modelElement ? slidesCaptureClone(modelElement) : {};
  var type = base.element_type || domType;
  if (type === 'title') type = 'text';
  var content = slidesCaptureContent(el, type, base.content);
  var style = slidesCaptureStyle(el, base.style, type);
  var width = parseFloat(el.style && el.style.width) || parseFloat(el.offsetWidth);
  if (!isFinite(width) || width <= 0) width = parseFloat(base.width) || 120;
  var height = parseFloat(el.style && el.style.height) || parseFloat(el.offsetHeight);
  if (!isFinite(height) || height <= 0) height = parseFloat(base.height) || 80;
  var x = parseFloat(el.style && el.style.left);
  if (!isFinite(x)) x = parseFloat(base.x) || 0;
  var y = parseFloat(el.style && el.style.top);
  if (!isFinite(y)) y = parseFloat(base.y) || 0;
  var rotation = parseFloat(el.dataset && el.dataset.rotation);
  if (!isFinite(rotation)) rotation = parseFloat(base.rotation) || 0;
  var zIndex = NaN;
  var domZ = parseInt(el.style && el.style.zIndex, 10);
  var baseZ = parseInt(base.z_index, 10);
  if (isFinite(baseZ)) {
    if (!isFinite(domZ)) {
      zIndex = baseZ;
    } else {
      // Server fragments render editable elements at model z_index +
      // inherited elements + 1; undo that display offset on capture.
      var inherited = modelSlide && modelSlide.background &&
        Array.isArray(modelSlide.background.inherited_elements)
        ? modelSlide.background.inherited_elements.length : 0;
      var offset = inherited + 1;
      if (domZ === baseZ) zIndex = baseZ;
      else if (domZ === baseZ + offset) zIndex = baseZ;
      else zIndex = domZ - offset;
    }
  } else {
    zIndex = isFinite(domZ) ? domZ : 0;
  }
  return {
    id: id,
    element_type: type,
    x: x,
    y: y,
    width: width,
    height: height,
    rotation: rotation,
    content: content,
    style: style,
    animations: Array.isArray(base.animations) ? base.animations : [],
    z_index: zIndex,
    locked: typeof base.locked === 'boolean' ? base.locked : false
  };
}

window.gbSlidesOpenDeck = function (id) { return loadDeckById(id); };
window.gbSlidesOpenDeckById = loadDeckById;
window.gbSlidesOpenFromDrive = loadDrivePresentationIntoApp;
window.gbSlidesOpenFromDevice = openDevicePresentation;
window.gbSlidesOpenFromDeviceFile = openDevicePresentation;
window.gbSlidesNewDeck = loadNewBlankDeck;
window.gbSlidesPresent = window.GBSlidesPresent;
window.gbSlidesCancelOpen = cancelOpenProgress;
window.gbSlidesSyncOpenedView = syncOpenedDeckView;
window.gbSlidesRailOpened = noteOpenedRail;
window.gbSlidesRequestThumbnails = requestDeckThumbnails;

var gbSlidesOriginalRebindCollab = window.gbSlidesRebindCollab;

function disconnectSlidesCollab() {
  if (window.GBCollab && typeof window.GBCollab.disconnect === 'function') {
    try { window.GBCollab.disconnect(); } catch (_) { /* presence is optional */ }
  }
  if (window.SlidesPresence && typeof window.SlidesPresence.clearAll === 'function') {
    try { window.SlidesPresence.clearAll(); } catch (_) { /* ignore */ }
  }
}

function connectSlidesCollab() {
  if (!window.GBCollab && !gbSlidesOriginalRebindCollab) return;
  if (slidesDeckIsLocal()) {
    disconnectSlidesCollab();
    return;
  }
  var id = (window.getSlidesPresentationId && window.getSlidesPresentationId()) ||
    slidesOpenState.deckId;
  if (!id || id === 'current' || id === 'new') return;
  if (window.GBCollab && window.GBCollab.docId === id && window.GBCollab.connected) return;
  try {
    if (gbSlidesOriginalRebindCollab) {
      gbSlidesOriginalRebindCollab();
      return;
    }
    if (typeof initCollab === 'function') {
      initCollab();
      return;
    }
    if (window.GBCollab && typeof window.GBCollab.connect === 'function') {
      window.GBCollab.connect({ app: 'slides', docId: id });
    }
  } catch (_) {
    // Presence is optional: unavailable collaboration must never stop local
    // editing or saving.
    disconnectSlidesCollab();
  }
}

/// #4197 — a client-minted local deck has no collaboration room; never open a
/// socket for it and never let an unavailable presence surface block editing.
window.gbSlidesRebindCollab = function () {
  if (slidesDeckIsLocal()) {
    disconnectSlidesCollab();
    return;
  }
  if (typeof gbSlidesOriginalRebindCollab === 'function') gbSlidesOriginalRebindCollab();
};

function ensureSlidesDevicePicker(scope) {
  scope = scope || slidesScope();
  if (!scope || typeof scope.querySelector !== 'function') return null;
  var existing = scope.querySelector('#gbSlidesDevicePicker');
  if (existing) return existing;
  if (typeof document.createElement !== 'function') return null;
  var input = document.createElement('input');
  input.type = 'file';
  input.id = 'gbSlidesDevicePicker';
  if (input.setAttribute) {
    input.setAttribute('class', 'gb-visually-hidden');
    input.setAttribute('accept', '.pptx,.md,.json,application/vnd.openxmlformats-officedocument.presentationml.presentation');
    input.setAttribute('data-slides-device-picker', '1');
    input.setAttribute('aria-label', slidesT('slides-open-device', 'Open from device'));
  }
  if (input.style) {
    input.style.position = 'fixed';
    input.style.left = '-9999px';
    input.style.width = '1px';
    input.style.height = '1px';
    input.style.opacity = '0';
  }
  if (typeof input.addEventListener === 'function') {
    input.addEventListener('change', function () {
      var files = input.files;
      if (files && files[0]) openDevicePresentation(files[0]);
      try { input.value = ''; } catch (_) { /* ignore */ }
    });
  }
  var host = scope.querySelector('.slides-toolbar') || scope;
  if (host && typeof host.appendChild === 'function') host.appendChild(input);
  else if (typeof scope.appendChild === 'function') scope.appendChild(input);
  return input;
}

window.gbSlidesOpenFromDevicePicker = function () {
  var input = ensureSlidesDevicePicker();
  if (input && typeof input.click === 'function') input.click();
};

function isSlidesScopeTarget(target) {
  if (target && target.closest) {
    if (target.closest('[data-gb-app="slides"]') || target.closest('[id^="window-body-slides"]')) return true;
  }
  var focused = document.querySelector ? document.querySelector('.window-focused') : null;
  if (focused && focused.querySelector) {
    return !!focused.querySelector('[data-gb-app="slides"]');
  }
  if (document.querySelector) return !!document.querySelector('[data-gb-app="slides"]');
  return true;
}

function bindSlidesCommands() {
  if (window.__gbSlidesCommandsBound || typeof document.addEventListener !== 'function') return;
  window.__gbSlidesCommandsBound = true;
  document.addEventListener('click', function (event) {
    var target = event.target;
    var button = target && target.closest
      ? target.closest('button[hx-post="/api/slides/presenter/start"], button[data-slides-present]')
      : null;
    if (!button) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopImmediatePropagation) event.stopImmediatePropagation();
    else if (event.stopPropagation) event.stopPropagation();
    window.GBSlidesPresent({ returnFocus: button, invoker: button });
  }, true);
  document.addEventListener('keydown', function (event) {
    var target = event.target;
    if (target && target.closest && target.closest('input,textarea,select,[contenteditable="true"]')) {
      var modKey = event.ctrlKey || event.metaKey;
      if (!(modKey && String(event.key || '').toLowerCase() === 'o')) return;
    }
    var key = String(event.key || '').toLowerCase();
    var mod = event.ctrlKey || event.metaKey;
    if (mod && !event.altKey && !event.shiftKey && key === 'o') {
      if (!isSlidesScopeTarget(target)) return;
      if (event.preventDefault) event.preventDefault();
      window.gbSlidesOpenFromDevicePicker();
      return;
    }
    if (key === 'f5' && !event.altKey && !mod) {
      if (!isSlidesScopeTarget(target)) return;
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      var invoker = document.activeElement && document.activeElement !== document.body
        ? document.activeElement : target;
      window.GBSlidesPresent({
        from: event.shiftKey ? 'current' : 'beginning',
        returnFocus: invoker,
        invoker: invoker
      });
    }
  });
}

function bindSlidesFileDrop() {
  var scope = slidesScope();
  if (!scope || scope.__gbSlidesDropBound || typeof scope.addEventListener !== 'function') return;
  scope.__gbSlidesDropBound = true;
  scope.addEventListener('dragover', function (event) {
    if (event.dataTransfer && event.dataTransfer.types &&
        Array.prototype.indexOf.call(event.dataTransfer.types, 'Files') >= 0 &&
        event.preventDefault) {
      event.preventDefault();
    }
  });
  scope.addEventListener('drop', function (event) {
    var files = event.dataTransfer && event.dataTransfer.files;
    if (!files || !files.length) return;
    if (event.preventDefault) event.preventDefault();
    openDevicePresentation(files[0]);
  });
}

function slidesInit() {
  injectCanvasStyles();
  initSidebar();
  initAuth();
  bindDeckCardOpener();
  bindSlidesCommands();
  bindSlidesFileDrop();
  ensureSlidesDevicePicker();
  window.SlidesCanvas = SlideCanvas;
  if (!slidesDeckIsLocal() && window.SlidesPresenter &&
      window.SlidesPresenter.refreshPresenterStatus) {
    window.SlidesPresenter.refreshPresenterStatus();
  }
  var initialView = document.querySelector(".sl-view[data-presentation-id]");
  if (initialView && initialView.dataset.presentationId &&
      initialView.dataset.presentationId !== "current" &&
      initialView.dataset.presentationId !== "new") {
    pointDeckAt(initialView.dataset.presentationId);
  }
  var bootRef = deckRefFromParams(
    new URLSearchParams(window.location.search),
    window.__gbAppParams__ || {}
  );
  var gpBoot = window.__gbAppParams__ || {};
  var bootFile = (new URLSearchParams(window.location.search)).get('file') || gpBoot.file;
  var bootFileIsPath = isDriveOfficePath(bootFile);
  var requestedDeck = bootRef || (bootFileIsPath ? '' : bootFile || '');
  if (requestedDeck) {
    loadDeckById(requestedDeck);
  } else if (bootFileIsPath) {
    loadDrivePresentationIntoApp();
  } else if (typeof window.gbSlidesBootDefaultDeck === "function") {
    window.gbSlidesBootDefaultDeck();
  } else {
    loadNewBlankDeck();
  }
  connectSlidesCollab();
  if (!window.__gbSlidesHeaderSyncBound) {
    window.__gbSlidesHeaderSyncBound = true;
    document.addEventListener('htmx:afterSwap', function (event) {
      var target = (event && event.detail && event.detail.target) || (event && event.target);
      if (!target) return;
      var host = target.id === 'slides-content' ? target :
        (target.closest ? target.closest('#slides-content') : null);
      if (!host) return;
      updateSlidesDeckHeader();
    });
  }
  // #3270 — the deck title posts to /api/slides/save through htmx; show the
  // write target and fidelity it returns instead of dropping the response.
  if (!window.__gbSlidesSaveNoticeBound) {
    window.__gbSlidesSaveNoticeBound = true;
    document.addEventListener('htmx:afterRequest', function (event) {
      var detail = event.detail || {};
      var elt = detail.elt;
      if (!elt || elt.id !== 'presTitle') return;
      var responseBody = null;
      try {
        responseBody = detail.xhr && detail.xhr.responseText
          ? JSON.parse(detail.xhr.responseText) : null;
      } catch (_) { responseBody = null; }
      if (responseBody && window.GBSlidesConflict &&
          typeof window.GBSlidesConflict.fromBody === 'function' &&
          window.GBSlidesConflict.fromBody(responseBody)) {
        // #4201 — 01b_save_close.js already rendered the source-conflict choice.
        return;
      }
      if (window.GBOfficeSaveNotice) {
        window.GBOfficeSaveNotice.fromXhr(detail.xhr, { app: 'slides' });
      }
    });
  }
  if (!window.__gbSlidesDeepLinkBound) {
    window.__gbSlidesDeepLinkBound = true;
    document.addEventListener('gb:deep-link', function (event) {
      var detail = event.detail || {};
      var appId = detail.appId || '';
      if (appId === 'slides' || appId.indexOf('slides-') === 0) {
        var lp = detail.params || null;
        var p = new URLSearchParams(window.location.search);
        var ref = lp ? deckRefFromParams(new URLSearchParams(), lp) : deckRefFromParams(p, window.__gbAppParams__ || {});
        var f = (lp && (lp.file || lp.path)) || p.get('file') || (window.__gbAppParams__ || {}).file;
        if (ref && !isDriveOfficePath(ref)) {
          loadDeckById(ref);
        } else if (f && isDriveOfficePath(f)) {
          loadDrivePresentationIntoApp(lp);
        } else if (ref) {
          loadDeckById(ref);
        }
      }
    });
  }
}

if (document.readyState === 'loading') {
  window.addEventListener('DOMContentLoaded', slidesInit);
} else {
  slidesInit();
}
