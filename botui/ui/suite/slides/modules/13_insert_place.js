"use strict";

var SlidesInsertPlace = {
  pendingImages: {},
  imageStoreKey: "slides_insert_image_extras",
  _cascade: 0,
};

SlidesInsertPlace.canvas = function () {
  if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
    var active = window.SlideCanvas.activeCanvas();
    if (active) return active;
  }
  return document.getElementById("slide-canvas");
};

SlidesInsertPlace.slide = function () {
  var canvas = this.canvas();
  return canvas ? (parseInt(canvas.dataset.slideId, 10) || 0) : 0;
};

SlidesInsertPlace.deck = function () {
  return typeof getSlidesPresentationId === "function"
    ? getSlidesPresentationId()
    : (window.__SLIDES_PRESENTATION_ID || "current");
};

SlidesInsertPlace.theme = function () {
  var T = window.GBIdentityTokens || {};
  var theme = {
    primary: T.color ? (T.color("accent") || "") : "",
    bg: T.color ? (T.color("surface") || T.color("paper") || "") : ""
  };
  var canvas = SlidesInsertPlace.canvas();
  if (canvas && canvas.dataset.bg) theme.bg = canvas.dataset.bg;
  var dot = document.querySelector(".sl-status-bar span span");
  if (dot && window.getComputedStyle) {
    var color = window.getComputedStyle(dot).color;
    if (color && color !== "rgba(0, 0, 0, 0)") theme.primary = color;
  }
  return theme;
};

SlidesInsertPlace.point = function (item, at) {
  if (at && isFinite(at.x) && isFinite(at.y)) return { x: Math.round(at.x), y: Math.round(at.y) };
  var w = item.w || 200;
  var h = item.h || 120;
  var sw = typeof SLIDE_W === "number" ? SLIDE_W : 960;
  var sh = typeof SLIDE_H === "number" ? SLIDE_H : 540;
  var n = (this._cascade = (this._cascade + 1) % 8);
  return {
    x: Math.max(0, Math.round((sw - w) / 2 - 40 + n * 16)),
    y: Math.max(0, Math.round((sh - h) / 2 - 30 + n * 14)),
  };
};

SlidesInsertPlace.ensureDeckSaved = function () {
  var local = false;
  try {
    if (typeof window.gbSlidesDeckIsLocal === "function") local = !!window.gbSlidesDeckIsLocal();
  } catch (e) { local = false; }
  var meta = typeof window.gbSlidesDeckMeta === "function" ? window.gbSlidesDeckMeta() : null;
  if (meta && meta.persisted === false) local = true;
  if (!local) return Promise.resolve({ ok: true });
  var ensure = (window.GBSlidesClose && typeof window.GBSlidesClose.ensurePersisted === "function")
    ? window.GBSlidesClose.ensurePersisted
    : (typeof window.gbSlidesEnsurePersisted === "function" ? window.gbSlidesEnsurePersisted : null);
  if (typeof ensure !== "function") return Promise.resolve({ ok: true });
  return Promise.resolve(ensure({ purpose: "insert" })).then(function (result) {
    if (!result || !result.ok) {
      var reason = result && result.reason;
      var message = (result && result.message) || (reason === "cancelled"
        ? siT("slides-insert-save-first", "Save the presentation to insert this item.")
        : siT("slides-insert-save-failed", "Could not save the presentation before inserting."));
      var error = new Error(message);
      error.cancelled = reason === "cancelled";
      throw error;
    }
    return result;
  });
};

SlidesInsertPlace.post = function (path, payload) {
  var self = this || SlidesInsertPlace;
  return SlidesInsertPlace.ensureDeckSaved().then(function () {
    if (payload && Object.prototype.hasOwnProperty.call(payload, "presentation_id")) {
      payload.presentation_id = self.deck();
    }
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (typeof slidesCsrfHeaders === "function") headers = slidesCsrfHeaders(headers);
    return fetch(path, {
      method: "POST",
      headers: headers,
      credentials: "same-origin",
      body: JSON.stringify(payload),
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json().catch(function () { return {}; });
    });
  });
};

SlidesInsertPlace.refresh = function (index) {
  if (typeof refreshSlideView === "function") refreshSlideView(index);
};

SlidesInsertPlace.newId = function () {
  return "el_" + Date.now() + "_" + Math.random().toString(36).slice(2, 6);
};

SlidesInsertPlace.typeOf = function (item) {
  if (item.kind === "image") return "image";
  if (item.kind === "video") return "video";
  if (item.kind === "chart") return "chart";
  if (item.kind === "table") return "table";
  if (item.kind === "shape" || item.kind === "diagram") return "shape";
  return "text";
};

