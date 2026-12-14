"use strict";

// #3672 — closing the Slides window used to drop a deck write that was still
// in flight. Track every deck mutation, flush the deferred ones (title and
// animation/order edits), then ask through GBModal before discarding anything
// the server did not accept. The desktop shell blocks native dialogs, so this
// path must never fall back to one.
(function (window) {
  var doc = window.document;
  if (!doc || typeof doc.querySelector !== "function") return;

  var state = window.__gbSlidesCloseState;
  if (!state) {
    state = window.__gbSlidesCloseState = {
      pending: 0,
      failures: 0,
      quiesce: Promise.resolve(),
      titleDirty: false,
      fetchTracked: false,
      htmxTracked: false,
      htmxWaiters: [],
      root: null,
      title: null
    };
  }

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function deckId() {
    if (typeof window.getSlidesPresentationId === "function") return window.getSlidesPresentationId();
    var id = window.__SLIDES_PRESENTATION_ID;
    return id && id !== "current" && id !== "new" ? id : "";
  }

  function root() {
    if (state.root && state.root.isConnected !== false) return state.root;
    state.root = doc.querySelector('[data-gb-app="slides"]');
    return state.root;
  }

  function titleInput() {
    var app = root();
    if (!app) return null;
    if (state.title && app.contains && app.contains(state.title)) return state.title;
    state.title = app.querySelector("#presTitle");
    return state.title;
  }

  function isDeckWrite(input, init) {
    if (!input) return false;
    var url = typeof input === "string" ? input : (input.url || "");
    if (!url || url.indexOf("/api/slides/") === -1) return false;
    var method = String((init && init.method) || (input && input.method) || "GET").toUpperCase();
    if (method === "GET" || method === "HEAD") return false;
    // Mutation routes only; reads, AI generation, exports and presentation
    // control do not change the deck and must not hold the window open.
    return /\/api\/slides\/(?:save|rename|delete|new|import|theme|transition|media|slide\/(?:add|delete|duplicate|reorder|notes)|element\/(?:add|update|delete))(?:[/?]|$)/.test(url);
  }

  function fail() {
    state.failures += 1;
  }

  function track(promise) {
    state.pending += 1;
    var tracked = promise.then(function (response) {
      state.pending -= 1;
      if (response && response.ok === false) fail();
      return response;
    }, function (error) {
      state.pending -= 1;
      fail();
      throw error;
    });
    state.quiesce = state.quiesce.then(function () {
      return tracked.then(function () {}, function () {});
    });
    return tracked;
  }

  function installFetchTracker() {
    if (state.fetchTracked || typeof window.fetch !== "function") return;
    state.fetchTracked = true;
    var nativeFetch = window.fetch;
    window.fetch = function (input, init) {
      var promise;
      try {
        promise = nativeFetch.apply(window, arguments);
      } catch (error) {
        return Promise.reject(error);
      }
      return isDeckWrite(input, init) ? track(promise) : promise;
    };
  }

  function htmxPath(detail) {
    return detail.path || (detail.pathInfo && detail.pathInfo.requestPath) ||
      (detail.elt && detail.elt.id === "presTitle" ? "/api/slides/save" : "");
  }

  function htmxMethod(detail) {
    if (detail.verb) return String(detail.verb).toUpperCase();
    var elt = detail.elt;
    if (elt && typeof elt.getAttribute === "function") {
      if (elt.getAttribute("hx-post")) return "POST";
      if (elt.getAttribute("hx-put")) return "PUT";
      if (elt.getAttribute("hx-patch")) return "PATCH";
      if (elt.getAttribute("hx-delete")) return "DELETE";
    }
    return "POST";
  }

  function installHtmxTracker() {
    if (state.htmxTracked || typeof doc.addEventListener !== "function") return;
    state.htmxTracked = true;
    doc.addEventListener("htmx:beforeRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      // htmx already owns the title write; do not duplicate it on close.
      if (htmxPath(detail) === "/api/slides/save") state.titleDirty = false;
      state.pending += 1;
      var resolve;
      var done = new Promise(function (fulfil) { resolve = fulfil; });
      state.htmxWaiters.push(resolve);
      state.quiesce = state.quiesce.then(function () { return done; });
    });
    doc.addEventListener("htmx:afterRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      state.pending = Math.max(0, state.pending - 1);
      if (detail.successful === false) {
        fail();
        if (htmxPath(detail) === "/api/slides/save") state.titleDirty = true;
      }
      var resolve = state.htmxWaiters.shift();
      if (resolve) resolve();
    });
  }

  function saveTitle() {
    var input = titleInput();
    var id = deckId();
    if (!input || !id) {
      state.titleDirty = false;
      return Promise.resolve();
    }
    state.titleDirty = false;
    var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
      ? window.GBSidebarConvos.authHeaders()
      : {};
    headers["Content-Type"] = "application/json";
    return window.fetch("/api/slides/save", {
      method: "POST",
      headers: headers,
      body: JSON.stringify({
        id: id,
        action: "rename",
        name: String(input.value || "").trim() || "Untitled Presentation"
      })
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response;
    }, function (error) {
      state.titleDirty = true;
      throw error;
    });
  }

  function flushAnimations() {
    var persistence = window.SlidesAnimationPersistence;
    if (!persistence) return;
    if (typeof persistence.flush === "function") {
      try {
        var pendingAnimation = persistence.flush();
        if (pendingAnimation && typeof pendingAnimation.catch === "function") pendingAnimation.catch(function () {});
      } catch {
        fail();
      }
      return;
    }
    if (typeof persistence.status === "function" && persistence.status() === "saving" &&
        typeof persistence.persistNow === "function") {
      persistence.persistNow();
    }
  }

  function flushFilmstrip() {
    var filmstrip = window.GBSlidesFilmstrip;
    if (!filmstrip || typeof filmstrip.flush !== "function") return;
    try {
      var pendingOrder = filmstrip.flush();
      if (pendingOrder && typeof pendingOrder.catch === "function") pendingOrder.catch(function () {});
    } catch {
      fail();
    }
  }

  async function flush() {
    if (state.titleDirty) {
      try {
        await saveTitle();
      } catch {
        state.titleDirty = true;
      }
    }
    flushAnimations();
    flushFilmstrip();
    // A write can start another write (format, then save), so re-read the
    // barrier after every settle instead of awaiting a single snapshot.
    while (state.pending > 0) await state.quiesce;
  }

  function confirmDiscard() {
    var modal = window.GBModal;
    if (!modal || typeof modal.confirm !== "function") return Promise.resolve(false);
    return new Promise(function (resolve) {
      var answered = false;
      function finish(value) {
        if (answered) return;
        answered = true;
        resolve(value === true);
      }
      var result = modal.confirm(
        t("confirm-discard-changes", "You have unsaved changes. Are you sure you want to discard them?"),
        {
          title: t("window-unsaved", "Unsaved changes"),
          destructive: true,
          confirmLabel: t("window-unsaved-close-accept", "Discard changes"),
          cancelLabel: t("close-all-cancel", "Keep open")
        },
        function () { finish(true); },
        function () { finish(false); }
      );
      // GBModal resolves the promise and also calls the callbacks; stubs may
      // provide only one of the two contracts.
      if (result && typeof result.then === "function") {
        result.then(finish, function () { finish(false); });
      }
    });
  }

  function bind() {
    var app = root();
    if (!app || app.__gbSlidesCloseBound) return;
    app.__gbSlidesCloseBound = true;
    app.gbBeforeClose = async function () {
      try {
        await flush();
      } catch {
        fail();
      }
      if (state.pending === 0 && state.failures === 0 && !state.titleDirty) return true;
      var discard = await confirmDiscard();
      if (!discard) return false;
      state.failures = 0;
      state.titleDirty = false;
      return true;
    };
    var input = titleInput();
    if (input && typeof input.addEventListener === "function" && !input.__gbSlidesCloseBound) {
      input.__gbSlidesCloseBound = true;
      input.addEventListener("input", function () { state.titleDirty = true; });
    }
    installFetchTracker();
    installHtmxTracker();
  }

  window.GBSlidesClose = {
    flush: flush,
    pending: function () { return state.pending; },
    hasUnsaved: function () { return state.failures > 0 || state.titleDirty || state.pending > 0; },
    markDirty: function () { state.titleDirty = true; }
  };
  // Existing deck writers can opt into the queue without changing their fetch
  // call sites; the wrapper above already tracks them.
  window.gbSlidesWrite = function (url, options) { return window.fetch(url, options); };

  installFetchTracker();
  installHtmxTracker();
  if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window);
