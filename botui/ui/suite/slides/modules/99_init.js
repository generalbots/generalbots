"use strict";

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
  var placeholder = !name || name === 'Untitled Presentation' ||
    name === 'Imported Presentation';
  if (!placeholder) return name;
  var fromFile = deckFileStem(fallbackFile);
  if (fromFile) return fromFile;
  return name;
}

function pointDeckAt(id) {
  if (!id || id === 'current' || id === 'new') {
    id = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || id;
  }
  window.__SLIDES_PRESENTATION_ID = id;
  if (window.gbSlidesRebindCollab) window.gbSlidesRebindCollab();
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
function applyOpenedDeck(presentation, id, options) {
  options = options || {};
  var generation = options.generation === undefined
    ? slidesOpenState.generation
    : options.generation;
  if (!deckOpenIsCurrent(generation)) return false;
  var scope = slidesScope();
  slidesOpenState.deckId = id;
  slidesOpenState.viewDeckId = id;
  slidesOpenState.railDeckId = id;
  slidesOpenState.pendingId = id;
  pointDeckAt(id);
  bindDeckTitle(id, deckDisplayName(presentation, options.fallbackFile), scope);
  if (window.SlidesAnimationPersistence && presentation) {
    if (options.reset) window.SlidesAnimationPersistence.resetDeck();
    else if (typeof window.SlidesAnimationPersistence.hydrate === 'function') {
      window.SlidesAnimationPersistence.hydrate(presentation);
    }
  }
  openedDeckStatus(options.status || 'Opened deck', scope);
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
  var headingName = heading && heading.textContent ? heading.textContent.trim() : '';
  var currentTitle = titleEl && typeof titleEl.value === 'string' ? titleEl.value.trim() : '';
  var firstView = slidesOpenState.viewDeckId !== adopted;
  if (headingName && (firstView || !currentTitle || currentTitle === 'Untitled Presentation')) {
    bindDeckTitle(adopted, headingName, scope);
  }
  slidesOpenState.viewDeckId = adopted;
  pointDeckAt(adopted);
  if (slidesOpenState.railDeckId !== adopted) requestDeckThumbnails(adopted);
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
    var error = new Error((body && (body.error || body.message)) ||
      (response.status === 404 ? 'Deck not found' : 'HTTP ' + response.status));
    error.status = response.status;
    error.retryable = !!(body && body.retryable) || response.status >= 500;
    return Promise.reject(error);
  });
}

function renderedDeckView(scope) {
  return scope.querySelector('#slides-content .sl-view') ||
    scope.querySelector('.sl-view[data-presentation-id]');
}

function loadDeckById(id) {
  if (!id || id === 'current' || id === 'new') return;
  var generation = beginDeckOpen();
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
      applyOpenedDeck(presentation, id, { status: 'Opened deck', generation: generation });
    })
    .catch(function (err) {
      if (!deckOpenIsCurrent(generation)) return;
      var retryable = !!(err && err.retryable);
      var msg = retryable
        ? (window.gbT ? window.gbT('slides-deck-read-retry', 'Could not read the presentation. Your current deck was not changed — try again.')
          : 'Could not read the presentation. Your current deck was not changed — try again.')
        : (err && err.message ? err.message : 'Deck not found');
      openedDeckRetry(msg, function () { loadDeckById(id); }, scope);
      // #3734 — keep the deck the user is editing on screen. Only a first open
      // with nothing rendered may show the error fragment.
      if (renderedDeckView(scope)) return;
      var titleEl = scope.querySelector('#presTitle');
      if (titleEl) titleEl.value = 'Deck not found';
      if (window.htmx) {
        requestDeckView(id, generation);
        requestDeckThumbnails(id, generation);
      }
    });
}