SlidesInsertPlace.fieldValue = function (item) {
  switch (item.field) {
    case "slide-number": return String(this.slide() + 1);
    case "date": return typeof window.gbFormatDate === "function" ? window.gbFormatDate(new Date()) : "";
    default: return siT(item.valueKey, item.fallback);
  }
};

SlidesInsertPlace.payload = function (item, options, at, overrides) {
  var theme = this.theme();
  var point = this.point(item, at);
  var payload = {
    presentation_id: this.deck(),
    slide_index: this.slide(),
    slide_id: String(this.slide()),
    element_id: this.newId(),
    element_type: this.typeOf(item),
    x: point.x,
    y: point.y,
    width: options.width || item.w || 200,
    height: options.height || item.h || 120,
    rotation: 0,
  };
  var text = "";
  if (item.kind === "text") text = options.text != null ? String(options.text) : "";
  else if (item.kind === "icon") text = options.text || siT(item.key, item.fallback);
  else if (item.kind === "equation") text = siT(item.formulaKey, item.formula);
  else if (item.kind === "field") text = this.fieldValue(item);
  else if (item.kind === "shape") text = options.text || "";
  if (text || item.kind === "text") payload.text = text;
  if (item.fontSize) payload.font_size = item.fontSize;
  if (item.weight) payload.font_weight = item.weight;
  if (item.style === "italic") payload.font_style = "italic";
  if (item.mono) payload.font_family = "monospace";
  if (item.shapeType) payload.shape_type = item.shapeType;
  if (item.kind === "shape" || item.kind === "diagram" || item.kind === "icon") {
    payload.fill = theme.primary;
    payload.color = "var(--id-surface-solid)";
  }
  if (item.kind === "chart") {
    payload.chart_type = item.chartType || "bar";
    payload.data = JSON.stringify({
      labels: ["A", "B", "C"],
      datasets: [{ label: "", data: [1, 2, 3], color: theme.primary }],
    });
  }
  if (item.kind === "table") {
    payload.rows = options.rows || 3;
    payload.cols = options.cols || 3;
  }
  if (item.kind === "image") {
    payload.src = options.src || "";
    payload.alt = options.alt || "";
    payload.fit = options.fit || "contain";
    if (payload.src) {
      this.pendingImages[payload.element_id] = { alt: payload.alt, fit: payload.fit };
      this.rememberImage(payload.element_id, payload.alt, payload.fit);
    }
  }
  return Object.assign(payload, overrides || {});
};

SlidesInsertPlace.rememberImage = function (id, alt, fit) {
  var all = {};
  try { all = gbStoreGet(this.imageStoreKey, {}) || {}; } catch (e) { all = {}; }
  all[id] = { alt: alt || "", fit: fit || "contain" };
  try { window.localStorage.setItem(this.imageStoreKey, JSON.stringify(all)); } catch (e) {   }
};

SlidesInsertPlace.applyImageExtras = function () {
  var ids = Object.keys(this.pendingImages).concat(Object.keys(this.readImages()));
  var seen = {};
  ids.forEach(function (id) {
    if (seen[id]) return;
    seen[id] = true;
    var extra = SlidesInsertPlace.pendingImages[id] || SlidesInsertPlace.readImages()[id];
    if (!extra) return;
    var img = (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function"
      ? window.SlideCanvas.elementById(id)
      : document.querySelector('#slide-canvas [data-id="' + id + '"]'));
    img = img && img.tagName === "IMG" ? img : (img ? img.querySelector("img") : null);
    if (!img) return;
    img.setAttribute("alt", extra.alt || "");
    var fit = extra.fit || "contain";
    img.style.objectFit = fit === "contain" ? "contain" : "cover";
    img.style.objectPosition = "center";
    img.style.transform = fit === "crop" ? "scale(1.18)" : "none";
    img.style.transformOrigin = "center";
  });
};

SlidesInsertPlace.readImages = function () {
  try { return gbStoreGet(this.imageStoreKey, {}) || {}; }
  catch (e) { return {}; }
};

SlidesInsertPlace.diagram = function (item, options, at) {
  var kind = item.diagram;
  var layouts = {
    flow: [[0, 0], [210, 0], [420, 0]],
    timeline: [[0, 60], [180, 60], [360, 60]],
    org: [[200, 0], [40, 130], [360, 130]],
    mindmap: [[220, 80], [0, 0], [0, 160], [440, 0], [440, 160]],
  };
  var cells = layouts[kind] || layouts.flow;
  var origin = this.point(item, at);
  var self = this;
  return cells.map(function (cell, index) {
    var chip = { w: 150, h: 80, kind: "shape" };
    return self.post("/api/slides/element/add", self.payload(chip, {
      text: siT("slides-insert-diagram-step", "Step {n}", { n: index + 1 }),
    }, { x: origin.x + cell[0], y: origin.y + cell[1] }, {
      element_type: "shape",
      shape_type: kind === "timeline" && index === 0 ? "circle" : "rounded",
      width: 150,
      height: 80,
    }));
  });
};

