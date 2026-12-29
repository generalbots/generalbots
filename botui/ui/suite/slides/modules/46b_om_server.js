"use strict";

// #4847 — hydrate imported p:grpSp/p:cxnSp geometry into the editable object
// model and persist server-backed group moves/undo without overwriting local
// objects. The canvas carries the server metadata in data attributes so the
// layer works after HTMX fragment swaps as well as on the direct /slides route.
(function () {
  var OM = window.GBSlidesOM;
  if (!OM) return;
  var EMU_PER_POINT = 12700;

  function canvas() {
    if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
      var active = window.SlideCanvas.activeCanvas();
      if (active) return active;
    }
    if (typeof document === "undefined") return null;
    return document.getElementById ? document.getElementById("slide-canvas") : null;
  }
  function deckId() {
    if (typeof window.getSlidesPresentationId === "function") {
      var id = window.getSlidesPresentationId();
      if (id) return id;
    }
    return window.__SLIDES_PRESENTATION_ID || "current";
  }
  function number(value, fallback) {
    var n = parseFloat(value);
    return isFinite(n) ? n : fallback;
  }
  function parseAttr(host, name) {
    var raw = host && host.dataset ? host.dataset[name] : "";
    if (!raw) return [];
    try {
      var parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : [];
    } catch (error) { return []; }
  }
  function metadata(host) {
    return {
      groups: parseAttr(host, "slideGroups"),
      connectors: parseAttr(host, "slideConnectors")
    };
  }
  function writeHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof window.slidesCanvasWriteHeaders === "function") {
      return window.slidesCanvasWriteHeaders(headers);
    }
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
    } catch (error) { /* same-origin cookie fallback */ }
    return headers;
  }
  function postJson(url, payload) {
    if (typeof window.fetch !== "function") return Promise.resolve(null);
    return window.fetch(url, {
      method: "POST",
      credentials: "same-origin",
      headers: writeHeaders(),
      body: JSON.stringify(payload)
    }).then(function (response) {
      if (!response.ok) {
        var error = new Error("HTTP " + response.status);
        error.status = response.status;
        throw error;
      }
      return typeof response.json === "function" ? response.json().catch(function () { return null; }) : null;
    }).then(function (body) {
      if (body && body.success === false) {
        var error = new Error(body.error || body.code || "refused");
        error.code = body.code;
        throw error;
      }
      return body;
    });
  }
  function escapeId(id) {
    var text = String(id == null ? "" : id);
    if (window.CSS && typeof window.CSS.escape === "function") return window.CSS.escape(text);
    return text.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
  }
  function domElement(host, id) {
    if (!host || !host.querySelector) return null;
    return host.querySelector('.sl-element[data-id="' + escapeId(id) + '"]');
  }
  function buildServerSlide(host, meta) {
    var elements = host && host.querySelectorAll
      ? Array.prototype.slice.call(host.querySelectorAll(".sl-element[data-id]"))
      : [];
    var groupByChild = Object.create(null);
    meta.groups.forEach(function (group) {
      var gid = String(group.id != null ? group.id : group.shape_id);
      (group.children || []).forEach(function (child) {
        if (!groupByChild[String(child)]) groupByChild[String(child)] = gid;
      });
    });
    var objects = [];
    elements.forEach(function (el, index) {
      if (!el || (el.classList && el.classList.contains("sl-preview-element"))) return;
      var style = el.style || {};
      var id = el.dataset ? el.dataset.id : el.getAttribute("data-id");
      if (!id) return;
      var datasetType = el.dataset ? el.dataset.type : "";
      var type = datasetType === "shape" ? "rect" : (datasetType || "text");
      var obj = {
        id: id,
        type: type,
        x: number(style.left, 0),
        y: number(style.top, 0),
        w: number(style.width, number(el.offsetWidth, 0)),
        h: number(style.height, number(el.offsetHeight, 0)),
        z: parseInt(style.zIndex, 10) || index + 1,
        groupId: groupByChild[id] || null,
        locked: !!(el.classList && el.classList.contains("is-locked")),
        hidden: false,
        text: String(el.innerText || el.textContent || "").trim().slice(0, 120),
        source: "server",
        serverElementId: id,
        points: [],
        from: null,
        to: null
      };
      objects.push(obj);
    });
    meta.connectors.forEach(function (connector, index) {
      var cid = String(connector.id != null
        ? connector.id
        : (connector.shape_id != null ? connector.shape_id : "connector-" + index));
      var from = connector.from_id || (connector.from_shape_id != null ? String(connector.from_shape_id) : "");
      var to = connector.to_id || (connector.to_shape_id != null ? String(connector.to_shape_id) : "");
      objects.push({
        id: cid,
        type: "connector",
        x: number(connector.x, 0),
        y: number(connector.y, 0),
        w: number(connector.width, 0),
        h: number(connector.height, 0),
        z: number(connector.z_index, index + 100),
        groupId: connector.group_id != null ? String(connector.group_id) : (groupByChild[cid] || null),
        locked: false,
        hidden: false,
        stroke: "token:muted",
        strokeWidth: 2,
        lineStyle: "solid",
        arrowStart: false,
        arrowEnd: false,
        source: "server",
        serverShapeId: connector.shape_id,
        from: from ? { id: String(from), anchor: "center" } : null,
        to: to ? { id: String(to), anchor: "center" } : null
      });
    });
    var groups = meta.groups.map(function (group, index) {
      var gid = String(group.id != null ? group.id : group.shape_id);
      return {
        id: gid,
        parentId: group.parent_id == null ? null : String(group.parent_id),
        children: (group.children || []).map(String),
        z: number(group.z_index, index),
        locked: false,
        hidden: false,
        source: "server",
        shapeId: group.shape_id,
        x: number(group.x, 0),
        y: number(group.y, 0),
        w: number(group.width, 0),
        h: number(group.height, 0),
        rotation: number(group.rotation, 0),
        flipH: !!group.flip_h,
        flipV: !!group.flip_v,
        off_emu: group.off_emu || null,
        ext_emu: group.ext_emu || null,
        ch_off_emu: group.ch_off_emu || null,
        ch_ext_emu: group.ch_ext_emu || null
      };
    });
    return { objects: objects, groups: groups };
  }
  function hydrate(force) {
    var host = canvas();
    if (!host) return false;
    var meta = metadata(host);
    if (!meta.groups.length && !meta.connectors.length) return false;
    var key = String(host.dataset.slideId || "") + "|" +
      String(host.dataset.slideGroups || "") + "|" + String(host.dataset.slideConnectors || "");
    if (!force && host.__omHydratedKey === key) return false;
    host.__omHydratedKey = key;
    var idx = parseInt(host.dataset.slideId, 10);
    if (!isFinite(idx)) idx = OM.slideIndex();
    OM.init();
    var slide = OM.slide(idx);
    var built = buildServerSlide(host, meta);
    var serverIds = Object.create(null);
    built.objects.forEach(function (obj) { serverIds[obj.id] = true; });
    built.groups.forEach(function (group) { serverIds[group.id] = true; });
    var localObjects = (slide.objects || []).filter(function (obj) {
      return obj && obj.source !== "server" && !serverIds[obj.id];
    });
    var localGroups = (slide.groups || []).filter(function (group) {
      return group && group.source !== "server" && !serverIds[group.id];
    });
    slide.objects = built.objects.concat(localObjects);
    slide.groups = built.groups.concat(localGroups);
    if (slide.nextZ == null) slide.nextZ = 1;
    OM.updateConnectors(slide);
    return true;
  }
  function hasLocalOnly() {
    var state = OM.init();
    var slides = (state && state.slides) || {};
    return Object.keys(slides).some(function (key) {
      var slide = slides[key];
      if (!slide) return false;
      return (slide.objects || []).some(function (obj) { return obj && obj.source !== "server"; }) ||
        (slide.groups || []).some(function (group) { return group && group.source !== "server"; });
    });
  }
  function collectChanges(beforeSlide, afterSlide, groupId) {
    var changes = [];
    ((afterSlide && afterSlide.objects) || []).forEach(function (obj) {
      if (!obj || obj.source !== "server" || obj.type === "connector" || obj.x === undefined) return;
      if (groupId != null && String(obj.groupId) !== String(groupId)) return;
      var previous = ((beforeSlide && beforeSlide.objects) || []).find(function (item) {
        return item && item.id === obj.id;
      });
      if (!previous) return;
      if (previous.x === obj.x && previous.y === obj.y &&
          previous.w === obj.w && previous.h === obj.h) return;
      changes.push({
        elementId: obj.id,
        before: { x: previous.x, y: previous.y, width: previous.w, height: previous.h },
        after: { x: obj.x, y: obj.y, width: obj.w, height: obj.h }
      });
    });
    return changes;
  }
  function applyDomPositions(changes, side, slideIndex) {
    var host = canvas();
    if (!host) return;
    var current = parseInt(host.dataset.slideId, 10);
    if (isFinite(current) && typeof slideIndex === "number" && current !== slideIndex) return;
    (changes || []).forEach(function (change) {
      var pos = change[side];
      if (!pos) return;
      var el = domElement(host, change.elementId);
      if (!el || !el.style) return;
      if (pos.x !== undefined && pos.x !== null) el.style.left = pos.x + "px";
      if (pos.y !== undefined && pos.y !== null) el.style.top = pos.y + "px";
      if (pos.width !== undefined && pos.width !== null && pos.width > 0) el.style.width = pos.width + "px";
      if (pos.height !== undefined && pos.height !== null && pos.height > 0) el.style.height = pos.height + "px";
    });
  }
  function syncPositions(slideIndex, changes, side) {
    var state = OM.state;
    var slide = state && state.slides ? state.slides[String(slideIndex)] : null;
    if (slide) {
      (changes || []).forEach(function (change) {
        var pos = change[side];
        if (!pos) return;
        var obj = (slide.objects || []).find(function (item) { return item && item.id === change.elementId; });
        if (!obj) return;
        obj.x = pos.x;
        obj.y = pos.y;
        if (pos.width !== undefined && pos.width !== null) obj.w = pos.width;
        if (pos.height !== undefined && pos.height !== null) obj.h = pos.height;
      });
      OM.updateConnectors(slide);
    }
    applyDomPositions(changes, side, slideIndex);
    if (window.GBSlidesOMCanvas && typeof window.GBSlidesOMCanvas.render === "function") {
      window.GBSlidesOMCanvas.render();
    }
  }
  function persistGroupMove(groupId, dx, dy, slideIndex) {
    return postJson("/api/slides/element/update", {
      action: "move_group",
      presentation_id: deckId(),
      slide_index: slideIndex,
      group_id: String(groupId),
      dx: dx,
      dy: dy
    });
  }
  function persistPositions(changes, side, slideIndex) {
    var jobs = (changes || []).map(function (change) {
      var pos = change[side];
      if (!pos) return Promise.resolve(null);
      var payload = {
        presentation_id: deckId(),
        slide_index: slideIndex,
        element_id: change.elementId,
        x: pos.x,
        y: pos.y
      };
      if (pos.width !== undefined && pos.width !== null) payload.width = pos.width;
      if (pos.height !== undefined && pos.height !== null) payload.height = pos.height;
      return postJson("/api/slides/element/update", payload);
    });
    return Promise.all(jobs);
  }
  function recordGroupMoveUndo(opts, changes) {
    if (!changes.length || !window.SlidesUndo ||
        typeof window.SlidesUndo.recordMove !== "function") return null;
    return window.SlidesUndo.recordMove({
      groupId: String(opts.groupId),
      delta: { x: opts.dx, y: opts.dy },
      changes: changes
    }, opts.slideIndex);
  }
  function commitGroupMove(opts) {
    var slideIndex = typeof opts.slideIndex === "number" ? opts.slideIndex : OM.slideIndex();
    var key = String(slideIndex);
    var beforeSlide = opts.before && opts.before.slides ? opts.before.slides[key] : null;
    var afterSlide = opts.after && opts.after.slides ? opts.after.slides[key] : null;
    var changes = collectChanges(beforeSlide, afterSlide, opts.groupId);
    if (!changes.length) return { changes: changes, entry: null, promise: Promise.resolve(null) };
    applyDomPositions(changes, "after", slideIndex);
    var entry = recordGroupMoveUndo(opts, changes);
    var host = canvas();
    if (!host || !host.dataset || (!host.dataset.slideGroups && !host.dataset.slideConnectors)) {
      return { changes: changes, entry: entry, promise: Promise.resolve(null) };
    }
    var promise = persistGroupMove(opts.groupId, opts.dx, opts.dy, slideIndex).catch(function (error) {
      OM.state = opts.before;
      applyDomPositions(changes, "before", slideIndex);
      if (entry && window.SlidesUndo && typeof window.SlidesUndo.discard === "function") {
        window.SlidesUndo.discard(entry);
      }
      if (window.GBSlidesOMCanvas && typeof window.GBSlidesOMCanvas.render === "function") {
        window.GBSlidesOMCanvas.render();
      }
      console.warn("[gb-slides] group move was refused:", error && (error.code || error.message));
      return null;
    });
    return { changes: changes, entry: entry, promise: promise };
  }
  function groupDeltaFromChanges(beforeSlide, afterSlide, changes) {
    if (!changes.length) return null;
    var first = null;
    var objects = (afterSlide && afterSlide.objects) || [];
    for (var i = 0; i < changes.length; i += 1) {
      var obj = objects.find(function (item) { return item && item.id === changes[i].elementId; });
      if (!obj || !obj.groupId) return null;
      var dx = changes[i].after.x - changes[i].before.x;
      var dy = changes[i].after.y - changes[i].before.y;
      if (!first) first = { groupId: String(obj.groupId), dx: dx, dy: dy };
      else if (first.groupId !== String(obj.groupId) ||
               Math.abs(first.dx - dx) > 1e-6 || Math.abs(first.dy - dy) > 1e-6) return null;
    }
    return first;
  }
  function discardMatchingUndo(forward, groupId) {
    if (!window.SlidesUndo || typeof window.SlidesUndo.peekAction !== "function" ||
        typeof window.SlidesUndo.discard !== "function") return;
    var direction = forward ? "redo" : "undo";
    var action = window.SlidesUndo.peekAction(direction);
    if (action && action.type === "move" && String(action.groupId || "") === String(groupId || "")) {
      window.SlidesUndo.discard(action);
    }
  }
  function wrapHistory(name, forward) {
    var original = OM[name];
    if (typeof original !== "function") return;
    OM[name] = function () {
      var before = OM.clone(OM.state);
      var result = original.apply(this, arguments);
      if (!result || !OM.state) return result;
      var after = OM.clone(OM.state);
      var slideIndex = OM.slideIndex();
      var key = String(slideIndex);
      var beforeSlide = before.slides ? before.slides[key] : null;
      var afterSlide = after.slides ? after.slides[key] : null;
      if (!beforeSlide || !afterSlide) return result;
      var changes = collectChanges(beforeSlide, afterSlide, null);
      if (!changes.length) return result;
      applyDomPositions(changes, "after", slideIndex);
      if (window.GBSlidesOMCanvas && typeof window.GBSlidesOMCanvas.render === "function") {
        window.GBSlidesOMCanvas.render();
      }
      var host = canvas();
      if (!host || !host.dataset || (!host.dataset.slideGroups && !host.dataset.slideConnectors)) {
        return result;
      }
      var group = groupDeltaFromChanges(beforeSlide, afterSlide, changes);
      if (group) {
        discardMatchingUndo(forward, group.groupId);
        persistGroupMove(group.groupId, group.dx, group.dy, slideIndex).catch(function (error) {
          console.warn("[gb-slides] group history sync failed:", error && (error.code || error.message));
        });
      } else {
        persistPositions(changes, "after", slideIndex).catch(function (error) {
          console.warn("[gb-slides] element history sync failed:", error && (error.code || error.message));
        });
      }
      return result;
    };
  }
  wrapHistory("undo", false);
  wrapHistory("redo", true);

  window.GBSlidesOMServer = {
    hydrate: hydrate,
    hasLocalOnly: hasLocalOnly,
    metadata: metadata,
    applyDomPositions: applyDomPositions,
    syncPositions: syncPositions,
    persistGroupMove: persistGroupMove,
    persistPositions: persistPositions,
    commitGroupMove: commitGroupMove,
    EMU_PER_POINT: EMU_PER_POINT
  };
}());
