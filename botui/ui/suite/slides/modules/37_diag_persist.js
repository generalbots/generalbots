"use strict";
/*
 * #4850 — diagram persistence through the existing Slides save API/model.
 *
 * Graph edits stay in the deck-owned `slide.diagrams` structure. Each mutation
 * sends one atomic `diagram_updates` batch to `/api/slides/save`; the server
 * validates the whole graph before writing and reload restores the same nodes
 * and connectors. A failed save keeps the local edits and reports the error
 * instead of claiming success.
 */
(function () {
  "use strict";

  var GB = window.GBSlidesDiagrams;
  if (!GB || GB.__persistBound) return;
  GB.__persistBound = true;

  var queue = Promise.resolve();

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === key) text = fallback || key;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
        text = String(text).split("{ $" + name + " }").join(String(params[name]));
      });
    }
    return text;
  }

  function writeHeaders() {
    var headers = { "Content-Type": "application/json" };
    try {
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        headers = window.GBSecurity.buildAuthHeaders(headers);
      }
      if (typeof window.slidesCsrfHeaders === "function") {
        headers = window.slidesCsrfHeaders(headers);
      } else if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
      }
    } catch (error) { /* cookie fallback is already in headers */ }
    return headers;
  }

  function bodyFrom(response) {
    if (!response || typeof response.json !== "function") return Promise.resolve({});
    return response.json().catch(function () { return {}; });
  }

  function failure(message, code, status) {
    var error = new Error(message || t("slides-diagrams-save-failed-reason", "try again"));
    if (code) error.code = code;
    if (status) error.status = status;
    return error;
  }

  function updateBadges() {
    if (typeof document === "undefined" || typeof document.querySelectorAll !== "function") return;
    var text = GB.saveStatusText();
    var note = t("slides-diagrams-export-note",
      "Exports as editable shapes and attached connectors (not SmartArt).");
    var nodes = document.querySelectorAll("[data-diag-save-badge], .sl-diag-local-badge");
    Array.prototype.forEach.call(nodes, function (node) {
      if (!node || !node.textContent) return;
      node.textContent = text;
      node.setAttribute("title", note);
      node.setAttribute("data-diag-export-note", note);
    });
  }

  function announceState(state, error) {
    GB.saveState = state;
    GB.lastError = error || null;
    updateBadges();
    if (state === "saving") GB.emit("saving");
    else if (state === "failed") GB.emit("save-error", error);
    else if (state === "saved") GB.emit("saved");
  }

  function isLocalDeck() {
    try {
      if (typeof window.gbSlidesDeckIsLocal === "function" && window.gbSlidesDeckIsLocal()) {
        return true;
      }
    } catch (error) { /* fall through to metadata */ }
    var meta = typeof window.gbSlidesDeckMeta === "function" ? window.gbSlidesDeckMeta() : null;
    return !!(meta && meta.persisted === false);
  }

  function ensurePersisted() {
    if (!isLocalDeck()) return Promise.resolve();
    var ensure = window.GBSlidesClose && typeof window.GBSlidesClose.ensurePersisted === "function"
      ? window.GBSlidesClose.ensurePersisted
      : (typeof window.gbSlidesEnsurePersisted === "function" ? window.gbSlidesEnsurePersisted : null);
    if (typeof ensure !== "function") {
      return Promise.reject(failure(t("slides-diagrams-save-failed-reason", "try again"),
        "slides_save_required"));
    }
    return Promise.resolve(ensure({ purpose: "diagram" })).then(function (result) {
      if (!result || !result.ok) {
        var reason = (result && result.reason) || "slides_save_required";
        throw failure((result && result.message) ||
          t("slides-diagrams-save-failed-reason", "try again"), reason);
      }
    });
  }

  function postDiagramUpdates(updates) {
    var id = GB.deckId();
    if (!id || id === "current" || id === "new") {
      return Promise.reject(failure(t("slides-diagrams-save-failed-reason", "try again"),
        "slides_export_unsaved"));
    }
    if (typeof fetch !== "function") {
      return Promise.reject(failure(t("slides-diagrams-save-offline",
        "You appear to be offline. The diagram is kept here — reconnect and try again."),
      "offline"));
    }
    return fetch("/api/slides/save", {
      method: "POST",
      credentials: "same-origin",
      headers: writeHeaders(),
      body: JSON.stringify({ id: id, diagram_updates: updates })
    }).then(function (response) {
      if (!response || !response.ok) {
        return bodyFrom(response).then(function (body) {
          var code = (body && body.code) || "save-failed";
          var message = (body && (body.message || body.error)) ||
            t("slides-diagrams-save-failed-reason", "try again");
          throw failure(message, code, response && response.status);
        });
      }
      return bodyFrom(response).then(function (body) {
        if (!body || body.success !== true) {
          throw failure((body && (body.message || body.error)) ||
            t("slides-diagrams-save-failed-reason", "try again"),
          (body && body.code) || "save-refused");
        }
        if (body.fidelity === "not_written" || body.reason === "text_patch_failed") {
          throw failure(body.message || t("slides-diagrams-save-failed-reason", "try again"),
            body.reason || "not_written");
        }
        if (window.GBSlidesClose && typeof window.GBSlidesClose.rememberRevision === "function") {
          window.GBSlidesClose.rememberRevision(body);
        }
        return body;
      });
    }, function (error) {
      throw failure(error && error.message ? error.message :
        t("slides-diagrams-save-offline",
          "You appear to be offline. The diagram is kept here — reconnect and try again."),
      "offline");
    });
  }

  GB.requestServerSave = function () {
    var updates = GB.dirtyUpdates();
    if (!updates.length) return Promise.resolve({ ok: true, skipped: true });
    var invalid = null;
    updates.forEach(function (update) {
      (update.diagrams || []).forEach(function (diagram) {
        if (invalid) return;
        var check = GB.validate(diagram);
        if (!check.ok) invalid = check;
      });
    });
    if (invalid) {
      announceState("failed", invalid);
      return Promise.resolve({ ok: false, code: invalid.code, message: invalid.message });
    }
    var snapshotKeys = updates.map(function (update) { return String(update.slide_index); });
    snapshotKeys.forEach(function (key) { delete GB._dirtySlides[key]; });
    announceState("saving");
    var task = queue.then(function () {
      return ensurePersisted();
    }).then(function () {
      return postDiagramUpdates(updates);
    }).then(function (body) {
      if (Object.keys(GB._dirtySlides).length) announceState("saving");
      else announceState("saved");
      GB.emit("server-saved", { response: body, updates: updates });
      return { ok: true, response: body };
    }, function (error) {
      snapshotKeys.forEach(function (key) { GB._dirtySlides[key] = true; });
      var code = (error && error.code) || "save-failed";
      var message = (error && error.message) ||
        t("slides-diagrams-save-failed-reason", "try again");
      var detail = { code: code, message: message, status: error && error.status };
      announceState("failed", detail);
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(t("slides-diagrams-title", "Diagram editor"),
          t("slides-diagrams-save-failed",
            "Diagram not saved — your changes are still here. { $reason }",
            { reason: message }), "error");
      }
      return { ok: false, code: code, message: message };
    });
    queue = task.then(function () { return undefined; }, function () { return undefined; });
    return task;
  };

  GB.flushSave = function () { return queue; };
  GB.whenSaved = function () { return queue; };
  GB.retrySave = function () { return GB.requestServerSave(); };

  function refreshCanvas() {
    if (window.GBSlidesDiagramsCanvas && typeof window.GBSlidesDiagramsCanvas.refresh === "function") {
      window.GBSlidesDiagramsCanvas.refresh();
    }
  }

  function hydrateFromPresentation(presentation, id) {
    if (!presentation || !Array.isArray(presentation.slides)) return false;
    if (id && GB.deckId() !== id && window.__SLIDES_PRESENTATION_ID !== id) return false;
    var changed = GB.hydratePresentation(presentation);
    if (changed) {
      refreshCanvas();
      if (typeof window.setTimeout === "function") {
        window.setTimeout(refreshCanvas, 0);
      }
    }
    return changed;
  }

  function wrapApplyOpenedDeck() {
    if (typeof window.applyOpenedDeck !== "function" || window.applyOpenedDeck.__diagWrapped) return;
    var original = window.applyOpenedDeck;
    var wrapped = function (presentation, id, options) {
      var result = original.apply(this, arguments);
      if (result !== false) hydrateFromPresentation(presentation, id);
      return result;
    };
    wrapped.__diagWrapped = true;
    window.applyOpenedDeck = wrapped;
  }

  function wrapCapturePayload() {
    if (typeof window.gbSlidesCaptureDeckPayload !== "function" ||
        window.gbSlidesCaptureDeckPayload.__diagWrapped) return;
    var original = window.gbSlidesCaptureDeckPayload;
    var wrapped = function (id, titleText) {
      var payload = original.apply(this, arguments);
      if (payload && Array.isArray(payload.slides)) {
        payload.slides.forEach(function (slide, index) {
          var list = GB.list(index);
          slide.diagrams = list.map(function (diagram) {
            return GB.toServer(diagram, index);
          }).filter(function (diagram) { return !!diagram; });
        });
      }
      return payload;
    };
    wrapped.__diagWrapped = true;
    window.gbSlidesCaptureDeckPayload = wrapped;
  }

  function wrapNewDeck() {
    if (typeof window.gbSlidesNewDeck !== "function" || window.gbSlidesNewDeck.__diagWrapped) return;
    var original = window.gbSlidesNewDeck;
    var wrapped = function () {
      var result = original.apply(this, arguments);
      GB.hydratePresentation({ slides: [] });
      refreshCanvas();
      updateBadges();
      return result;
    };
    wrapped.__diagWrapped = true;
    window.gbSlidesNewDeck = wrapped;
  }

  function wrapDialogOpen() {
    var dialog = window.GBSlidesDiagramsDialog;
    if (!dialog || typeof dialog.open !== "function" || dialog.open.__diagWrapped) return;
    var original = dialog.open;
    var wrapped = function () {
      var result = original.apply(this, arguments);
      updateBadges();
      return result;
    };
    wrapped.__diagWrapped = true;
    dialog.open = wrapped;
  }

  function bindEvents() {
    GB.on("saving", updateBadges);
    GB.on("saved", updateBadges);
    GB.on("save-error", updateBadges);
    GB.on("error", function (error) {
      if (!error) return;
      if (window.GBToasts && typeof window.GBToasts.show === "function") {
        window.GBToasts.show(t("slides-diagrams-title", "Diagram editor"),
          error.message || t("slides-diagrams-error-invalid",
            "Diagram not saved: invalid node bounds, port or diagram version."), "error");
      }
    });
    if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
      document.addEventListener("gb:slides-deck-open", function () {
        if (window.__SLIDES_PRESENTATION__) {
          hydrateFromPresentation(window.__SLIDES_PRESENTATION__,
            window.__SLIDES_PRESENTATION__.id || window.__SLIDES_PRESENTATION_ID);
        } else {
          GB.hydratePresentation({ slides: [] });
          refreshCanvas();
          updateBadges();
        }
      });
      document.addEventListener("htmx:afterSwap", function () {
        refreshCanvas();
        updateBadges();
      });
    }
  }

  function init() {
    wrapApplyOpenedDeck();
    wrapCapturePayload();
    wrapNewDeck();
    wrapDialogOpen();
    updateBadges();
  }

  bindEvents();
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
  window.addEventListener("load", function () {
    wrapApplyOpenedDeck();
    wrapCapturePayload();
    wrapNewDeck();
    wrapDialogOpen();
  });
})();