SlidesInsertPlace.resolveDrive = function (path) {
  if (!path) return Promise.resolve("");
  if (/^https?:\/\//i.test(path)) return Promise.resolve(path);
  var headers = { "Content-Type": "application/json" };
  var security = window.GBSecurity;
  if (security && typeof security.buildAuthHeaders === "function") {
    headers = security.buildAuthHeaders(headers);
  }
  var scope = "user";
  try { scope = window.sessionStorage.getItem("drive-scope") || "user"; } catch (e) {   }
  return fetch("/api/files/share-link", {
    method: "POST",
    headers: headers,
    credentials: "same-origin",
    body: JSON.stringify({ bucket: "", path: path, scope: scope }),
  }).then(function (response) {
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response.json();
  }).then(function (data) {
    var url = String((data && data.url) || "");
    if (!url) return "";
    return /^https?:\/\//i.test(url) ? url : window.location.origin + url;
  });
};

SlidesInsertPlace.reuseItems = function () {
  var self = this;
  return fetch("/api/slides/load?id=" + encodeURIComponent(this.deck()), {
    headers: { Accept: "application/json" },
    credentials: "same-origin",
  }).then(function (response) {
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response.json();
  }).then(function (deck) {
    var items = [];
    (deck && deck.slides || []).forEach(function (slide, index) {
      (slide.elements || []).forEach(function (element, at) {
        items.push({
          id: "reuse-" + index + "-" + at,
          category: "reuse",
          key: "slides-insert-reuse-item",
          fallback: "Reuse element",
          kind: "reuse",
          keywords: "reuse copy " + (element.element_type || ""),
          glyph: element.element_type || "text",
          source: element,
          slideNumber: index + 1,
          labelSuffix: (siT("slides-insert-reuse-slide", "Slide {n}", { n: index + 1 })),
        });
      });
    });
    return items;
  });
};

SlidesInsertPlace.reusePayload = function (item, at) {
  var source = item.source || {};
  var content = source.content || {};
  var style = source.style || {};
  var overrides = {
    element_type: source.element_type || "text",
    text: content.text || "",
    src: content.src || "",
    shape_type: content.shape_type || "",
    fill: style.fill || "",
    color: style.color || "",
    font_size: style.font_size || 0,
  };
  if (content.chart_data) {
    overrides.chart_type = content.chart_data.chart_type || "bar";
    overrides.data = JSON.stringify(content.chart_data);
  }
  if (content.table_data) {
    overrides.rows = content.table_data.rows || 3;
    overrides.cols = content.table_data.cols || 3;
    overrides.headers = (content.table_data.cells || [])
      .map(function (row) { return row[0] && row[0].content || ""; })
      .filter(Boolean).join(",");
  }
  return this.payload({ w: source.width || 200, h: source.height || 120, kind: "reuse" }, {}, at, overrides);
};

SlidesInsertPlace.videoMime = function (src) {
  var clean = String(src || "").split(/[?#]/)[0].toLowerCase();
  if (/\.webm$/.test(clean)) return "video/webm";
  if (/\.ogv$/.test(clean)) return "video/ogg";
  if (/\.m4v$/.test(clean)) return "video/x-m4v";
  if (/\.mov$/.test(clean)) return "video/quicktime";
  return "video/mp4";
};

// #3810 — a video is not a SlideElement: the deck stores it in the slide
// media list, so it posts media_type "video" (never element_type "image").
SlidesInsertPlace.videoPayload = function (item, options, at) {
  var point = this.point(item, at);
  return {
    presentation_id: this.deck(),
    slide_index: this.slide(),
    media: {
      id: this.newId(),
      media_type: "video",
      mime: this.videoMime(options.src),
      src: options.src || "",
      poster: null,
      autoplay: false,
      loop_playback: false,
      muted: false,
      controls: true,
      start_time: null,
      end_time: null,
      volume: null,
      x: point.x,
      y: point.y,
      width: item.w || 480,
      height: item.h || 270,
    },
  };
};

SlidesInsertPlace.placeVideo = function (item, options, at) {
  var self = this;
  var add = function () {
    if (!/\.(mp4|m4v|webm|mov|ogv)(?:[?#].*)?$/i.test(String(options.src || "").trim())) {
      return Promise.reject(new Error(siT("slides-insert-video-unsupported", "This link is not a supported video. Use MP4, WebM or MOV.")));
    }
    return self.post("/api/slides/media", self.videoPayload(item, options, at))
      .then(function () { self.refresh(); });
  };
  if (!options.src && options.drivePath) {
    return this.resolveDrive(options.drivePath).then(function (url) {
      if (!url) throw new Error(siT("slides-insert-video-unsupported", "This link is not a supported video. Use MP4, WebM or MOV."));
      options.src = url;
      return add();
    });
  }
  return add();
};

SlidesInsertPlace.place = function (item, options, at) {
  options = options || {};
  var self = this;
  if (item.kind === "layout") {
    var at = this.slide() + 1;
    var body = {
      presentation_id: this.deck(),
      layout: item.layout || "content",
      position: at,
    };
    if (Object.prototype.hasOwnProperty.call(options, "title") && options.title !== undefined) {
      body.title = String(options.title == null ? "" : options.title).trim();
    }
    if (Object.prototype.hasOwnProperty.call(options, "body") && options.body !== undefined) {
      body.body = String(options.body == null ? "" : options.body).trim();
    }
    return this.post("/api/slides/slide/add", body).then(function (saved) {
      // #3210 — the new slide shifts every anchor after it (undo entries
      // recorded on a later slide must follow it, not keep a stale index).
      if (window.SlidesAnchors) window.SlidesAnchors.shift("insertSpace", at);
      if (typeof siInsertRecordUndo === "function") {
        siInsertRecordUndo({ type: "slide", position: at, deck: body.presentation_id });
      }
      self.refresh(at);
      if (typeof siInsertFocusAfterRefresh === "function") {
        siInsertFocusAfterRefresh(at, "title", "");
      }
      return saved;
    });
  }
  if (item.kind === "reuse") {
    return this.post("/api/slides/element/add", this.reusePayload(item, at))
      .then(function () { self.refresh(); });
  }
  if (item.kind === "diagram") {
    return Promise.all(this.diagram(item, options, at)).then(function () { self.refresh(); });
  }
  if (item.kind === "video") return this.placeVideo(item, options, at);
  if (item.kind === "image") {
    if (!window.SlidesPicturePlacement) return Promise.reject(new Error(siT("slides-stm-status-failed", "Could not save; change kept locally.")));
    return window.SlidesPicturePlacement.place(item, options, at);
  }
  var src = options.src || "";
  if (options.drivePath && !src) {
    return this.resolveDrive(options.drivePath).then(function (url) {
      if (!url) throw new Error(siT("slides-insert-drive-link-failed", "Could not create a Drive link for this file."));
      options.src = url;
      return self.placeSingle(item, options, at);
    });
  }
  return this.placeSingle(item, options, at);
};

SlidesInsertPlace.placeSingle = function (item, options, at) {
  var self = this;
  var payload = this.payload(item, options, at);
  return this.post("/api/slides/element/add", payload)
    .then(function (saved) {
      if (typeof siInsertRecordUndo === "function") {
        siInsertRecordUndo({
          type: "element", elementId: payload.element_id,
          slideIndex: payload.slide_index, deck: payload.presentation_id,
        });
      }
      self.refresh();
      if (item.kind === "text" && typeof siInsertFocusAfterRefresh === "function") {
        siInsertFocusAfterRefresh(payload.slide_index, "text", payload.element_id);
      }
      return saved;
    });
};

// #4196 — small wrappers keep the insertion undo/focus tool available from
// the placement module (including to tests and other slides lanes).
SlidesInsertPlace.clearUndo = function () {
  if (typeof siInsertClearUndo === "function") siInsertClearUndo();
};
SlidesInsertPlace.recordInsertion = function (action) {
  if (typeof siInsertRecordUndo === "function") siInsertRecordUndo(action);
};
SlidesInsertPlace.canUndoInsert = function () {
  return typeof siInsertCanUndo === "function" && siInsertCanUndo();
};
SlidesInsertPlace.undoLast = function () {
  return typeof siInsertUndoLast === "function" ? siInsertUndoLast() : Promise.resolve(false);
};
SlidesInsertPlace.focusCaret = function (role, elementId, slideIndex) {
  return typeof siInsertFocusCaret === "function" ? siInsertFocusCaret(role, elementId, slideIndex) : false;
};
SlidesInsertPlace.applyPendingFocus = function () {
  return typeof siInsertApplyPendingFocus === "function" ? siInsertApplyPendingFocus() : false;
};
SlidesInsertPlace.armTextBox = function (item, options) {
  return typeof siInsertArmTextBox === "function" ? siInsertArmTextBox(item, options) : false;
};
