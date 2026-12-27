"use strict";

/// #3774 — every open owns a generation. Canvas and filmstrip requests carry
/// the generation that issued them; a response from an older open is dropped
/// before htmx swaps it, so it can neither become the active deck nor retarget
/// the title, save target or collaboration binding.
var slidesOpenState = window.__gbSlidesOpenState || (window.__gbSlidesOpenState = {
  generation: 0,
  deckId: '',
  viewDeckId: '',
  railDeckId: '',
  // Set only while an explicit open is in flight.
  pendingId: '',
  ownerScope: null,
  ownerWindow: null
});
slidesOpenState.openWaiters = slidesOpenState.openWaiters || [];

function waitForDeckOpen(generation, id) {
  return new Promise(function (resolve) {
    slidesOpenState.openWaiters.push({ generation: generation, id: id, resolve: resolve });
  });
}

function resolveDeckOpenWaiters(generation, id, result) {
  var pending = [];
  var matched = [];
  slidesOpenState.openWaiters.forEach(function (waiter) {
    var sameGeneration = generation === null || generation === undefined ||
      waiter.generation === generation;
    var sameId = !id || !waiter.id || waiter.id === id;
    if (sameGeneration && sameId) matched.push(waiter);
    else pending.push(waiter);
  });
  slidesOpenState.openWaiters = pending;
  matched.forEach(function (waiter) {
    try {
      waiter.resolve(Object.assign({ generation: waiter.generation, id: waiter.id }, result || {}));
    } catch (_) { /* waiter already settled */ }
  });
}

function beginDeckOpen() {
  resolveDeckOpenWaiters(null, null, { ok: false, superseded: true });
  slidesOpenState.generation += 1;
  slidesOpenState.pendingId = '';
  var scope = slidesScope();
  slidesOpenState.ownerScope = scope;
  slidesOpenState.ownerWindow =
    (scope && scope.ownerDocument && scope.ownerDocument.defaultView) || window;
  return slidesOpenState.generation;
}

function deckOpenIsCurrent(generation) {
  if (generation !== slidesOpenState.generation) return false;
  var scope = slidesOpenState.ownerScope;
  if (scope && scope.isConnected === false) return false;
  var owner = slidesOpenState.ownerWindow;
  if (owner && owner.closed) return false;
  return true;
}

function deckOpenHeaders(generation) {
  var token = generation === undefined ? slidesOpenState.generation : generation;
  var headers = {};
  headers["X-GB-Slides-Open"] = String(token);
  return headers;
}

// htmx.ajax() without an explicit source serializes every call on
// document.body with queue:last. A rapid A -> B -> C open then lets C's
// thumbnail replace C's queued view, so the canvas never asks for C. Each
// request owns the element it will swap into: the view queue and the filmstrip
// queue are independent, and neither can supersede the other.
function requestDeckThumbnails(id, generation, extraQuery) {
  slidesOpenState.railDeckId = id;
  if (!window.htmx) return;
  htmx.ajax('GET', '/suite/slides/fragments/slide-thumbnails?id=' +
    encodeURIComponent(id) + (extraQuery || ''), {
    source: '#sidebar-thumbs',
    target: '#sidebar-thumbs',
    swap: 'innerHTML',
    headers: deckOpenHeaders(generation)
  });
}

function requestDeckView(id, generation, extraQuery) {
  if (!window.htmx) return;
  htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' +
    encodeURIComponent(id) + (extraQuery || ''), {
    source: '#slides-content',
    target: '#slides-content',
    swap: 'innerHTML',
    headers: deckOpenHeaders(generation)
  });
}

/// The generation stamped on the element htmx swapped into #slides-content.
/// Null means the fragment did not come from a tracked request.
function slidesSwapGeneration(view) {
  var host = view && view.closest ? view.closest('#slides-content') : null;
  var raw = host && host.dataset ? host.dataset.gbSlidesOpenGeneration : '';
  if (raw === undefined || raw === null || raw === '') return null;
  var token = parseInt(raw, 10);
  return isNaN(token) ? null : token;
}

document.addEventListener("htmx:configRequest", function (event) {
  var detail = event.detail || {};
  var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || '';
  if (path.indexOf('/suite/slides/fragments/presentation-view') === -1 &&
      path.indexOf('/suite/slides/fragments/slide-thumbnails') === -1 &&
      path.indexOf('/suite/slides/fragments/view') === -1) {
    return;
  }
  var headers = detail.headers || {};
  var declared = headers["X-GB-Slides-Open"];
  if (declared !== undefined && declared !== '') {
    detail.gbSlidesOpenGeneration = parseInt(declared, 10);
    return;
  }
  // The metadata-card fallback is an explicit user selection. Tag it with a
  // fresh generation; arbitrary incoming fragments never reach this path.
  if (path.indexOf('/suite/slides/fragments/view') !== -1) {
    var generation = beginDeckOpen();
    detail.headers = headers;
    headers["X-GB-Slides-Open"] = String(generation);
    detail.gbSlidesOpenGeneration = generation;
  }
});

document.addEventListener("htmx:beforeSwap", function (event) {
  var detail = event.detail || {};
  var config = detail.requestConfig || {};
  var target = detail.target;
  var token = config.gbSlidesOpenGeneration;
  if (token === undefined || token === null || token === '') {
    if (target && target.dataset) delete target.dataset.gbSlidesOpenGeneration;
    return;
  }
  token = Number(token);
  if (target && target.dataset) {
    target.dataset.gbSlidesOpenGeneration = String(token);
  }
  if (!deckOpenIsCurrent(token)) detail.shouldSwap = false;
});
