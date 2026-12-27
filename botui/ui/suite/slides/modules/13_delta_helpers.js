"use strict";

/* Low-level request, deck identity and messaging helpers for slides delta inserts. */
(function (window) {
  function t(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params);
      if (text === key) text = fallback;
    }
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function toast(message, kind) {
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(t("slides-title", "Slides"), message, kind);
    }
  }

  function clean(value) {
    return String(value == null ? "" : value)
      .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, " ")
      .trim();
  }

  function realDeck(id) {
    var value = id == null ? "" : String(id).trim();
    return value && value !== "current" && value !== "new" ? value : "";
  }

  // The deck the generator was asked to fill. `payload.file` is the deck the
  // server queued the operation for; only when it is absent may the editor's
  // open deck answer. The value is frozen on the operation, never re-read from
  // the window after a late reply.
  function resolveDeck(payload) {
    var explicit = payload && payload.file;
    if (realDeck(explicit)) return realDeck(explicit);
    var active = realDeck(window.__SLIDES_PRESENTATION_ID);
    if (active) return active;
    var minted = typeof window.getSlidesPresentationId === "function"
      ? window.getSlidesPresentationId()
      : "";
    return realDeck(minted);
  }

  function liveDeck() {
    return realDeck(window.__SLIDES_PRESENTATION_ID);
  }

  function stillOnDeck(deckId) {
    return !!deckId && liveDeck() === deckId;
  }

  function positionOf(op) {
    var raw = op ? (op.position !== undefined ? op.position : op.after) : undefined;
    if (raw === undefined || raw === null || raw === "") return null;
    var parsed = parseInt(raw, 10);
    return isFinite(parsed) ? parsed : null;
  }

  function parseData(response) {
    if (!response || typeof response.json !== "function") return Promise.resolve({});
    return response.json().catch(function () { return {}; });
  }

  function refusal(data, response) {
    var status = response && typeof response.status === "number" ? response.status : 0;
    var detail = data && (data.message || data.error);
    var fallback = response && response.ok ? "Save refused" : ("HTTP " + (status || "?"));
    var error = new Error(detail || fallback);
    if (data && data.code) error.code = data.code;
    // #3712 - a stale precondition is `409`; the batch has to stop even when
    // the refusal body is not read on this path.
    else if (status === 409) error.code = "stale_revision";
    error.status = status;
    return error;
  }

  function ensureDeckSaved() {
    var local = false;
    try {
      if (typeof window.gbSlidesDeckIsLocal === "function") local = !!window.gbSlidesDeckIsLocal();
    } catch (error) { local = false; }
    var meta = typeof window.gbSlidesDeckMeta === "function" ? window.gbSlidesDeckMeta() : null;
    if (meta && meta.persisted === false) local = true;
    if (!local) return Promise.resolve();
    var ensure = (window.GBSlidesClose && typeof window.GBSlidesClose.ensurePersisted === "function")
      ? window.GBSlidesClose.ensurePersisted
      : (typeof window.gbSlidesEnsurePersisted === "function" ? window.gbSlidesEnsurePersisted : null);
    if (typeof ensure !== "function") return Promise.resolve();
    return Promise.resolve(ensure({ purpose: "generate" })).then(function (result) {
      if (!result || !result.ok) {
        var reason = result && result.reason;
        var message = (result && result.message) || (reason === "cancelled"
          ? t("slides-insert-save-first", "Save the presentation to insert items.")
          : t("slides-insert-save-failed", "Could not save the presentation before inserting."));
        var error = new Error(message);
        error.code = (result && result.reason) || "slides_save_required";
        throw error;
      }
      return result;
    });
  }

  function request(url, body) {
    return ensureDeckSaved().then(function () {
      if (body && Object.prototype.hasOwnProperty.call(body, "presentation_id")) {
        var live = window.__SLIDES_PRESENTATION_ID;
        if (live && live !== "current" && live !== "new") body.presentation_id = live;
      }
      var headers = { "Content-Type": "application/json" };
      if (typeof slidesCsrfHeaders === "function") headers = slidesCsrfHeaders(headers);
      return fetch(url, {
        method: "POST",
        headers: headers,
        body: JSON.stringify(body)
      });
    }).then(function (response) {
      // A non-2xx answer is a refusal, so throw before reading the body; an
      // accepted `200` may still answer `success: false` and is parsed below.
      if (!response || !response.ok) throw refusal(null, response);
      return parseData(response).then(function (data) {
        if (data && data.success === false) throw refusal(data, response);
        return data || {};
      });
    });
  }

  window.GBSlidesDeltaHelpers = {
    t: t,
    toast: toast,
    clean: clean,
    resolveDeck: resolveDeck,
    stillOnDeck: stillOnDeck,
    positionOf: positionOf,
    request: request
  };
})(window);
