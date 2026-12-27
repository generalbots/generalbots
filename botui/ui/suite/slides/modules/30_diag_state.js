"use strict";

function sdT(key, fallback, params) {
  return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
}

function sdClone(value) {
  return JSON.parse(JSON.stringify(value));
}

function sdUid(prefix) {
  return prefix + "_" + Date.now().toString(36) + "_" + Math.random().toString(36).slice(2, 6);
}

function sdEl(tag, cls, text, key) {
  var node = document.createElement(tag);
  if (cls) node.className = cls;
  if (key) node.setAttribute("data-i18n", key);
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function sd$(selector, root) {
  return (root || document).querySelector(selector);
}

function sd$$(selector, root) {
  return Array.prototype.slice.call((root || document).querySelectorAll(selector));
}

var SD_STORE_PREFIX = "slides:diagrams:v1:";
var SD_UNDO_LIMIT = 60;
var SD_DIAGRAM_VERSION = 1;

var GBSlidesDiagrams = {
  state: null,
  undoStack: [],
  redoStack: [],
  listeners: {},
  _activeId: null,
  _dirtySlides: {},
  revision: 0,
  saveState: "idle",
  lastError: null,

  deckId: function () {
    return (typeof window.getSlidesPresentationId === "function" && window.getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
  },

  slideIndex: function () {
    var cv = (window.SlideCanvas && window.SlideCanvas.canvas) || document.getElementById("slide-canvas");
    if (!cv) return 0;
    var raw = cv.dataset ? cv.dataset.slideId : cv.getAttribute("data-slide-id");
    var n = parseInt(raw, 10);
    return isFinite(n) && n >= 0 ? n : 0;
  },

  fresh: function () {
    return { version: SD_DIAGRAM_VERSION, slides: {} };
  },

  load: function () {
    var raw = null;
    try { raw = window.localStorage.getItem(SD_STORE_PREFIX + this.deckId()); } catch (e) { raw = null; }
    if (!raw) return this.fresh();
    try {
      var parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== "object" || !parsed.slides || typeof parsed.slides !== "object") {
        return this.fresh();
      }
      parsed.version = SD_DIAGRAM_VERSION;
      return parsed;
    } catch (e) {
      return this.fresh();
    }
  },

  init: function () {
    if (!this.state) this.state = this.load();
    return this.state;
  },

  writeCache: function () {
    try {
      window.localStorage.setItem(SD_STORE_PREFIX + this.deckId(), JSON.stringify(this.state));
    } catch (e) { /* browser cache is optional; the server deck is durable */ }
  },

  save: function (options) {
    this.init();
    this.writeCache();
    this.emit("change");
    if (!options || options.localOnly !== true) {
      if (typeof this.requestServerSave === "function") this.requestServerSave();
    }
  },

  emit: function (name, detail) {
    (this.listeners[name] || []).forEach(function (fn) {
      try { fn(detail); } catch (e) { /* listener is host-owned */ }
    });
  },

  on: function (name, fn) {
    this.listeners[name] = this.listeners[name] || [];
    this.listeners[name].push(fn);
  },

  slideKey: function (idx) {
    return String(idx == null ? this.slideIndex() : idx);
  },

  list: function (idx) {
    this.init();
    var list = this.state.slides[this.slideKey(idx)];
    return Array.isArray(list) ? list : [];
  },

  get: function (id, idx) {
    var found = null;
    this.list(idx).forEach(function (diagram) {
      if (diagram.id === id) found = diagram;
    });
    return found;
  },

  normalizeNode: function (node, index) {
    var raw = node && typeof node === "object" ? node : {};
    var w = typeof raw.w === "number" && isFinite(raw.w) && raw.w > 0 ? raw.w : 150;
    var h = typeof raw.h === "number" && isFinite(raw.h) && raw.h > 0 ? raw.h : 68;
    var x = typeof raw.x === "number" && isFinite(raw.x) ? raw.x : 40 + index * (150 + 34);
    var y = typeof raw.y === "number" && isFinite(raw.y) ? raw.y : 56;
    return {
      id: raw.id ? String(raw.id) : sdUid("n"),
      text: raw.text == null ? "" : String(raw.text),
      title: raw.title == null ? "" : String(raw.title),
      name: raw.name == null ? "" : String(raw.name),
      reportsTo: raw.reportsTo == null ? "" : String(raw.reportsTo),
      icon: raw.icon == null ? "" : String(raw.icon),
      color: raw.color == null ? "" : String(raw.color),
      level: typeof raw.level === "number" && isFinite(raw.level) ? raw.level : 0,
      parentId: raw.parentId ? String(raw.parentId) : null,
      x: x, y: y, w: w, h: h
    };
  },

  normalizeConnector: function (connector) {
    var raw = connector && typeof connector === "object" ? connector : {};
    var fromPort = raw.fromPort != null ? raw.fromPort : (raw.from_port != null ? raw.from_port : "");
    var toPort = raw.toPort != null ? raw.toPort : (raw.to_port != null ? raw.to_port : "");
    return {
      id: raw.id ? String(raw.id) : sdUid("c"),
      from: raw.from == null ? "" : String(raw.from),
      to: raw.to == null ? "" : String(raw.to),
      fromPort: String(fromPort || ""),
      toPort: String(toPort || ""),
      path: Array.isArray(raw.path) ? raw.path.map(function (point) {
        return [Number(point[0]) || 0, Number(point[1]) || 0];
      }) : []
    };
  },

  normalizeDiagram: function (diagram, slideIndex) {
    if (!diagram || typeof diagram !== "object") return null;
    var connectors = Array.isArray(diagram.connectors) ? diagram.connectors :
      (Array.isArray(diagram.edges) ? diagram.edges : []);
    var index = typeof slideIndex === "number" && isFinite(slideIndex) ? slideIndex :
      (parseInt(diagram.slideIndex, 10) || 0);
    var version = diagram.version == null ? SD_DIAGRAM_VERSION : Number(diagram.version);
    return {
      version: isFinite(version) ? version : 0,
      id: diagram.id ? String(diagram.id) : sdUid("dg"),
      slideIndex: index,
      preset: diagram.preset ? String(diagram.preset) : "process",
      flowMode: !!diagram.flowMode,
      grouped: !!diagram.grouped,
      origin: diagram.origin && typeof diagram.origin === "object" ? {
        x: Number(diagram.origin.x) || 0,
        y: Number(diagram.origin.y) || 0
      } : { x: 0, y: 0 },
      nodes: (Array.isArray(diagram.nodes) ? diagram.nodes : []).map(function (node, i) {
        return GBSlidesDiagrams.normalizeNode(node, i);
      }),
      connectors: connectors.map(function (connector) {
        return GBSlidesDiagrams.normalizeConnector(connector);
      })
    };
  },

  toServer: function (diagram, slideIndex) {
    var index = typeof slideIndex === "number" ? slideIndex : this.slideIndex();
    var normalized = this.normalizeDiagram(diagram, index);
    if (!normalized) return null;
    return {
      version: normalized.version,
      id: normalized.id,
      slideIndex: index,
      preset: normalized.preset,
      flowMode: normalized.flowMode,
      grouped: normalized.grouped,
      origin: normalized.origin,
      nodes: normalized.nodes.map(function (node) {
        var out = {
          id: node.id, text: node.text,
          x: node.x, y: node.y, w: node.w, h: node.h,
          level: node.level
        };
        if (node.title) out.title = node.title;
        if (node.icon) out.icon = node.icon;
        if (node.color) out.color = node.color;
        if (node.parentId) out.parentId = node.parentId;
        return out;
      }),
      connectors: normalized.connectors.map(function (connector) {
        var out = { id: connector.id, from: connector.from, to: connector.to };
        if (connector.fromPort) out.fromPort = connector.fromPort;
        if (connector.toPort) out.toPort = connector.toPort;
        return out;
      })
    };
  },

  /// Replaces the in-memory graph with the diagrams stored on the server deck.
  /// The local cache is only a fallback before a deck read completes.
  hydratePresentation: function (presentation) {
    if (!presentation || !Array.isArray(presentation.slides)) return false;
    var self = this;
    var next = this.fresh();
    presentation.slides.forEach(function (slide, index) {
      var diagrams = slide && Array.isArray(slide.diagrams) ? slide.diagrams : [];
      var normalized = diagrams.map(function (diagram) {
        return self.normalizeDiagram(diagram, index);
      }).filter(function (diagram) { return !!diagram; });
      if (normalized.length) next.slides[String(index)] = normalized;
    });
    this.state = next;
    this.undoStack = [];
    this.redoStack = [];
    this._activeId = null;
    this._dirtySlides = {};
    this.revision = 0;
    this.saveState = "saved";
    this.lastError = null;
    this.writeCache();
    this.emit("change");
    return true;
  },

  validate: function (diagram) {
    if (!diagram || typeof diagram !== "object") {
      return { ok: false, code: "invalid-diagram", message: sdT("slides-diagrams-error-invalid", "Diagram not saved: invalid diagram.") };
    }
    if (Number(diagram.version) !== SD_DIAGRAM_VERSION) {
      return { ok: false, code: "unsupported-diagram-version",
        message: sdT("slides-diagrams-error-invalid", "Diagram not saved: invalid node bounds, port or diagram version.") };
    }
    var rules = window.GBSlidesDiagramRules;
    if (rules && typeof rules.layout === "function") {
      var outcome = rules.layout(diagram);
      if (!outcome || !outcome.ok) {
        var code = (outcome && outcome.code) || "invalid-diagram";
        var message = code === "duplicate-node-id" || code === "duplicate-edge-id"
          ? sdT("slides-diagrams-error-duplicate",
            "Diagram not saved: duplicate node or connector ID.")
          : (code === "dangling-edge"
            ? sdT("slides-diagrams-error-dangling",
              "Diagram not saved: a connector points to a missing node.")
            : sdT("slides-diagrams-error-invalid",
              "Diagram not saved: invalid node bounds, port or diagram version."));
        return { ok: false, code: code, message: message };
      }
      return { ok: true, scene: outcome.scene };
    }
    var ids = {};
    var nodes = Array.isArray(diagram.nodes) ? diagram.nodes : [];
    for (var i = 0; i < nodes.length; i++) {
      var id = nodes[i] && nodes[i].id;
      if (!id) return { ok: false, code: "invalid-node-id", message: "Node id is required." };
      if (ids[id]) return { ok: false, code: "duplicate-node-id", message: "Duplicate node id." };
      ids[id] = true;
    }
    var edges = Array.isArray(diagram.connectors) ? diagram.connectors : [];
    var edgeIds = {};
    for (var j = 0; j < edges.length; j++) {
      var edge = edges[j] || {};
      if (!edge.id || edgeIds[edge.id]) return { ok: false, code: "duplicate-edge-id", message: "Duplicate connector id." };
      edgeIds[edge.id] = true;
      if (!ids[edge.from] || !ids[edge.to]) return { ok: false, code: "dangling-edge", message: "Connector endpoint is missing." };
      if (edge.from === edge.to) return { ok: false, code: "self-loop", message: "Connector cannot join a node to itself." };
    }
    return { ok: true };
  },

  checkpoint: function () {
    this.init();
    this.undoStack.push(sdClone(this.state));
    if (this.undoStack.length > SD_UNDO_LIMIT) this.undoStack.shift();
    this.redoStack.length = 0;
  },

  _markDirty: function (key) {
    this._dirtySlides[String(key)] = true;
  },

  _markUnionDirty: function (before, after) {
    var keys = {};
    Object.keys((before && before.slides) || {}).forEach(function (key) { keys[key] = true; });
    Object.keys((after && after.slides) || {}).forEach(function (key) { keys[key] = true; });
    for (var key in keys) {
      if (Object.prototype.hasOwnProperty.call(keys, key)) this._markDirty(key);
    }
  },

  dirtyUpdates: function () {
    var self = this;
    var keys = Object.keys(this._dirtySlides).filter(function (key) {
      return /^-?\d+$/.test(key);
    }).sort(function (a, b) { return Number(a) - Number(b); });
    return keys.map(function (key) {
      var index = Number(key);
      var list = self.list(index).map(function (diagram) {
        return self.toServer(diagram, index);
      }).filter(function (diagram) { return !!diagram; });
      return { slide_index: index, diagrams: list };
    });
  },

  undo: function () {
    if (!this.undoStack.length) return false;
    var before = this.state;
    this.redoStack.push(sdClone(this.state));
    this.state = this.undoStack.pop();
    this.revision += 1;
    this._markUnionDirty(before, this.state);
    this.save();
    return true;
  },

  redo: function () {
    if (!this.redoStack.length) return false;
    var before = this.state;
    this.undoStack.push(sdClone(this.state));
    this.state = this.redoStack.pop();
    this.revision += 1;
    this._markUnionDirty(before, this.state);
    this.save();
    return true;
  },

  canUndo: function () { return this.undoStack.length > 0; },
  canRedo: function () { return this.redoStack.length > 0; },

  upsert: function (diagram) {
    if (!diagram) return null;
    var normalized = this.normalizeDiagram(diagram, diagram.slideIndex);
    var check = this.validate(normalized);
    if (!check.ok) {
      this.lastError = check;
      this.emit("error", check);
      return null;
    }
    this.checkpoint();
    var key = this.slideKey(normalized.slideIndex);
    var list = this.state.slides[key] || (this.state.slides[key] = []);
    var at = -1;
    for (var i = 0; i < list.length; i++) {
      if (list[i].id === normalized.id) { at = i; break; }
    }
    if (at >= 0) list[at] = normalized;
    else list.push(normalized);
    this._activeId = normalized.id;
    this.revision += 1;
    this._markDirty(key);
    this.save();
    return normalized;
  },

  remove: function (id, idx) {
    var key = this.slideKey(idx);
    var list = this.state.slides[key];
    if (!Array.isArray(list)) return;
    this.checkpoint();
    this.state.slides[key] = list.filter(function (diagram) { return diagram.id !== id; });
    if (this._activeId === id) this._activeId = null;
    this.revision += 1;
    this._markDirty(key);
    this.save();
  },

  setActive: function (id) {
    this._activeId = id || null;
    this.emit("active", this._activeId);
  },

  active: function () {
    var found = this._activeId ? this.get(this._activeId) : null;
    if (found) return found;
    var list = this.list();
    return list.length ? list[0] : null;
  },

  saveStatusText: function () {
    if (this.saveState === "saving") {
      return sdT("slides-diagrams-saving", "Saving diagram…");
    }
    if (this.saveState === "failed") {
      var code = this.lastError && this.lastError.code;
      var reason = (this.lastError && this.lastError.message) || code ||
        sdT("slides-diagrams-save-failed-reason", "try again");
      return sdT("slides-diagrams-save-failed",
        "Diagram not saved — your changes are still here. { $reason }", { reason: reason });
    }
    return sdT("slides-diagrams-saved-to-deck", "Saved with this presentation");
  },

  localBadge: function () {
    var badge = sdEl("span", "sl-diag-local-badge sl-diag-save-badge",
      this.saveStatusText(), "slides-diagrams-saved-to-deck");
    badge.setAttribute("data-diag-save-badge", "1");
    badge.setAttribute("data-i18n-title", "slides-diagrams-export-note");
    badge.setAttribute("title", sdT("slides-diagrams-export-note",
      "Exports as editable shapes and attached connectors (not SmartArt)."));
    badge.setAttribute("role", "status");
    badge.setAttribute("aria-live", "polite");
    return badge;
  }
};
