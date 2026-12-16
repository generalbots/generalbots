"use strict";
/*
 * Slides preview/recovery bridge for #3607.
 *
 * A slides step is either a style change or an element deletion. This module
 * peeks the next own action, reads the element it targets *today* (slide
 * anchor), and reports which values would be restored or which peer edit
 * blocks the step. `09_undo.js` keeps owning the actual inverse write; the
 * dialog here only appears when the outcome is not a clean, obvious undo.
 */
(function (window) {
  var api = window.SlidesUndo;
  var preview = window.GBUndoPreview;
  if (!api || !preview || typeof api.peekAction !== "function") return;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    return fallback || key;
  }

  function findElement(action) {
    var id = action && action.elementId;
    if (!id) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      var resolved = window.SlideCanvas.elementById(id);
      if (resolved) return resolved;
    }
    var escaped = window.CSS && typeof window.CSS.escape === "function"
      ? window.CSS.escape(String(id)) : String(id).replace(/"/g, '\\"');
    return document.querySelector('#slide-canvas [data-id="' + escaped + '"]') ||
      document.querySelector('#slide-canvas [data-id="' + String(id).replace(/"/g, '\\"') + '"]');
  }

  function rgbToHex(rgb) {
    if (!rgb) return "";
    var match = String(rgb).match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/i);
    if (!match) return String(rgb);
    function hex(n) {
      n = Math.max(0, Math.min(255, parseInt(n, 10) || 0));
      return ("0" + n.toString(16)).slice(-2);
    }
    return "#" + hex(match[1]) + hex(match[2]) + hex(match[3]);
  }

  function norm(value) {
    if (value === null || value === undefined) return "";
    var text = String(value).trim();
    if (/^rgba?\(/i.test(text) || /^#[0-9a-f]{3,8}$/i.test(text)) return rgbToHex(text).toLowerCase();
    return text;
  }

  function readStyle(el, keys) {
    var out = {};
    keys.forEach(function (key) {
      if (key === "font_weight") out.font_weight = el.style.fontWeight || "normal";
      else if (key === "font_style") out.font_style = el.style.fontStyle || "normal";
      else if (key === "text_align") out.text_align = el.style.textAlign || "left";
      else if (key === "color") out.color = el.style.color || "";
      else if (key === "fill") out.fill = el.style.background || "";
      else if (key === "font_size") {
        var size = parseFloat(el.style.fontSize);
        out.font_size = isFinite(size) ? size : null;
      } else if (key === "font_family") out.font_family = el.style.fontFamily || "";
    });
    return out;
  }

  function sameStyle(actual, expected) {
    var keys = Object.keys(expected || {});
    for (var i = 0; i < keys.length; i++) {
      if (norm(actual[keys[i]]) !== norm(expected[keys[i]])) return false;
    }
    return true;
  }

  function styleText(style) {
    var keys = Object.keys(style || {});
    var parts = [];
    for (var i = 0; i < keys.length; i++) {
      parts.push(keys[i] + ": " + String(style[keys[i]]));
    }
    return parts.join(", ");
  }

  function describe(action) {
    var scope = window.SlidesAnchors;
    var status = null;
    if (scope && typeof scope.blockedReason === "function") {
      status = scope.blockedReason(action, findElement);
    }
    var slide = scope && typeof scope.targetSlide === "function"
      ? scope.targetSlide(action)
      : (typeof action.slideIndex === "number" ? action.slideIndex : 0);
    return {
      label: action.elementId || t("collab-undo-element", "element"),
      destination: t("collab-undo-slide", "Slide { $index }", { index: (Number(slide) || 0) + 1 }),
      status: status === "orphaned" ? "gone" : (status || "live"),
    };
  }

  function probe(action, direction) {
    if (action.type === "delete") {
      var target = findElement(action);
      if (direction === "redo" && target && action.outerHTML &&
        String(target.outerHTML) !== String(action.outerHTML)) {
        return { state: "conflict", conflict: true, current: action.outerHTML };
      }
      return { state: "live", current: target ? String(target.outerHTML || "") : "" };
    }
    if (action.type !== "style") return { state: "live" };
    var el = findElement(action);
    if (!el) return { state: "gone", current: "" };
    var expected = direction === "redo" ? action.before : action.after;
    var current = readStyle(el, Object.keys(expected || {}));
    if (!sameStyle(current, expected)) {
      return { state: "conflict", conflict: true, current: styleText(current) };
    }
    return { state: "live", current: styleText(current) };
  }

  function previewFor(direction) {
    var action = api.peekAction(direction);
    if (!action) return preview.emptyPlan(direction);
    var before = action.type === "delete" ? t("collab-undo-present", "present") : styleText(action.before);
    var after = action.type === "delete" ? t("collab-undo-deleted", "deleted") : styleText(action.after);
    var record = {
      author: action.author,
      label: action.label || t("collab-undo-element-change", "Element change"),
      timestamp: action.timestamp,
      changes: [{ key: action.elementId, before: before, after: after }],
    };
    return preview.buildPlan(
      window.GBUndoEngine,
      record,
      direction,
      function () { return describe(action); },
      api.me ? api.me() : undefined,
      function (change, dir) { return probe(action, dir); }
    );
  }

  function decorate() {
    preview.decorate(document.getElementById("slidesUndoBtn"), previewFor("undo"), "undo");
    preview.decorate(document.getElementById("slidesRedoBtn"), previewFor("redo"), "redo");
  }

  function run(direction, force) {
    var action = api.peekAction(direction);
    var plan = previewFor(direction);
    if (!force && plan.needsReview) {
      return preview.review(plan, {
        app: "slides",
        onConfirm: function () { run(direction, true); },
      });
    }
    var result = direction === "redo" ? originalRedo() : originalUndo();
    if (result === false && action && api.peekAction(direction) !== action) {
      api.restoreAction(direction, action);
      api.updateButtons();
    }
    return result;
  }

  var originalUndo = api.undo;
  var originalRedo = api.redo;
  var originalUpdate = api.updateButtons;

  api.preview = previewFor;
  api.undo = function () { return run("undo", false); };
  api.redo = function () { return run("redo", false); };
  api.updateButtons = function () {
    originalUpdate();
    decorate();
  };

  window.SlidesUndoPreview = { preview: previewFor, decorate: decorate };
  setTimeout(decorate, 0);
})(typeof window !== "undefined" ? window : globalThis);
