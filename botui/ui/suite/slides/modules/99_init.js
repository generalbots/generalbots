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

function pointDeckAt(id) {
  if (!id || id === 'current' || id === 'new') {
    id = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || id;
  }
  window.__SLIDES_PRESENTATION_ID = id;
  if (window.gbSlidesRebindCollab) window.gbSlidesRebindCollab();
  var titleEl = slidesScope().querySelector('#presTitle');
  if (titleEl) {
    titleEl.setAttribute('hx-vals', JSON.stringify({ id: id, action: 'rename' }));
    if (window.htmx) htmx.process(titleEl);
  }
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
  var scope = slidesScope();
  var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
    ? window.GBSidebarConvos.authHeaders()
    : {};
  var setStatus = function (text) {
    var el = scope.querySelector('#saveStatus') || scope.querySelector('#slides-tools-status');
    if (el) el.textContent = text;
  };
  // A first open may point at the deck before the read: there is nothing to
  // preserve. A re-open only retargets after the deck was read (#3734).
  var hasRenderedDeck = !!renderedDeckView(scope);
  if (!hasRenderedDeck) pointDeckAt(id);
  setStatus('Opening deck…');
  fetch('/api/slides/' + encodeURIComponent(id), { headers: headers })
    .then(function (r) {
      if (!r.ok) return deckReadFailure(r);
      return r.json();
    })
    .then(function (presentation) {
      // #3734 — a re-open points at the new deck only after it was read, so a
      // failed re-open never retargets saves away from the edited deck.
      if (hasRenderedDeck) pointDeckAt(id);
      var titleEl = scope.querySelector('#presTitle');
      if (titleEl && presentation && presentation.name) titleEl.value = presentation.name;
      if (window.SlidesAnimationPersistence) window.SlidesAnimationPersistence.hydrate(presentation);
      setStatus('Opened deck');
      if (window.htmx) {
        htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' + encodeURIComponent(id),
          { target: '#slides-content', swap: 'innerHTML' });
        htmx.ajax('GET', '/suite/slides/fragments/slide-thumbnails?id=' + encodeURIComponent(id),
          { target: '#sidebar-thumbs', swap: 'innerHTML' });
      }
    })
    .catch(function (err) {
      var retryable = !!(err && err.retryable);
      var msg = retryable
        ? (window.gbT ? window.gbT('slides-deck-read-retry', 'Could not read the presentation. Your current deck was not changed — try again.')
          : 'Could not read the presentation. Your current deck was not changed — try again.')
        : (err && err.message ? err.message : 'Deck not found');
      setStatus(msg);
      // #3734 — keep the deck the user is editing on screen. Only a first open
      // with nothing rendered may show the error fragment.
      if (renderedDeckView(scope)) return;
      var titleEl = scope.querySelector('#presTitle');
      if (titleEl) titleEl.value = 'Deck not found';
      if (window.htmx) {
        htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' + encodeURIComponent(id),
          { target: '#slides-content', swap: 'innerHTML' });
        htmx.ajax('GET', '/suite/slides/fragments/slide-thumbnails?id=' + encodeURIComponent(id),
          { target: '#sidebar-thumbs', swap: 'innerHTML' });
      }
    });
}

function loadNewBlankDeck() {
  var id = (window.crypto && typeof window.crypto.randomUUID === "function")
    ? window.crypto.randomUUID()
    : "deck-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  pointDeckAt(id);
  if (window.SlidesAnimationPersistence) window.SlidesAnimationPersistence.resetDeck();
  if (!window.htmx) return;
  var qs = 'id=' + encodeURIComponent(id) + '&new=1';
  htmx.ajax('GET', '/suite/slides/fragments/presentation-view?' + qs,
    { target: '#slides-content', swap: 'innerHTML' });
  htmx.ajax('GET', '/suite/slides/fragments/slide-thumbnails?' + qs,
    { target: '#sidebar-thumbs', swap: 'innerHTML' });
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

  var scope = document.querySelector('[id^="window-body-slides"]') || document;
  var setStatus = function (text) {
    var el = scope.querySelector('#saveStatus') || scope.querySelector('#slides-tools-status');
    if (el) el.textContent = text;
  };
  setStatus('Opening from Drive…');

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
      var id = presentation && presentation.id;
      if (!id) throw new Error('import returned no id');
      pointDeckAt(id);
      if (window.SlidesAnimationPersistence) window.SlidesAnimationPersistence.hydrate(presentation);
      var titleEl = scope.querySelector('#presTitle');
      if (titleEl) {
        titleEl.value = presentation.name || file.split('/').pop();
        titleEl.setAttribute('hx-vals', JSON.stringify({ id: id, action: 'rename' }));
        if (window.htmx) htmx.process(titleEl);
      }
      if (window.htmx) {
        htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' + encodeURIComponent(id),
          { target: '#slides-content', swap: 'innerHTML' });
        htmx.ajax('GET', '/suite/slides/fragments/slide-thumbnails?id=' + encodeURIComponent(id),
          { target: '#sidebar-thumbs', swap: 'innerHTML' });
      }
      setStatus('Opened from Drive');
    })
    .catch(function (err) {
      // #3734 — an import/read failure must not replace the deck being edited.
      // Nothing below this point changes __SLIDES_PRESENTATION_ID or the
      // rendered view; the status line offers the retry.
      var retryable = !!(err && err.retryable);
      var message = retryable
        ? (window.gbT ? window.gbT('slides-deck-open-from-drive-retry', 'Could not open the file from Drive. Your current deck was not changed — try again.')
          : 'Could not open the file from Drive. Your current deck was not changed — try again.')
        : 'Failed to open from Drive: ' + (err && err.message ? err.message : 'unknown error');
      setStatus(message);
    });
}

function slidesInit() {
  injectCanvasStyles();
  initSidebar();
  initAuth();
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
