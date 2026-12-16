/* #4062 — the human inspection record for a damaged delivery.
 *
 * This module is the offline source of truth for an inspection draft: source
 * images, normalized region marks, human observations, review state and an
 * undo history. It never writes the original image bytes: a mark is a
 * rectangle in image-relative coordinates (0..1), so rotating or resizing a
 * source only changes how the rectangle is displayed.
 *
 * The record is manual-first: missing analysis is never reported as clean.
 */
(function (global) {
  "use strict";

  var VERSION = 1;
  var STORAGE_PREFIX = "gb-vision-inspection:";
  var INDEX_KEY = "gb-vision-inspection:index";
  var MAX_HISTORY = 60;
  var ROLES = ["front", "side", "other"];
  var REVIEW = { pending: "pending", confirmed: "confirmed" };
  var SOURCE_REVIEW = { pending: "pending", reviewed: "reviewed" };

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function iso() { return new Date().toISOString(); }

  function finite(value) {
    var number = Number(value);
    return Number.isFinite(number) ? number : NaN;
  }

  function clamp01(value) {
    var number = finite(value);
    return Number.isFinite(number) ? Math.min(1, Math.max(0, number)) : 0;
  }

  function round4(value) { return Math.round(value * 10000) / 10000; }

  /* Clamp a rectangle into the image and keep a positive area. */
  function normalizeRect(rect) {
    if (!rect || typeof rect !== "object") return null;
    var x = finite(rect.x);
    var y = finite(rect.y);
    var width = finite(rect.width);
    var height = finite(rect.height);
    if (![x, y, width, height].every(Number.isFinite)) return null;
    x = clamp01(x);
    y = clamp01(y);
    width = Math.max(0.001, Math.min(Math.abs(width) || 0.001, 1 - x));
    height = Math.max(0.001, Math.min(Math.abs(height) || 0.001, 1 - y));
    return { x: round4(x), y: round4(y), width: round4(width), height: round4(height) };
  }

  /* Inverse rotation for a click in a rotated display (0/90/180/270). */
  function pointToNormalized(x, y, rotation) {
    var cx = clamp01(x) - 0.5;
    var cy = clamp01(y) - 0.5;
    var degrees = ((Number(rotation) || 0) % 360 + 360) % 360;
    var rx = cx;
    var ry = cy;
    if (degrees === 90) { rx = cy; ry = -cx; }
    else if (degrees === 180) { rx = -cx; ry = -cy; }
    else if (degrees === 270) { rx = -cy; ry = cx; }
    return { x: clamp01(rx + 0.5), y: clamp01(ry + 0.5) };
  }

  function rotateDegrees(current, delta) {
    var degrees = ((Number(current) || 0) + (Number(delta) || 0)) % 360;
    if (degrees < 0) degrees += 360;
    return degrees;
  }

  function draftState(draft) {
    return {
      sources: draft.sources.map(function (source) { return Object.assign({}, source); }),
      marks: draft.marks.map(function (mark) { return Object.assign({}, mark); }),
      observations: draft.observations.map(function (entry) { return Object.assign({}, entry); }),
      sequence: Object.assign({}, draft.sequence)
    };
  }

  function applyState(draft, state) {
    draft.sources = state.sources;
    draft.marks = state.marks;
    draft.observations = state.observations;
    draft.sequence = state.sequence;
    draft.updated_at = iso();
  }

  function record(draft) {
    if (!Array.isArray(draft.history)) draft.history = [];
    if (!Array.isArray(draft.future)) draft.future = [];
    draft.history.push(draftState(draft));
    if (draft.history.length > MAX_HISTORY) draft.history.shift();
    draft.future = [];
  }

  function mutate(draft, operation) {
    record(draft);
    var result = operation(draft);
    draft.updated_at = iso();
    return result;
  }

  function analysisOf(draft) {
    var analysis = draft && draft.analysis ? draft.analysis : {};
    var available = analysis.available === true;
    return {
      available: available,
      status: String(analysis.status || (available ? "completed" : "unavailable")),
      engine: String(analysis.engine || "none"),
      note: String(analysis.note || "")
    };
  }

  function createDraft(options) {
    var opts = options || {};
    var stamp = iso();
    return {
      version: VERSION,
      id: String(opts.id || ("insp-" + Date.now().toString(36))),
      reference: String(opts.reference || ""),
      title: String(opts.title || ""),
      created_at: stamp,
      updated_at: stamp,
      sources: [],
      marks: [],
      observations: [],
      sequence: { source: 0, mark: 0, observation: 0 },
      history: [],
      future: [],
      analysis: analysisOf({ analysis: opts.analysis })
    };
  }

  function findSource(draft, sourceId) {
    return (draft.sources || []).filter(function (source) {
      return String(source.id) === String(sourceId);
    })[0] || null;
  }

  function findMark(draft, markId) {
    return (draft.marks || []).filter(function (mark) {
      return String(mark.id) === String(markId);
    })[0] || null;
  }

  function findObservation(draft, observationId) {
    return (draft.observations || []).filter(function (entry) {
      return String(entry.id) === String(observationId);
    })[0] || null;
  }

  function addSource(draft, input) {
    var data = input || {};
    if (!data.data_url || String(data.data_url).indexOf("data:image/") !== 0) return null;
    return mutate(draft, function (state) {
      state.sequence.source += 1;
      var source = {
        id: "src-" + state.sequence.source,
        name: String(data.name || t("vision-uploaded-image", "Uploaded image")),
        role: ROLES.indexOf(data.role) >= 0 ? data.role : "other",
        data_url: String(data.data_url),
        width: finite(data.width) || 0,
        height: finite(data.height) || 0,
        rotation: 0,
        review: SOURCE_REVIEW.pending,
        created_at: iso()
      };
      state.sources.push(source);
      return source;
    });
  }

  function setSourceRole(draft, sourceId, role) {
    var source = findSource(draft, sourceId);
    if (!source || ROLES.indexOf(role) < 0) return null;
    return mutate(draft, function () {
      source.role = role;
      return source;
    });
  }

  function rotateSource(draft, sourceId, delta) {
    var source = findSource(draft, sourceId);
    if (!source) return null;
    return mutate(draft, function () {
      source.rotation = rotateDegrees(source.rotation, delta);
      return source;
    });
  }

  function markAt(draft, sourceId, rect, options) {
    var source = findSource(draft, sourceId);
    var geometry = normalizeRect(rect);
    if (!source || !geometry) return null;
    var opts = options || {};
    var origin = opts.origin === "suggestion" ? "suggestion" : "human";
    return mutate(draft, function (state) {
      state.sequence.mark += 1;
      var mark = {
        id: "mark-" + state.sequence.mark,
        source_id: source.id,
        rect: geometry,
        label: String(opts.label || "").trim(),
        origin: origin,
        state: origin === "suggestion" && opts.accept !== true ? "suggested" : "accepted",
        created_at: iso()
      };
      state.marks.push(mark);
      return mark;
    });
  }

  /* A click at (x, y) of the displayed box, with the source rotation applied. */
  function markAtDisplayed(draft, sourceId, x, y, size, options) {
    var source = findSource(draft, sourceId);
    if (!source) return null;
    var point = pointToNormalized(x, y, source.rotation);
    var side = finite(size) > 0 ? finite(size) : 0.12;
    return markAt(draft, sourceId, {
      x: point.x - side / 2,
      y: point.y - side / 2,
      width: side,
      height: side
    }, options);
  }

  function moveMark(draft, markId, rect) {
    var mark = findMark(draft, markId);
    var geometry = normalizeRect(rect);
    if (!mark || !geometry) return null;
    return mutate(draft, function () {
      mark.rect = geometry;
      return mark;
    });
  }

  function setMarkLabel(draft, markId, label) {
    var mark = findMark(draft, markId);
    if (!mark) return null;
    return mutate(draft, function () {
      mark.label = String(label == null ? "" : label).trim();
      return mark;
    });
  }

  function setMarkState(draft, markId, state) {
    var mark = findMark(draft, markId);
    if (!mark || ["accepted", "suggested", "rejected"].indexOf(state) < 0) return null;
    return mutate(draft, function () {
      mark.state = state;
      return mark;
    });
  }

  function removeMark(draft, markId) {
    var mark = findMark(draft, markId);
    if (!mark) return null;
    return mutate(draft, function (state) {
      state.marks = state.marks.filter(function (entry) { return entry.id !== mark.id; });
      state.observations = state.observations.map(function (entry) {
        if (entry.mark_id === mark.id) entry.mark_id = null;
        return entry;
      });
      return mark;
    });
  }

  function addObservation(draft, input) {
    var data = input || {};
    var source = findSource(draft, data.source_id);
    if (!source) return null;
    var text = String(data.text == null ? "" : data.text).trim();
    if (!text) return null;
    var markId = data.mark_id == null ? null : String(data.mark_id);
    if (markId) {
      var linked = findMark(draft, markId);
      if (!linked || String(linked.source_id) !== String(source.id)) return null;
    }
    return mutate(draft, function (state) {
      state.sequence.observation += 1;
      var observation = {
        id: "obs-" + state.sequence.observation,
        source_id: source.id,
        mark_id: markId,
        text: text,
        author: String(data.author || ""),
        origin: "human",
        review: REVIEW.pending,
        created_at: iso()
      };
      state.observations.push(observation);
      return observation;
    });
  }

  function updateObservation(draft, observationId, text) {
    var observation = findObservation(draft, observationId);
    var value = String(text == null ? "" : text).trim();
    if (!observation || !value) return null;
    return mutate(draft, function () {
      observation.text = value;
      observation.review = REVIEW.pending;
      return observation;
    });
  }

  function setObservationReview(draft, observationId, review) {
    var observation = findObservation(draft, observationId);
    if (!observation || (review !== REVIEW.pending && review !== REVIEW.confirmed)) return null;
    return mutate(draft, function () {
      observation.review = review;
      return observation;
    });
  }

  function removeObservation(draft, observationId) {
    var observation = findObservation(draft, observationId);
    if (!observation) return null;
    return mutate(draft, function (state) {
      state.observations = state.observations.filter(function (entry) {
        return entry.id !== observation.id;
      });
      return observation;
    });
  }

  function setSourceReview(draft, sourceId, review) {
    var source = findSource(draft, sourceId);
    if (!source || (review !== SOURCE_REVIEW.pending && review !== SOURCE_REVIEW.reviewed)) return null;
    return mutate(draft, function () {
      source.review = review;
      return source;
    });
  }

  function pending(draft) {
    return (draft.observations || []).filter(function (entry) {
      return entry.review !== REVIEW.confirmed;
    });
  }

  function confirmed(draft) {
    return (draft.observations || []).filter(function (entry) {
      return entry.review === REVIEW.confirmed;
    });
  }

  function linkedObservations(draft, sourceId) {
    return (draft.observations || []).filter(function (entry) {
      return String(entry.source_id) === String(sourceId);
    });
  }

  /* Remove a source together with its marks and observations. The returned
   * record lets a caller show the warning and offer undo without guessing. */
  function removeSource(draft, sourceId) {
    var source = findSource(draft, sourceId);
    if (!source) return null;
    var marks = draft.marks.filter(function (mark) {
      return String(mark.source_id) === String(source.id);
    });
    var observations = linkedObservations(draft, source.id);
    mutate(draft, function (state) {
      var markIds = marks.map(function (mark) { return mark.id; });
      state.sources = state.sources.filter(function (entry) { return entry.id !== source.id; });
      state.marks = state.marks.filter(function (entry) { return markIds.indexOf(entry.id) < 0; });
      state.observations = state.observations.filter(function (entry) {
        return String(entry.source_id) !== String(source.id);
      });
    });
    return {
      source: source,
      marks: marks,
      observations: observations,
      warning: { observations: observations.length, marks: marks.length }
    };
  }

  function restoreRemoved(draft, removal) {
    if (!removal || !removal.source) return null;
    return mutate(draft, function (state) {
      state.sources.push(removal.source);
      removal.marks.forEach(function (mark) { state.marks.push(mark); });
      removal.observations.forEach(function (entry) { state.observations.push(entry); });
      return removal.source;
    });
  }

  function undo(draft) {
    if (!draft.history.length) return null;
    draft.future.push(draftState(draft));
    applyState(draft, draft.history.pop());
    return draft;
  }

  function redo(draft) {
    if (!draft.future.length) return null;
    draft.history.push(draftState(draft));
    applyState(draft, draft.future.pop());
    return draft;
  }

  global.GBVisionInspection = {
    VERSION: VERSION,
    STORAGE_PREFIX: STORAGE_PREFIX,
    ROLES: ROLES,
    REVIEW: REVIEW,
    SOURCE_REVIEW: SOURCE_REVIEW,
    createDraft: createDraft,
    normalizeRect: normalizeRect,
    pointToNormalized: pointToNormalized,
    addSource: addSource,
    setSourceRole: setSourceRole,
    rotateSource: rotateSource,
    markAt: markAt,
    markAtDisplayed: markAtDisplayed,
    moveMark: moveMark,
    setMarkLabel: setMarkLabel,
    setMarkState: setMarkState,
    removeMark: removeMark,
    addObservation: addObservation,
    updateObservation: updateObservation,
    setObservationReview: setObservationReview,
    removeObservation: removeObservation,
    setSourceReview: setSourceReview,
    pending: pending,
    confirmed: confirmed,
    linkedObservations: linkedObservations,
    removeSource: removeSource,
    restoreRemoved: restoreRemoved,
    undo: undo,
    redo: redo
  };
})(typeof window !== "undefined" ? window : globalThis);