function loadNewBlankDeck() {
  var id = (window.crypto && typeof window.crypto.randomUUID === "function")
    ? window.crypto.randomUUID()
    : "deck-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  var generation = beginDeckOpen();
  slidesOpenState.deckId = id;
  slidesOpenState.viewDeckId = id;
  slidesOpenState.railDeckId = id;
  // A blank deck is not an explicit file open: leave pendingId empty so a
  // later Files selection can adopt its own verified view.
  slidesOpenState.pendingId = '';
  pointDeckAt(id);
  if (window.SlidesAnimationPersistence) window.SlidesAnimationPersistence.resetDeck();
  requestDeckView(id, generation, '&new=1');
  requestDeckThumbnails(id, generation, '&new=1');
}

function loadDrivePresentationIntoApp(linkParams) {
  var params = new URLSearchParams(window.location.search);
  var gp = linkParams || window.__gbAppParams__ || {};
  var file = params.get('file') || gp.file;
  var bucket = params.get('bucket') || gp.bucket;
  var fileIsPath = isDriveOfficePath(file);
  var deckRef = deckRefFromParams(params, gp) || (fileIsPath ? '' : file || '');
  if (deckRef && !fileIsPath) {
    loadDeckById(deckRef);
    return;
  }
  if (!file) return;

  var generation = beginDeckOpen();
  var scope = document.querySelector('[id^="window-body-slides"]') || document;
  openedDeckStatus('Opening from Drive…', scope);

  fetch('/api/files/download-inline', {
    method: 'POST',
    headers: Object.assign(
      { 'Content-Type': 'application/json' },
      (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders) ? window.GBSidebarConvos.authHeaders() : {}
    ),
    body: JSON.stringify({ bucket: bucket || '', path: file, scope: 'bot' })
  })
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      return r.blob();
    })
    .then(function (blob) {
      var form = new FormData();
      form.append('file', blob, file.split('/').pop() || 'import.pptx');
      form.append('bucket', bucket || '');
      form.append('path', file);
      return fetch('/api/slides/import', { method: 'POST', body: form });
    })
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      return r.json();
    })
    .then(function (presentation) {
      if (!deckOpenIsCurrent(generation)) return;
      var id = presentation && presentation.id;
      if (!id) throw new Error('import returned no id');
      applyOpenedDeck(presentation, id, {
        fallbackFile: file,
        status: 'Opened from Drive',
        generation: generation
      });
    })
    .catch(function (err) {
      if (!deckOpenIsCurrent(generation)) return;
      // #3734 — an import/read failure must not replace the deck being edited.
      // Nothing below this point changes __SLIDES_PRESENTATION_ID or the
      // rendered view; the status line offers the retry.
      var retryable = !!(err && err.retryable);
      var message = retryable
        ? (window.gbT ? window.gbT('slides-deck-open-from-drive-retry', 'Could not open the file from Drive. Your current deck was not changed — try again.')
          : 'Could not open the file from Drive. Your current deck was not changed — try again.')
        : 'Failed to open from Drive: ' + (err && err.message ? err.message : 'unknown error');
      openedDeckRetry(message, function () { loadDrivePresentationIntoApp(linkParams); }, scope);
    });
}

window.gbSlidesOpenDeck = function (id) { loadDeckById(id); };
window.gbSlidesOpenDeckById = loadDeckById;
window.gbSlidesOpenFromDrive = loadDrivePresentationIntoApp;
window.gbSlidesSyncOpenedView = syncOpenedDeckView;
window.gbSlidesRailOpened = noteOpenedRail;
window.gbSlidesRequestThumbnails = requestDeckThumbnails;

function slidesInit() {
  injectCanvasStyles();
  initSidebar();
  initAuth();
  bindDeckCardOpener();
  window.SlidesCanvas = SlideCanvas;
  if (window.SlidesPresenter && window.SlidesPresenter.refreshPresenterStatus) {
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
  } else {
    loadNewBlankDeck();
  }
  initCollab();
  // #3270 — the deck title posts to /api/slides/save through htmx; show the
  // write target and fidelity it returns instead of dropping the response.
  if (!window.__gbSlidesSaveNoticeBound) {
    window.__gbSlidesSaveNoticeBound = true;
    document.addEventListener('htmx:afterRequest', function (event) {
      var detail = event.detail || {};
      var elt = detail.elt;
      if (!elt || elt.id !== 'presTitle') return;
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
