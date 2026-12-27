"use strict";
// #3713 — the quality review used to run over layout and brand state only, so
// real deck copy and media were never examined: findings only appeared when a
// test supplied `content`. This module reads the rendered deck (thumbnail rail
// plus the live canvas), picks the master layout each slide's boxes match, and
// maps text elements and images back to placeholder roles so
// `buildReviewPanel` reviews the deck that is on screen.
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var TEXT_ROLES = ["title", "subtitle", "body", "date", "footer", "number"];
  var MIN_SCORE = 0.2;

  function attr(node, name) {
    return node && typeof node.getAttribute === "function" ? node.getAttribute(name) : null;
  }
  function list(root, selector) {
    return root && typeof root.querySelectorAll === "function"
      ? Array.prototype.slice.call(root.querySelectorAll(selector)) : [];
  }
  function num(value) {
    var parsed = parseFloat(String(value == null ? "" : value));
    return isFinite(parsed) ? parsed : 0;
  }
  function px(style, key) { return num(style && style[key]); }

  function boxOf(el) {
    var style = el.style || {};
    return { x: px(style, "left"), y: px(style, "top"), w: px(style, "width"), h: px(style, "height") };
  }
  function placeholderBox(g) {
    return { x: num(g.x), y: num(g.y), w: num(g.w), h: num(g.h) };
  }
  function area(box) { return Math.max(0, box.w) * Math.max(0, box.h); }
  function overlap(a, b) {
    var w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
    var h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
    return w > 0 && h > 0 ? w * h : 0;
  }
  function iou(a, b) {
    var shared = overlap(a, b);
    if (!shared) return 0;
    var union = area(a) + area(b) - shared;
    return union > 0 ? shared / union : 0;
  }

  function fontSize(el) {
    var size = px(el.style, "fontSize");
    return size > 0 ? size : 18;
  }

  function rolesOf(layout) {
    return Object.keys((layout && layout.placeholders) || {}).filter(function (role) {
      return TEXT_ROLES.indexOf(role) >= 0;
    });
  }

  // Which shipped layout do this slide's element boxes belong to? Derived from
  // geometry because state.slides carries no layoutId until the masters panel
  // applies one, while the server-rendered deck already has real boxes.
  function bestLayout(state, boxes) {
    if (!boxes.length) return null;
    var best = null;
    var bestScore = MIN_SCORE;
    (state.layouts || []).forEach(function (layout) {
      var used = {};
      var total = 0;
      boxes.forEach(function (box) {
        var score = 0;
        var match = null;
        rolesOf(layout).forEach(function (role) {
          if (used[role]) return;
          var value = iou(box, placeholderBox(layout.placeholders[role]));
          if (value > score) { score = value; match = role; }
        });
        if (match) { used[match] = true; total += score; }
      });
      var average = total / boxes.length;
      if (average > bestScore) { bestScore = average; best = layout; }
    });
    return best;
  }

  function roleFor(layout, el) {
    var explicit = attr(el, "data-role");
    if (explicit && TEXT_ROLES.indexOf(explicit) >= 0) return explicit;
    var box = boxOf(el);
    var best = null;
    var bestScore = MIN_SCORE;
    rolesOf(layout).forEach(function (role) {
      var score = iou(box, placeholderBox(layout.placeholders[role]));
      if (score > bestScore) { bestScore = score; best = role; }
    });
    if (best) return best;
    if (el.querySelector && el.querySelector("h1,h2,h3")) return "title";
    return fontSize(el) >= 32 ? "title" : "body";
  }

  function textValue(el) {
    var text = String(el.textContent == null ? "" : el.textContent).trim();
    if (!text) return null;
    return { text: text, fontSize: fontSize(el) };
  }

  function imageValue(el) {
    var img = el.tagName === "IMG" ? el : (el.querySelector ? el.querySelector("img") : null);
    if (!img) return null;
    var src = attr(img, "src") || "";
    if (!src) return null;
    var failed = img.complete === true && img.naturalWidth === 0;
    return { src: src, missing: failed };
  }

  function put(values, role, value) {
    var current = values[role];
    if (!current) { values[role] = value; return; }
    if (typeof value.text === "string" && typeof current.text === "string") {
      current.text = current.text + "\n" + value.text;
      current.fontSize = Math.min(current.fontSize, value.fontSize);
    }
  }

  function textElements(node) {
    return list(node, ".sl-element").filter(function (el) {
      var type = String(attr(el, "data-type") || "").toLowerCase();
      return type === "text" || type === "title" || type === "subtitle" || type === "body";
    });
  }

  function valuesOf(state, node) {
    var texts = textElements(node);
    var boxes = texts.map(boxOf).filter(function (box) { return area(box) > 0; });
    var layout = bestLayout(state, boxes);
    var values = {};
    texts.forEach(function (el) {
      var value = textValue(el);
      if (value) put(values, roleFor(layout, el), value);
    });
    list(node, ".sl-element").forEach(function (el) {
      if (String(attr(el, "data-type") || "").toLowerCase() !== "image") return;
      var image = imageValue(el);
      if (image) put(values, "picture", image);
    });
    list(node, "img.sl-media").forEach(function (img) {
      var media = imageValue(img);
      if (media) put(values, "picture", media);
    });
    return { values: values, layoutId: layout ? layout.id : null };
  }

  function deckNodes() {
    var out = [];
    var host = document.getElementById ? document.getElementById("sidebar-thumbs") : null;
    if (host) {
      var W = window.GBSlidesThumbWindow;
      var thumbs = W && typeof W.nodes === "function"
        ? W.nodes(host, ".sl-thumb") : list(host, ".sl-thumb");
      thumbs.forEach(function (thumb, position) {
        var raw = attr(thumb, "data-index");
        if (raw === null || raw === "") raw = attr(thumb, "data-slide");
        var index = parseInt(raw, 10);
        out.push({ index: isFinite(index) && index >= 0 ? index : position, node: thumb });
      });
    }
    var canvas = (document.getElementById && document.getElementById("slide-canvas")) ||
      (document.querySelector ? document.querySelector(".sl-canvas") : null);
    if (canvas) {
      var current = parseInt(attr(canvas, "data-slide-id"), 10);
      if (!isFinite(current) || current < 0) current = 0;
      var replaced = false;
      out.forEach(function (entry) {
        if (entry.index === current) { entry.node = canvas; replaced = true; }
      });
      if (!replaced && !out.length) out.push({ index: current, node: canvas });
    }
    return out;
  }

  // Returns the `content` map `M.review` already understands:
  // { "<slideKey>": { layoutId, title: { text, fontSize }, picture: { src, missing } } }
  // `media` stays null: the review must not treat the in-use images as the
  // list of available assets, or every slide image would pass unchecked.
  M.reviewContent = function (state) {
    state = state || M.init();
    var content = {};
    deckNodes().forEach(function (entry) {
      var found = valuesOf(state, entry.node);
      if (!Object.keys(found.values).length) return;
      found.values.layoutId = found.layoutId;
      content[M.slideKeyAt(state, entry.index)] = found.values;
    });
    return { content: content, media: null };
  };

})(typeof window !== "undefined" ? window : globalThis);
