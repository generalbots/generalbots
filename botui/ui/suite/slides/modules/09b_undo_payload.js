"use strict";
/*
 * The element snapshot an undo of a *delete* restores (#3210, slides half).
 *
 * `09_undo.js` records the element as it was before removal; this module builds
 * that `POST /api/slides/element/add` payload from the live DOM node. It is the
 * record-side half of the anchored undo: the payload keeps the element's stable
 * id (`element_id`) and is replayed by the history module against the deck and
 * slide the entry's anchor resolves to, never against the visible one.
 */
(function (window) {
  function rgbToHex(rgb) {
    if (!rgb) return "";
    var m = String(rgb).match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/i);
    if (!m) return String(rgb);
    function h(n) { n = Math.max(0, Math.min(255, parseInt(n, 10) || 0)); return ("0" + n.toString(16)).slice(-2); }
    return "#" + h(m[1]) + h(m[2]) + h(m[3]);
  }

  function styleFromElement(el) {
    var style = {};
    if (el.style.fontWeight) style.font_weight = el.style.fontWeight;
    if (el.style.fontStyle) style.font_style = el.style.fontStyle;
    if (el.style.textAlign) style.text_align = el.style.textAlign;
    if (el.style.color) style.color = rgbToHex(el.style.color) || el.style.color;
    if (el.style.background || el.style.backgroundColor) {
      style.fill = rgbToHex(el.style.backgroundColor || el.style.background) || (el.style.backgroundColor || el.style.background);
    }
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
      var host = el.querySelector("p, h1, h2, h3");
      content.text = (host ? host.textContent : el.textContent) || "";
      if (host) content.html = host.innerHTML;
    } else if (type === "shape") {
      content.shape_type = (el.dataset.shapeType || el.getAttribute("data-shape-type") || "rectangle");
    } else if (type === "image") {
      var img = el.querySelector("img");
      if (img) content.src = img.getAttribute("src") || "";
    }
    return content;
  }

  /**
   * `POST /api/slides/element/add` body for the element found at `slideIndex`
   * of `deckId` — the deck the element was deleted from.
   */
  function build(el, slideIndex, deckId) {
    if (!el) return null;
    var type = el.dataset.type || "shape";
    var payload = {
      presentation_id: deckId,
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

  window.SlidesUndoPayload = { build: build, rgbToHex: rgbToHex, styleFromElement: styleFromElement };
})(typeof window !== "undefined" ? window : globalThis);
