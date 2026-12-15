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
      // #4140 — the last save did not name a durable object (local-only deck).
      notPersisted: false,
      lastSaveBody: null,
      quiesce: Promise.resolve(),
      titleDirty: false,
      fetchTracked: false,
      htmxTracked: false,
      htmxWaiters: [],
      root: null,
      title: null
    };
  }
  if (typeof state.notPersisted !== "boolean") state.notPersisted = false;
  if (state.lastSaveBody === undefined) state.lastSaveBody = null;
  state.elementWrites = state.elementWrites || new Map();
  state.structureRevision = state.structureRevision || 0;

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

  function requestUrl(input) {
    return typeof input === "string" ? input : (input && input.url) || "";
  }

  function isSaveRequest(url) {
    return /\/api\/slides\/save(?:[/?]|$)/.test(String(url || ""));
  }

  function statusRegion() {
    var app = root();
    if (!app || typeof app.querySelector !== "function") return null;
    return app.querySelector("#saveStatus") || app.querySelector("#slides-tools-status");
  }

  /* #4140 — a save is durable only when the server names the object it wrote.
   * A `success: true` model-only receipt without a target used to be rendered
   * as "Saved" while the deck stayed local; it is a refusal here. `not_written`
   * still means the deck model was stored (the Drive copy failed), so it is
   * durable for closing and the shared notice carries the degraded warning. */
  function isDurableSave(body) {
    if (!body || body.success === false || body.ok === false) return false;
    if (body.durable === true || body.server_id || body.serverId) return true;
    if (body.fidelity === "not_written") return true;
    var target = body.target || body.save_target;
    if (target && (target.path || target.bucket)) return true;
    var writeBack = body.write_back;
    return !!(writeBack && writeBack.state === "ok" && (writeBack.path || writeBack.bucket));
  }

  function bodyFromXhr(xhr) {
    try {
      return xhr && xhr.responseText ? JSON.parse(xhr.responseText) : null;
    } catch {
      return null;
    }
  }

  function clearSaveStatus() {
    var host = statusRegion();
    if (!host) return;
    host.textContent = "";
    host.hidden = true;
  }

  // #4140 — a refused/non-durable save is never a green receipt and never a
  // silent close: the status names the failure and keeps a retry action.
  function markNotPersisted() {
    state.notPersisted = true;
    var host = statusRegion();
    if (!host) return;
    host.textContent = t(
      "slides-save-not-persisted",
      "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
    );
    host.hidden = false;
    var button = doc.createElement("button");
    button.type = "button";
    button.className = "save-status-retry";
    button.textContent = t("slides-present-notes-retry", "Try again");
    // 44 px touch target without changing the shared status style.
    button.style.minHeight = "44px";
    button.style.minWidth = "44px";
    button.addEventListener("click", function () { retrySave(); });
    host.appendChild(button);
  }

  function retrySave() {
    state.notPersisted = false;
    state.titleDirty = true;
    return flush(true).then(function () {
      if (!hasUnsaved()) {
        clearSaveStatus();
        if (window.GBOfficeSaveNotice && state.lastSaveBody) {
          window.GBOfficeSaveNotice.show(state.lastSaveBody, { app: "slides", dedupe: true });
        }
        return true;
      }
      return false;
    }, function () { return false; });
  }

  function isDeckWrite(input, init) {
    if (!input) return false;
    var url = requestUrl(input);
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

  function elementKey(url, init) {
    if (!/\/api\/slides\/element\/update(?:[/?]|$)/.test(url) || !init) return "";
    try {
      var body = JSON.parse(init.body);
      if (!body.presentation_id || !body.element_id || body.presentation_id === "current") return "";
      if (body.element_type || (body.action && body.action !== "set_animations")) return "";
      return JSON.stringify([body.presentation_id, body.element_id, body.action || "",
        Object.keys(body.style || {}).sort(), Object.hasOwn(body, "text")]);
    } catch (error) {
      return "";
    }
  }

  function track(promise, url, init, ownsFailure) {
    state.pending += 1;
    var saveRequest = isSaveRequest(url);
    var key = elementKey(url, init);
    var edit = { url: url, init: init, deck: deckId(), revision: state.structureRevision, failed: false };
    if (key) state.elementWrites.set(key, edit);
    function finish(saved) {
      state.pending -= 1;
      if (saved && /\/slide\/(add|delete|duplicate|reorder)(?:[/?]|$)/.test(url)) {
        state.structureRevision += 1;
      }
      if (saveRequest || ownsFailure) return;
      if (!key) {
        if (!saved) fail();
      } else if (state.elementWrites.get(key) === edit) {
        if (saved) state.elementWrites.delete(key);
        else edit.failed = true;
      }
    }
    var tracked = promise.then(async function (response) {
      var saved = !!response && response.ok !== false;
      if (!saveRequest && saved && response.headers && response.clone &&
          /application\/json/i.test(response.headers.get("content-type") || "")) {
        try {
          var body = await response.clone().json();
          saved = !(body && (body.success === false || body.ok === false));
        } catch (error) {
          saved = false;
        }
      }
      finish(saved);
      return response;
    }, function (error) {
      finish(false);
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
    window.fetch = function (input, init, ownsFailure) {
      var promise;
      try {
        promise = nativeFetch.call(window, input, init);
      } catch (error) {
        promise = Promise.reject(error);
      }
      return isDeckWrite(input, init) ? track(promise, requestUrl(input), init, ownsFailure) : promise;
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
    doc.addEventListener("htmx:beforeSend", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      // htmx already owns the title write; do not duplicate it on close.
      if (isSaveRequest(htmxPath(detail))) state.titleDirty = false;
      state.pending += 1;
      var resolve;
      var done = new Promise(function (fulfil) { resolve = fulfil; });
      state.htmxWaiters.push({ xhr: detail.xhr, resolve: resolve });
      state.quiesce = state.quiesce.then(function () { return done; });
    });
    doc.addEventListener("htmx:afterRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isDeckWrite(htmxPath(detail), { method: htmxMethod(detail) })) return;
      var path = htmxPath(detail);
      var saveRequest = isSaveRequest(path);
      var index = state.htmxWaiters.findIndex(function (waiter) { return waiter.xhr === detail.xhr; });
      if (index === -1) return;
      var waiter = state.htmxWaiters.splice(index, 1)[0];
      state.pending -= 1;
      if (saveRequest) {
        var body = detail.successful === false ? null : bodyFromXhr(detail.xhr);
        if (detail.successful === false || !isDurableSave(body)) {
          // #4140 — a 4xx/5xx or a success receipt without an object identity
          // is "not saved": keep the title dirty and offer a retry.
          state.titleDirty = true;
          markNotPersisted();
        } else {
          state.lastSaveBody = body;
          state.notPersisted = false;
          clearSaveStatus();
        }
      } else if (detail.successful === false) {
        fail();
      } else if (/\/slide\/(add|delete|duplicate|reorder)(?:[/?]|$)/.test(path)) {
        state.structureRevision += 1;
      }
      waiter.resolve();
    });
  }

  function saveTitle() {
    var input = titleInput();
    var id = deckId();
    if (!input || !id) {
      markNotPersisted();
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
      return response.json().catch(function () { return null; }).then(function (body) {
        if (!isDurableSave(body)) {
          var error = new Error("presentation not persisted");
          error.notPersisted = true;
          throw error;
        }
        state.lastSaveBody = body;
        state.notPersisted = false;
        return response;
      });
    }, function (error) {
      state.titleDirty = true;
      throw error;
    }).catch(function (error) {
      // #4140 — a refused rename/save keeps the deck open with an explicit
      // "not saved" status and a retry, never a silent close.
      state.titleDirty = true;
      markNotPersisted();
      throw error;
    });
  }

  async function flush(retry) {
    while (state.pending > 0) await state.quiesce;
    if (state.titleDirty) {
      try { await saveTitle(); } catch (error) { state.titleDirty = true; }
    }
    var animations = window.SlidesAnimationPersistence;
    var filmstrip = window.GBSlidesFilmstrip;
    if (animations && typeof animations.flush === "function") await animations.flush();
    if (filmstrip && typeof filmstrip.flush === "function") await filmstrip.flush();
    while (state.pending > 0) await state.quiesce;
    if (retry && state.failures === 0) {
      for (var edit of Array.from(state.elementWrites.values())) {
        if (edit.failed && edit.deck === deckId() && edit.revision === state.structureRevision) {
          await window.fetch(edit.url, edit.init).catch(function () {});
        }
      }
    }
  }

  async function reorder(id, order, headers, retryKeys) {
    if (retryKeys) {
      // A response can be lost after the server has already reordered the
      // deck. Resolve the desired stable IDs against its current positions.
      var current = await window.fetch("/api/slides/" + encodeURIComponent(id), { headers: headers });
      if (!current.ok) throw new Error("HTTP " + current.status);
      var deck = await current.json();
      var keys = (deck.slides || []).map(function (slide) { return slide.id; });
      order = retryKeys.map(function (key) { return key ? keys.indexOf(key) : -1; });
      if (keys.length !== order.length || order.includes(-1) || new Set(order).size !== keys.length) {
        throw new Error(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."));
      }
      if (order.every(function (index, position) { return index === position; })) {
        return { success: true };
      }
    }
    var write = await window.gbSlidesWrite("/api/slides/slide/reorder", {
      method: "POST",
      headers: headers,
      credentials: "same-origin",
      body: JSON.stringify({ presentation_id: id, slide_order: order })
    });
    if (!write.ok) throw new Error("HTTP " + write.status);
    return write.json();
  }

  function hasUnsaved() {
    return state.pending > 0 || state.failures > 0 || state.elementWrites.size > 0 ||
      state.titleDirty || state.notPersisted ||
      !!(window.GBSlidesFilmstrip && window.GBSlidesFilmstrip.hasUnsaved &&
        window.GBSlidesFilmstrip.hasUnsaved());
  }

  function bind() {
    var app = root();
    if (!app || app.__gbSlidesCloseBound) return;
    app.__gbSlidesCloseBound = true;
    app.gbHasUnsaved = hasUnsaved;
    app.gbBeforeClose = async function () {
      var save = async function (retry) {
        await flush(retry);
        return !hasUnsaved();
      };
      var modal = window.GBModal;
      if (!modal || typeof modal.saveAndClose !== "function") return save(false);
      return modal.saveAndClose(save, function () {
        var input = titleInput();
        var name = input && String(input.value || "").trim();
        var status = state.notPersisted
          ? t("slides-save-not-persisted", "Not saved — this presentation has no server copy yet. Your edits are kept; try again.")
          : t("confirm-discard-changes", "You have unsaved changes. Are you sure you want to discard them?");
        return {
          title: t("window-unsaved-close-title", "Close window?"),
          message: (name ? name + " — " : "") + status,
          confirmLabel: t("window-unsaved-close-accept", "Discard changes")
        };
      }, function () {
        state.failures = 0;
        state.elementWrites.clear();
        var filmstrip = window.GBSlidesFilmstrip;
        if (filmstrip && filmstrip.discardPending) filmstrip.discardPending();
        state.titleDirty = false;
        state.notPersisted = false;
      });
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
    reorder: reorder,
    retry: retrySave,
    pending: function () { return state.pending; },
    notPersisted: function () { return state.notPersisted; },
    hasUnsaved: hasUnsaved,
    markDirty: function () { state.titleDirty = true; }
  };
  // The filmstrip owns its retry state. The tracker still waits for its write.
  window.gbSlidesWrite = function (url, options) { return window.fetch(url, options, true); };

  installFetchTracker();
  installHtmxTracker();
  if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window);
