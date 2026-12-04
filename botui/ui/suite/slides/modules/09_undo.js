"use strict";
(function () {
  var undoStack = [];
  var redoStack = [];
  var MAX = 100;
  var applying = false;

  // Per-author undo (#3210): entries are stamped with the collaboration
  // identity, and an undo only proceeds while the element still shows the
  // style/value this author set — a peer's newer edit is never reverted.
  function me() {
    try {
      if (window.GBCollab && window.GBCollab.getUser) {
        var user = window.GBCollab.getUser();
        if (user && user.id) return String(user.id);
      }
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slides-undo:me");
    }
    return "local";
  }

  function popMine(stack) {
    var who = me();
    for (var i = stack.length - 1; i >= 0; i--) {
      if (!stack[i].author || stack[i].author === who) return stack.splice(i, 1)[0];
    }
    return null;
  }

  function norm(value) {
    if (value === null || value === undefined) return "";
    var text = String(value).trim();
    if (/^rgba?\(/i.test(text) || /^#[0-9a-f]{3,8}$/i.test(text)) return rgbToHex(text).toLowerCase();
    return text;
  }

  function sameStyle(actual, expected) {
    var keys = Object.keys(expected || {});
    for (var i = 0; i < keys.length; i++) {
      if (norm((actual || {})[keys[i]]) !== norm(expected[keys[i]])) return false;
    }
    return true;
  }

  /** True while the element still shows exactly what this author last set. */
  function stillMine(action, expected) {
    var el = findElement(action.elementId);
    if (!el) return false;
    return sameStyle(readStyle(el, Object.keys(expected || {})), expected);
  }

  function slidesEngine() {
    var engine = window.GBUndoEngine;
    if (!engine || typeof engine.configure !== "function" || typeof engine.enqueue !== "function") return null;
    var who = me();
    if (who !== "local" && typeof engine.actor === "function" && engine.actor() === "local") {
      engine.setActor(who);
    }
    engine.configure({
      actor: who,
      app: "slides",
      persist: function (key, value) {
        var parts = String(key).split(":");
        var style = {};
        try { style = JSON.parse(value); } catch (_) { return null; }
        return fetch("/api/slides/element/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            presentation_id: getDeckId(),
            slide_index: parseInt(parts[0], 10) || 0,
            element_id: parts.slice(1, -1).join(":"),
            style: style
          })
        }).then(function (r) { return r.ok ? true : Promise.reject(new Error("slides persist " + r.status)); });
      }
    });
    return engine;
  }

  function queueStyle(elementId, slideIndex, style) {
    var engine = slidesEngine();
    if (!engine) return;
    engine.enqueue(slideIndex + ":" + elementId + ":style", JSON.stringify(style || {}));
    engine.setOnline(false);
  }

  function getDeckId() {
    return (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "current";
  }
  function getSlideIndex() {
    var canvas = document.getElementById("slide-canvas");
    return canvas ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
  }
  function findElement(id) {
    if (!id) return null;
    return document.querySelector('#slide-canvas [data-id="' + CSS.escape(String(id)) + '"]') ||
      document.querySelector('#slide-canvas [data-id="' + String(id).replace(/"/g, '\\"') + '"]');
  }
  function updateButtons() {
    var u = document.getElementById("slidesUndoBtn");
    var r = document.getElementById("slidesRedoBtn");
    if (u) {
      u.disabled = undoStack.length === 0 || applying;
      u.setAttribute("aria-disabled", u.disabled ? "true" : "false");
    }
    if (r) {
      r.disabled = redoStack.length === 0 || applying;
      r.setAttribute("aria-disabled", r.disabled ? "true" : "false");
    }
  }
  function push(action) {
    if (applying || !action) return;
    if (!action.author) action.author = me();
    if (action.author !== me()) return;
    undoStack.push(action);
    if (undoStack.length > MAX) undoStack.shift();
    redoStack.length = 0;
    updateButtons();
  }

  function applyLocalStyle(el, style) {
    if (!el || !style) return;
    if (Object.prototype.hasOwnProperty.call(style, "font_weight")) el.style.fontWeight = style.font_weight || "";
    if (Object.prototype.hasOwnProperty.call(style, "font_style")) el.style.fontStyle = style.font_style || "";
    if (Object.prototype.hasOwnProperty.call(style, "text_align")) el.style.textAlign = style.text_align || "";
    if (Object.prototype.hasOwnProperty.call(style, "color")) el.style.color = style.color || "";
    if (Object.prototype.hasOwnProperty.call(style, "fill")) el.style.background = style.fill || "";
    if (Object.prototype.hasOwnProperty.call(style, "font_size")) {
      el.style.fontSize = (style.font_size === null || style.font_size === undefined || style.font_size === "") ? "" : (style.font_size + "px");
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_family")) {
      el.style.fontFamily = style.font_family || "";
    }
  }
  function readStyle(el, keys) {
    var out = {};
    keys.forEach(function (k) {
      if (k === "font_weight") out.font_weight = el.style.fontWeight || "normal";
      else if (k === "font_style") out.font_style = el.style.fontStyle || "normal";
      else if (k === "text_align") out.text_align = el.style.textAlign || "left";
      else if (k === "color") out.color = el.style.color || "";
      else if (k === "fill") out.fill = el.style.background || "";
      else if (k === "font_size") {
        var v = parseFloat(el.style.fontSize);
        out.font_size = isFinite(v) ? v : null;
      } else if (k === "font_family") {
        out.font_family = el.style.fontFamily || "";
      }
    });
    return out;
  }
  function persistStyle(el, style) {
    if (!el) return Promise.resolve();
    return fetch("/api/slides/element/update", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        presentation_id: getDeckId(),
        slide_index: getSlideIndex(),
        element_id: el.dataset.id,
        style: style
      })
    }).catch(function (err) {
      console.warn("[slides-undo] failed to persist style update", err);
      queueStyle(el.dataset.id, getSlideIndex(), style);
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
          typeof gbT === "function" ? gbT("collab-offline-queued", "Offline — the change will sync when you reconnect") : "Offline — the change will sync when you reconnect",
          "warning"
        );
      }
    });
  }

  function rgbToHex(rgb) {
    if (!rgb) return "";
    var m = String(rgb).match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/i);
    if (!m) return String(rgb);
    function h(n){ n = Math.max(0, Math.min(255, parseInt(n,10)||0)); return ("0"+n.toString(16)).slice(-2); }
    return "#" + h(m[1]) + h(m[2]) + h(m[3]);
  }
  function styleFromElement(el) {
    var style = {};
    if (el.style.fontWeight) style.font_weight = el.style.fontWeight;
    if (el.style.fontStyle) style.font_style = el.style.fontStyle;
    if (el.style.textAlign) style.text_align = el.style.textAlign;
    if (el.style.color) style.color = rgbToHex(el.style.color) || el.style.color;
    if (el.style.background || el.style.backgroundColor) style.fill = rgbToHex(el.style.backgroundColor || el.style.background) || (el.style.backgroundColor || el.style.background);
    var fs = parseFloat(el.style.fontSize);
    if (isFinite(fs)) style.font_size = fs;
    var ff = el.style.fontFamily;
    if (ff) style.font_family = ff.replace(/["']/g, "");
    return style;
  }
  function contentFromElement(el) {
    var type = el.dataset.type || "text";
    var content = {};
    if (type === "text" || type === "title") {
      var t = el.querySelector("p, h1, h2, h3");
      content.text = (t ? t.textContent : el.textContent) || "";
      if (t) content.html = t.innerHTML;
    } else if (type === "shape") {
      content.shape_type = (el.dataset.shapeType || el.getAttribute("data-shape-type") || "rectangle");
    } else if (type === "image") {
      var img = el.querySelector("img");
      if (img) content.src = img.getAttribute("src") || "";
    }
    return content;
  }
  function buildAddPayload(el, slideIndex) {
    var type = el.dataset.type || "shape";
    var payload = {
      presentation_id: getDeckId(),
      slide_index: slideIndex,
      element: {
        id: el.dataset.id,
        element_type: type,
        x: parseFloat(el.style.left) || 0,
        y: parseFloat(el.style.top) || 0,
        width: parseFloat(el.style.width) || el.offsetWidth || 120,
        height: parseFloat(el.style.height) || el.offsetHeight || 80,
        rotation: parseFloat(el.dataset.rotation || "0") || 0,
        content: contentFromElement(el),
        style: styleFromElement(el),
        animations: [],
        z_index: parseInt(el.style.zIndex, 10) || 0,
        locked: false
      }
    };
    payload.element_id = el.dataset.id;
    payload.element_type = type;
    payload.x = payload.element.x; payload.y = payload.element.y;
    payload.width = payload.element.width; payload.height = payload.element.height;
    payload.rotation = payload.element.rotation;
    if (payload.element.content.text) payload.text = payload.element.content.text;
    if (payload.element.content.shape_type) payload.shape_type = payload.element.content.shape_type;
    if (payload.element.content.src) payload.src = payload.element.content.src;
    return payload;
  }

  async function applyStyleAction(action, expected) {
    var el = findElement(action.elementId);
    if (!el) return false;
    // Guard: another author already changed this element — keep their value.
    if (expected && !stillMine(action, expected)) {
      notifySkipped();
      return false;
    }
    applyLocalStyle(el, action.style);
    await persistStyle(el, action.style);
    return true;
  }

  function notifySkipped() {
    if (!(window.GBToasts && window.GBToasts.show)) return;
    window.GBToasts.show(
      typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
      typeof gbT === "function"
        ? gbT("collab-undo-skipped", "A collaborator changed this element — nothing was undone.")
        : "A collaborator changed this element — nothing was undone.",
      "warning"
    );
  }
  async function applyDeleteAction(action) {
    var el = findElement(action.elementId);
    if (!el) return;
    applying = true;
    try {
      if (window.SlideCanvas && window.SlideCanvas.selectedId === action.elementId) {
        window.SlideCanvas.deselectAll();
      }
      el.remove();
    } finally { applying = false; }
    await fetch("/api/slides/element/delete", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        presentation_id: getDeckId(),
        slide_index: action.slideIndex,
        element_id: action.elementId
      })
    }).catch(function (err) {
      console.warn("[slides-undo] failed to persist delete", err);
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
          typeof gbT === "function" ? gbT("slides-undo-delete-failed", "Could not save deletion") : "Could not save deletion",
          "warning"
        );
      }
    });
  }
  async function applyRestoreAction(action) {
    await fetch("/api/slides/element/add", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(action.payload)
    }).catch(function (err) {
      console.warn("[slides-undo] failed to restore element", err);
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          typeof gbT === "function" ? gbT("slides-title", "Slides") : "Slides",
          typeof gbT === "function" ? gbT("slides-undo-restore-failed", "Could not restore element") : "Could not restore element",
          "warning"
        );
      }
    });
    if (window.htmx) {
      var slide = action.slideIndex;
      htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' + encodeURIComponent(getDeckId()) + '&slide=' + encodeURIComponent(slide),
        { target: '#slides-content', swap: 'innerHTML' });
    }
  }

  async function doUndo() {
    if (applying) return;
    var action = popMine(undoStack);
    if (!action) return;
    applying = true;
    try {
      if (action.type === "style") {
        var applied = await applyStyleAction(
          { elementId: action.elementId, style: action.before }, action.after);
        if (applied) redoStack.push(action);
      } else if (action.type === "delete") {
        await applyRestoreAction(action);
        redoStack.push(action);
      }
    } finally {
      applying = false;
      updateButtons();
    }
  }
  async function doRedo() {
    if (applying) return;
    var action = popMine(redoStack);
    if (!action) return;
    applying = true;
    try {
      if (action.type === "style") {
        var applied = await applyStyleAction(
          { elementId: action.elementId, style: action.after }, action.before);
        if (applied) undoStack.push(action);
      } else if (action.type === "delete") {
        await applyDeleteAction(action);
        undoStack.push(action);
      }
    } finally {
      applying = false;
      updateButtons();
    }
  }

  window.SlidesUndo = {
    push: push,
    undo: doUndo,
    redo: doRedo,
    updateButtons: updateButtons,
    isApplying: function () { return applying; },
    recordStyleChange: function (elementId, before, after) {
      if (!elementId || !before || !after) return;
      var keys = Object.keys(after);
      if (!keys.length) return;
      var cleanBefore = {}, cleanAfter = {}, changed = false;
      keys.forEach(function (k) {
        if (JSON.stringify(before[k]) !== JSON.stringify(after[k])) {
          cleanBefore[k] = before[k];
          cleanAfter[k] = after[k];
          changed = true;
        }
      });
      if (!changed) return;
      push({ type: "style", elementId: elementId, before: cleanBefore, after: cleanAfter });
    },
    recordDelete: function (elementId, element, slideIndex) {
      if (!elementId || !element) return;
      var payload = buildAddPayload(element, slideIndex);
      push({ type: "delete", elementId: elementId, slideIndex: slideIndex, payload: payload, outerHTML: element.outerHTML });
    }
  };

  function bind() {
    var u = document.getElementById("slidesUndoBtn");
    var r = document.getElementById("slidesRedoBtn");
    if (u) u.addEventListener("click", function (e) { e.preventDefault(); doUndo(); });
    if (r) r.addEventListener("click", function (e) { e.preventDefault(); doRedo(); });
    if (!window.__slidesUndoKeysBound) {
      window.__slidesUndoKeysBound = true;
      var onKeyDown = function (e) {
        var t = e.target;
        if (t && t.nodeType === 1 && (t.isContentEditable || (t.closest && t.closest("input,textarea,select,[contenteditable='true']")))) return;
        var key = (e.key || "").toLowerCase();
        if ((e.ctrlKey || e.metaKey) && !e.altKey && key === "z") {
          e.preventDefault();
          if (e.shiftKey) doRedo(); else doUndo();
        } else if ((e.ctrlKey || e.metaKey) && !e.altKey && key === "y") {
          e.preventDefault();
          doRedo();
        }
      };
      document.addEventListener("keydown", onKeyDown);
      window.addEventListener("keydown", onKeyDown);
    }
    updateButtons();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
  document.body.addEventListener("htmx:afterSwap", function () { setTimeout(updateButtons, 0); });
})();
