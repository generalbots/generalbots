/* #4061 — marker records for counting cartons in a delivery photo.
 *
 * A marker is one record with a stable id, a normalized point (0..1 of the image
 * box), its origin (a person's mark or a detector suggestion) and a review
 * state. Only numeric region coordinates create a point: a caption, an OCR
 * string or a confidence number never becomes a position. Because coordinates
 * are normalized, zoom, pan, resize and rotation never move a marker relative
 * to the photo.
 *
 * Core module: session, suggestions, corrections, undo/redo and the view.
 * The review totals live in 25_count_review.js and the DOM in
 * 26_count_markers_ui.js; all three share `window.GBVisionCount`.
 */
(function (global) {
  "use strict";

  var api = global.GBVisionCount || (global.GBVisionCount = {});
  var ORIGIN = { manual: "manual", suggested: "suggested" };
  var STATE = { suggested: "suggested", accepted: "accepted", rejected: "rejected" };
  var HISTORY_LIMIT = 60;
  var ZOOM_MIN = 1;
  var ZOOM_MAX = 4;
  var GRID = 100;

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function unit(value) {
    var number = Number(value);
    return Number.isFinite(number) && number >= 0 && number <= 1 ? number : null;
  }

  function clampUnit(value) {
    return Math.min(1, Math.max(0, Number(value)));
  }

  function wholeNumber(value) {
    var number = Number(value);
    if (!Number.isFinite(number) || number < 0) return null;
    return Math.round(number);
  }

  function keyOf(point) {
    return Math.round(point.x * GRID) + ":" + Math.round(point.y * GRID);
  }

  function cloneMarker(marker) {
    return { id: marker.id, x: marker.x, y: marker.y, origin: marker.origin, state: marker.state };
  }

  function snapshotOf(session) {
    return {
      markers: session.markers.map(cloneMarker),
      selectedId: session.selectedId,
      annotationsVisible: session.annotationsVisible
    };
  }

  function restore(session, snapshot) {
    session.markers = snapshot.markers.map(cloneMarker);
    session.selectedId = snapshot.selectedId;
    session.annotationsVisible = snapshot.annotationsVisible;
  }

  function findMarker(session, id) {
    if (!session || id == null) return null;
    var wanted = String(id);
    var matches = session.markers.filter(function (marker) {
      return String(marker.id) === wanted;
    });
    return matches.length ? matches[0] : null;
  }

  function nextId(session, preferred) {
    var base = preferred ? String(preferred) : "m:" + session.sourceId + ":" + (session.sequence + 1);
    var candidate = base;
    var suffix = 1;
    while (findMarker(session, candidate)) {
      suffix += 1;
      candidate = base + "#" + suffix;
    }
    session.sequence += 1;
    return candidate;
  }

  function commit(session, apply) {
    if (!session || typeof apply !== "function") return false;
    session.history.push(snapshotOf(session));
    if (session.history.length > HISTORY_LIMIT) session.history.shift();
    session.redo = [];
    apply();
    session.revision += 1;
    return true;
  }

  function pointFromDetection(item) {
    if (!item || typeof item !== "object") return null;
    var region = item.region || item.bounding_box || item.bbox;
    if (!region || typeof region === "string") return null;
    var width = Number(region.width != null ? region.width : region.w);
    var height = Number(region.height != null ? region.height : region.h);
    var x = Number(region.x);
    var y = Number(region.y);
    if (Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0) {
      x += width / 2;
      y += height / 2;
    }
    var point = { x: unit(x), y: unit(y) };
    return point.x == null || point.y == null ? null : point;
  }

  function suggestionsFrom(source, options) {
    var settings = options || {};
    var list = Array.isArray(source) ? source
      : (source && Array.isArray(source.markers) ? source.markers
        : (source && Array.isArray(source.detections) ? source.detections
          : (source && Array.isArray(source.findings) ? source.findings : [])));
    var sourceId = String(settings.sourceId || (source && source.id) || "");
    var markers = [];
    var skipped = 0;
    list.forEach(function (item, index) {
      var point = pointFromDetection(item);
      if (!point) {
        skipped += 1;
        return;
      }
      markers.push({
        id: "s:" + sourceId + ":" + (index + 1),
        x: point.x,
        y: point.y,
        origin: ORIGIN.suggested,
        state: STATE.suggested
      });
    });
    return { available: settings.detectionAvailable === true, markers: markers, skipped: skipped };
  }

  function createSession(options) {
    var settings = options || {};
    var source = settings.suggestions != null ? settings.suggestions : settings.record;
    var seeded = suggestionsFrom(source, {
      sourceId: settings.sourceId,
      detectionAvailable: settings.detectionAvailable === true
    });
    return {
      sourceId: String(settings.sourceId || "").trim(),
      expectedQuantity: wholeNumber(settings.expectedQuantity),
      detectionAvailable: seeded.available,
      skippedSuggestions: seeded.skipped,
      markers: seeded.markers,
      selectedId: null,
      annotationsVisible: true,
      zoom: 1,
      panX: 0,
      panY: 0,
      rotation: 0,
      history: [],
      redo: [],
      sequence: seeded.markers.length,
      revision: 0
    };
  }

  function addMarker(session, point, options) {
    if (!session || !point) return null;
    var x = Number(point.x);
    var y = Number(point.y);
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    var settings = options || {};
    var origin = settings.origin === ORIGIN.suggested ? ORIGIN.suggested : ORIGIN.manual;
    var marker = {
      id: nextId(session, settings.id),
      x: clampUnit(x),
      y: clampUnit(y),
      origin: origin,
      state: origin === ORIGIN.suggested ? STATE.suggested : STATE.accepted
    };
    if (settings.state && Object.prototype.hasOwnProperty.call(STATE, settings.state)) {
      marker.state = settings.state;
    }
    commit(session, function () {
      session.markers.push(marker);
      session.selectedId = marker.id;
    });
    return marker;
  }

  function addAtCenter(session) {
    return addMarker(session, { x: 0.5, y: 0.5 }, { origin: ORIGIN.manual });
  }

  function setState(session, id, state) {
    var marker = findMarker(session, id);
    if (!marker || marker.state === state) return false;
    return commit(session, function () {
      marker.state = state;
      session.selectedId = marker.id;
    });
  }

  function accept(session, id) { return setState(session, id, STATE.accepted); }
  function reject(session, id) { return setState(session, id, STATE.rejected); }

  function acceptPending(session) {
    if (!session) return false;
    var pending = session.markers.filter(function (marker) {
      return marker.state === STATE.suggested;
    });
    if (!pending.length) return false;
    return commit(session, function () {
      pending.forEach(function (marker) { marker.state = STATE.accepted; });
      session.selectedId = pending[0].id;
    });
  }

  function removeMarker(session, id) {
    var marker = findMarker(session, id);
    if (!marker) return false;
    return commit(session, function () {
      session.markers = session.markers.filter(function (entry) {
        return String(entry.id) !== String(marker.id);
      });
      session.selectedId = null;
    });
  }

  function nudge(session, id, dx, dy) {
    var marker = findMarker(session, id);
    if (!marker) return false;
    var x = clampUnit(marker.x + Number(dx || 0));
    var y = clampUnit(marker.y + Number(dy || 0));
    if (x === marker.x && y === marker.y) return false;
    return commit(session, function () {
      marker.x = x;
      marker.y = y;
      session.selectedId = marker.id;
    });
  }

  function select(session, id) {
    if (!session) return false;
    var marker = findMarker(session, id);
    session.selectedId = marker ? marker.id : null;
    return Boolean(marker);
  }

  function undo(session) {
    if (!session || !session.history.length) return false;
    session.redo.push(snapshotOf(session));
    restore(session, session.history.pop());
    session.revision += 1;
    return true;
  }

  function redo(session) {
    if (!session || !session.redo.length) return false;
    session.history.push(snapshotOf(session));
    restore(session, session.redo.pop());
    session.revision += 1;
    return true;
  }

  function toggleAnnotations(session) {
    if (!session) return false;
    session.annotationsVisible = !session.annotationsVisible;
    session.revision += 1;
    return session.annotationsVisible;
  }

  function setExpected(session, value) {
    if (!session) return false;
    session.expectedQuantity = wholeNumber(value);
    session.revision += 1;
    return true;
  }

  function setView(session, view) {
    if (!session || !view) return false;
    var zoom = Number(view.zoom);
    if (Number.isFinite(zoom)) session.zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom));
    if (Number.isFinite(Number(view.panX))) session.panX = Number(view.panX);
    if (Number.isFinite(Number(view.panY))) session.panY = Number(view.panY);
    if (Number.isFinite(Number(view.rotation))) session.rotation = Number(view.rotation) % 360;
    session.revision += 1;
    return true;
  }

  function zoomBy(session, factor) {
    if (!session) return false;
    return setView(session, { zoom: session.zoom * factor });
  }

  function zoomIn(session) { return zoomBy(session, 1.25); }
  function zoomOut(session) { return zoomBy(session, 0.8); }
  function resetView(session) { return setView(session, { zoom: 1, panX: 0, panY: 0, rotation: 0 }); }
  function panBy(session, dx, dy) {
    if (!session) return false;
    return setView(session, { panX: session.panX + Number(dx || 0), panY: session.panY + Number(dy || 0) });
  }

  api.ORIGIN = ORIGIN;
  api.STATE = STATE;
  api.esc = esc;
  api.unit = unit;
  api.keyOf = keyOf;
  api.findMarker = findMarker;
  api.suggestionsFrom = suggestionsFrom;
  api.createSession = createSession;
  api.addMarker = addMarker;
  api.addAtCenter = addAtCenter;
  api.accept = accept;
  api.reject = reject;
  api.acceptPending = acceptPending;
  api.removeMarker = removeMarker;
  api.nudge = nudge;
  api.select = select;
  api.undo = undo;
  api.redo = redo;
  api.toggleAnnotations = toggleAnnotations;
  api.setExpected = setExpected;
  api.setView = setView;
  api.zoomIn = zoomIn;
  api.zoomOut = zoomOut;
  api.resetView = resetView;
  api.panBy = panBy;
})(window);
