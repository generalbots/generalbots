"use strict";
(function () {
  // #3877 — one toggle, one write. Each formatting command owns exactly one
  // click handler and derives its next value from the element it will change.
  // No second fixed-style listener may re-send the opposite value.
  var TOGGLES = [
    { id: "slBoldBtn", key: "font_weight", on: "bold", chord: "b" },
    { id: "slItalicBtn", key: "font_style", on: "italic", chord: "i" },
  ];

  function selectedElement() {
    var id = window.SlideCanvas && window.SlideCanvas.selectedId;
    if (!id) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      return window.SlideCanvas.elementById(id);
    }
    var escaped = String(id).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    return document.querySelector('#slide-canvas [data-id="' + escaped + '"]');
  }

  // A collapsed caret inside a text box is still a selection for formatting:
  // double-click editing focuses the inner paragraph and the canvas selection
  // can be cleared while the caret stays there.
  function caretElement() {
    var selection = window.getSelection ? window.getSelection() : null;
    var node = selection ? selection.anchorNode || selection.focusNode : null;
    if (!node) return null;
    var host = node.nodeType === 1 ? node : node.parentNode;
    if (!host || typeof host.closest !== "function") return null;
    var owner = host.closest(".sl-element");
    var canvas = (window.SlideCanvas && window.SlideCanvas.activeCanvas && window.SlideCanvas.activeCanvas()) ||
      document.getElementById("slide-canvas");
    return owner && canvas && canvas.contains(owner) ? owner : null;
  }

  function formatTarget() {
    return selectedElement() || caretElement();
  }

  function currentValue(el, key) {
    if (!el) return "";
    var property = key === "font_weight" ? "fontWeight" : "fontStyle";
    var inline = (el.style && el.style[property]) || "";
    if (inline) return inline;
    if (typeof window.getComputedStyle !== "function") return "";
    var computed = window.getComputedStyle(el);
    return (computed && computed[property]) || "";
  }

  function isActive(value, key) {
    var text = String(value || "").toLowerCase();
    if (key === "font_style") return text === "italic" || text === "oblique";
    if (text === "bold" || text === "bolder") return true;
    var weight = parseInt(text, 10);
    return isFinite(weight) && weight >= 600;
  }

  function setPressed(button, active) {
    if (button) button.setAttribute("aria-pressed", active ? "true" : "false");
  }

  function colorHex(value) {
    if (!value) return "";
    var text = String(value).trim();
    if (/^#[0-9a-fA-F]{3}$/.test(text)) {
      text = "#" + text[1] + text[1] + text[2] + text[2] + text[3] + text[3];
    }
    if (/^#[0-9a-fA-F]{6}$/.test(text)) return text.toLowerCase();
    var rgb = /^rgba?\(\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/i.exec(text);
    if (!rgb) return "";
    if (rgb[4] !== undefined) {
      var alpha = String(rgb[4]).slice(-1) === "%"
        ? parseFloat(rgb[4]) / 100
        : parseFloat(rgb[4]);
      if (!isFinite(alpha) || alpha <= 0) return "";
    }
    return "#" + [rgb[1], rgb[2], rgb[3]].map(function (channel) {
      var n = Math.max(0, Math.min(255, Math.round(parseFloat(channel) || 0)));
      return ("0" + n.toString(16)).slice(-2);
    }).join("");
  }

  function sameColor(left, right) {
    var a = colorHex(left) || String(left || "").trim().toLowerCase();
    var b = colorHex(right) || String(right || "").trim().toLowerCase();
    return a === b;
  }

  function elementKind(el) {
    if (!el) return "";
    return (el.dataset && el.dataset.type) ||
      (el.getAttribute && el.getAttribute("data-type")) || "";
  }

  function colorEligible(el, styleKey) {
    if (!el) return false;
    var type = elementKind(el);
    if (!type) return true;
    if (styleKey === "color") {
      if (type === "text" || type === "title") return true;
      return type === "shape" && !!(el.textContent && String(el.textContent).trim());
    }
    if (styleKey === "fill") return type === "shape" || type === "text" || type === "title";
    return false;
  }

  function styleColorValue(el, styleKey) {
    if (!el || !el.style) return "";
    if (styleKey === "color") return el.style.color || "";
    return el.style.backgroundColor || el.style.background || "";
  }

  function actualColor(el, styleKey) {
    var hex = colorHex(styleColorValue(el, styleKey));
    if (hex) return hex;
    if (el && typeof window.getComputedStyle === "function") {
      var computed = window.getComputedStyle(el);
      if (computed) {
        hex = colorHex(styleKey === "color"
          ? computed.color
          : (computed.backgroundColor || computed.background));
        if (hex) return hex;
      }
    }
    return "";
  }

  function toolbarRoot(node) {
    if (node && node.closest) {
      var root = node.closest('[data-gb-app="slides"], [id^="window-body-slides"]');
      if (root) return root;
    }
    return document;
  }

  function scopedById(root, id) {
    if (root && root !== document && root.querySelector) {
      var found = root.querySelector("#" + id);
      if (found) return found;
    }
    return document.getElementById ? document.getElementById(id) : null;
  }

  function scopedQuery(root, selector) {
    if (root && root !== document && root.querySelector) {
      var found = root.querySelector(selector);
      if (found) return found;
    }
    return document.querySelector ? document.querySelector(selector) : null;
  }

  function findElementIn(container, id) {
    if (!id || !container || !container.querySelectorAll) return null;
    var list = container.querySelectorAll(".sl-element");
    for (var i = 0; i < list.length; i += 1) {
      var el = list[i];
      var cls = " " + (el.className || "") + " ";
      if (cls.indexOf(" sl-preview-element ") >= 0) continue;
      if ((el.dataset && el.dataset.id === id) ||
          (el.getAttribute && el.getAttribute("data-id") === id)) return el;
    }
    return null;
  }

  function colorTargetFor(input, fallbackRoot) {
    var target = formatTarget();
    var scope = toolbarRoot(input);
    if (scope === document && fallbackRoot && fallbackRoot !== document) scope = fallbackRoot;
    if (scope && scope !== document) {
      if (target && scope.contains && scope.contains(target)) return target;
      if (target) {
        var selectedId = window.SlideCanvas && window.SlideCanvas.selectedId;
        var canvas = scope.querySelector ? scope.querySelector("#slide-canvas") : null;
        return findElementIn(canvas || scope, selectedId);
      }
    }
    return target;
  }

  function syncColorControl(root, id, styleKey, el) {
    var input = scopedById(root, id);
    if (!input) return;
    var hex = el ? actualColor(el, styleKey) : "";
    if (!hex) return;
    input.value = hex;
    var trigger = scopedQuery(root, '[data-gb-color-for="' + id + '"]');
    var swatch = trigger && trigger.querySelector ? trigger.querySelector(".gb-cp-swatch") : null;
    if (swatch) swatch.style.background = hex;
  }

  function scriptRoot() {
    if (document.currentScript && document.currentScript.closest) {
      var root = document.currentScript.closest('[data-gb-app="slides"], [id^="window-body-slides"]');
      if (root) return root;
    }
    return document;
  }

  // The pressed state is read from the element every time, so it also follows
  // undo/redo, collaboration updates and a newly selected element.
  function syncToolbar() {
    var el = formatTarget();
    TOGGLES.forEach(function (spec) {
      var button = document.getElementById(spec.id);
      setPressed(button, !!el && isActive(currentValue(el, spec.key), spec.key));
    });
    var size = document.getElementById("slFontSize");
    if (size && document.activeElement !== size) {
      if (!el) size.value = "";
      else {
        var rawSize = (el.style && el.style.fontSize) || "";
        if (!rawSize && typeof window.getComputedStyle === "function") {
          var computed = window.getComputedStyle(el);
          rawSize = computed && computed.fontSize || "";
        }
        var numericSize = parseFloat(rawSize);
        size.value = isFinite(numericSize) ? String(numericSize) : "";
      }
    }
    var bulletButton = document.getElementById("slBulletBtn");
    if (bulletButton) {
      var bulletActive = false;
      if (el) {
        var bulletParagraph = el.querySelector && el.querySelector("[data-bullet]");
        bulletActive = !!(el.style && el.style.listStyleType && el.style.listStyleType !== "none") ||
          !!(bulletParagraph || (el.dataset && el.dataset.bullet));
      }
      setPressed(bulletButton, bulletActive);
    }
    var rtlButton = document.getElementById("slRtlBtn");
    if (rtlButton) {
      var rtlActive = !!(el && (el.style.direction === "rtl" ||
        (el.getAttribute && el.getAttribute("dir") === "rtl")));
      setPressed(rtlButton, rtlActive);
    }
    var root = toolbarRoot(el);
    syncColorControl(root, "slTextColor", "color", el);
    syncColorControl(root, "slFillColor", "fill", el);
  }
  window.GBSlidesToolbar = { sync: syncToolbar };

  function applyLocal(el, style) {
    if (Object.prototype.hasOwnProperty.call(style, "font_weight")) {
      el.style.fontWeight = style.font_weight || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_style")) {
      el.style.fontStyle = style.font_style || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "text_align")) {
      el.style.textAlign = style.text_align || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "color")) {
      el.style.color = style.color || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "fill")) {
      el.style.background = style.fill || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_size")) {
      var size = style.font_size;
      el.style.fontSize = (size === null || size === undefined || size === "") ? "" : (size + "px");
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_family")) {
      el.style.fontFamily = style.font_family || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "line_height")) {
      el.style.lineHeight = (style.line_height === null || style.line_height === undefined || style.line_height === "") ? "" : String(style.line_height);
    }
    if (Object.prototype.hasOwnProperty.call(style, "border_radius")) {
      el.style.borderRadius = (style.border_radius === null || style.border_radius === undefined || style.border_radius === "") ? "" : (style.border_radius + "px");
    }
    if (Object.prototype.hasOwnProperty.call(style, "rtl")) {
      el.style.direction = style.rtl ? "rtl" : "ltr";
      if (el.setAttribute) el.setAttribute("dir", style.rtl ? "rtl" : "ltr");
      if (el.querySelectorAll) {
        var rtlParagraphs = el.querySelectorAll(".sl-paragraph, p");
        for (var ri = 0; ri < rtlParagraphs.length; ri += 1) {
          rtlParagraphs[ri].style.direction = style.rtl ? "rtl" : "ltr";
          if (rtlParagraphs[ri].setAttribute) rtlParagraphs[ri].setAttribute("dir", style.rtl ? "rtl" : "ltr");
        }
      }
    }
    if (Object.prototype.hasOwnProperty.call(style, "bullet")) {
      if (el.dataset) el.dataset.bullet = style.bullet || "";
      if (el.querySelectorAll) {
        var bulletParagraphs = el.querySelectorAll(".sl-paragraph, p");
        for (var bi = 0; bi < bulletParagraphs.length; bi += 1) {
          var glyph = style.bullet === "auto" ? "•" : style.bullet;
          var existingMarker = bulletParagraphs[bi].querySelector ? bulletParagraphs[bi].querySelector(".sl-bullet") : null;
          if (glyph) {
            bulletParagraphs[bi].setAttribute("data-bullet", glyph);
            bulletParagraphs[bi].style.paddingLeft = "1.2em";
            if (!existingMarker && document.createElement) {
              existingMarker = document.createElement("span");
              existingMarker.className = "sl-bullet";
              existingMarker.setAttribute("aria-hidden", "true");
              existingMarker.textContent = glyph;
              existingMarker.style.position = "absolute";
              existingMarker.style.left = "0";
              bulletParagraphs[bi].style.position = "relative";
              bulletParagraphs[bi].insertBefore(existingMarker, bulletParagraphs[bi].firstChild);
            } else if (existingMarker) {
              existingMarker.textContent = glyph;
            }
          } else {
            bulletParagraphs[bi].removeAttribute("data-bullet");
            bulletParagraphs[bi].style.paddingLeft = "";
            if (existingMarker && existingMarker.parentNode) existingMarker.parentNode.removeChild(existingMarker);
          }
        }
      }
    }
  }

  function readCurrentStyle(el, keys) {
    var before = {};
    keys.forEach(function (k) {
      if (k === "font_weight") before[k] = el.style.fontWeight || "normal";
      else if (k === "font_style") before[k] = el.style.fontStyle || "normal";
      else if (k === "text_align") before[k] = el.style.textAlign || "left";
      else if (k === "color") before[k] = colorHex(el.style.color) || el.style.color || "";
      else if (k === "fill") {
        var fill = el.style.background || el.style.backgroundColor || "";
        before[k] = colorHex(fill) || fill;
      }
      else if (k === "font_size") {
        var v = parseFloat(el.style.fontSize);
        before[k] = isFinite(v) ? v : null;
      } else if (k === "font_family") {
        before[k] = el.style.fontFamily || "";
      } else if (k === "line_height") {
        var lh = parseFloat(el.style.lineHeight);
        before[k] = isFinite(lh) ? lh : null;
      } else if (k === "border_radius") {
        var br = parseFloat(el.style.borderRadius);
        before[k] = isFinite(br) ? br : null;
      } else if (k === "rtl") {
        before[k] = el.style.direction === "rtl" || (el.getAttribute && el.getAttribute("dir") === "rtl");
      } else if (k === "bullet") {
        var bp = el.querySelector && el.querySelector("[data-bullet]");
        before[k] = (el.dataset && el.dataset.bullet) ||
          (bp && bp.getAttribute ? bp.getAttribute("data-bullet") : "") || "";
      } else {
        before[k] = null;
      }
    });
    return before;
  }

  function persist(style, beforeOverride, targetOverride) {
    var el = targetOverride || formatTarget();
    if (!el) return;
    var keys = Object.keys(style || {});
    var before = beforeOverride || readCurrentStyle(el, keys);
    applyLocal(el, style);
    var after = {};
    keys.forEach(function (k) { after[k] = style[k]; });
    var undoEntry = null;
    if (window.SlidesUndo && typeof window.SlidesUndo.recordStyleChange === "function") {
      undoEntry = window.SlidesUndo.recordStyleChange(el.dataset.id, before, after);
    }
    var canvas = (el.closest && el.closest(".sl-canvas")) ||
      (window.SlideCanvas && window.SlideCanvas.activeCanvas && window.SlideCanvas.activeCanvas()) ||
      document.getElementById("slide-canvas");
    var slide = canvas ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
    fetch("/api/slides/element/update", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        presentation_id: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "current",
        slide_index: slide,
        element_id: el.dataset.id,
        style: style,
      }),
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
    }).catch(function (err) {
      console.error("[gb-slides] Failed to save toolbar style:", err);
      applyLocal(el, before);
      if (undoEntry && window.SlidesUndo && typeof window.SlidesUndo.discard === "function") {
        window.SlidesUndo.discard(undoEntry);
      }
      syncToolbar();
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show("Slides", "Could not save style change", "error");
      }
    });
    if (window.recordSlidesEdit) window.recordSlidesEdit();
    if (window.recordSlidesSnapshot) window.recordSlidesSnapshot();
  }

  function bindToggle(button, key, on) {
    // #3878 — this button owns its toggle; the generic [data-slides-style]
    // binding below must not persist a second time (that double-pushed).
    button._gbSlToggleBound = true;
    button.addEventListener("click", function (event) {
      event.preventDefault();
      var el = formatTarget();
      if (!el) {
        syncToolbar();
        return;
      }
      var active = isActive(currentValue(el, key), key);
      var style = {};
      // Off writes "normal" in this same single update; the bug was a second
      // listener re-sending the opposite value right after this one.
      style[key] = active ? "normal" : on;
      persist(style);
      syncToolbar();
    });
  }

  function bindColor(id, styleKey, root) {
    var input = scopedById(root, id);
    if (!input) return;
    if (input._gbColorBound) return;
    input._gbColorBound = true;
    var trigger = scopedQuery(root, '[data-gb-color-for="' + id + '"]');
    if (window.GBColorPicker) {
      window.GBColorPicker.enhance(input, {
        trigger: trigger,
        getValue: function () {
          var target = colorTargetFor(input, root);
          return target ? actualColor(target, styleKey) : "";
        },
        canCommit: function () {
          var target = colorTargetFor(input, root);
          return !!(target && colorEligible(target, styleKey));
        }
      });
    }
    var preview = null;
    function targetOf() {
      return colorTargetFor(input, root);
    }
    function revertPreview() {
      if (preview && preview.el && preview.el.isConnected !== false) {
        applyLocal(preview.el, preview.before);
      }
      preview = null;
    }
    input.addEventListener("gb-color-preview", function (event) {
      var el = targetOf();
      if (!el || !colorEligible(el, styleKey)) return;
      var hex = colorHex((event && event.detail && event.detail.value) || input.value);
      if (!hex) return;
      if (!preview || preview.el !== el || preview.styleKey !== styleKey) {
        preview = { el: el, styleKey: styleKey, before: readCurrentStyle(el, [styleKey]) };
      }
      var style = {};
      style[styleKey] = hex;
      applyLocal(el, style);
    });
    input.addEventListener("gb-color-cancel", function () {
      revertPreview();
      syncToolbar();
    });
    input.addEventListener("gb-color-commit", function (event) {
      var el = targetOf();
      var hex = colorHex((event && event.detail && event.detail.value) || input.value);
      if (!el || !hex || !colorEligible(el, styleKey)) {
        revertPreview();
        syncToolbar();
        return;
      }
      var before = null;
      if (preview && preview.el === el && preview.styleKey === styleKey) {
        before = preview.before;
        preview = null;
      } else {
        before = readCurrentStyle(el, [styleKey]);
      }
      if (sameColor(before[styleKey], hex)) {
        applyLocal(el, before);
        syncToolbar();
        return;
      }
      var style = {};
      style[styleKey] = hex;
      persist(style, before, el);
    });
    input.addEventListener("change", function () {
      if (input._gbColorEnhanced) return;
      var el = targetOf();
      if (!el || !colorEligible(el, styleKey)) return;
      var hex = colorHex(input.value);
      if (!hex) return;
      var style = {};
      style[styleKey] = hex;
      persist(style);
    });
  }

  function initToolbar() {
    TOGGLES.forEach(function (spec) {
      var button = document.getElementById(spec.id);
      if (button) bindToggle(button, spec.key, spec.on);
    });
    syncToolbar();

    var initRoot = scriptRoot();
    // #3675 — the shared catalogue advertises Control+B / Control+I, so the
    // shortcuts must really format the selected element, not only the buttons.
    if (!window.__slidesFormatKeysBound) {
      window.__slidesFormatKeysBound = true;
      document.addEventListener("keydown", function (event) {
        var target = event.target;
        if (target && target.nodeType === 1 && (target.isContentEditable ||
          (target.closest && target.closest("input,textarea,select,[contenteditable='true']")))) return;
        if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
        var id = { b: "slBoldBtn", i: "slItalicBtn" }[String(event.key || "").toLowerCase()];
        if (!id) return;
        var button = document.getElementById(id);
        if (!button) return;
        event.preventDefault();
        button.click();
      });
    }

    Array.prototype.forEach.call(
      document.querySelectorAll("[data-slides-align]"),
      function (button) {
        button.addEventListener("click", function (event) {
          event.preventDefault();
          persist({ text_align: button.getAttribute("data-slides-align") || "left" });
        });
      },
    );

    Array.prototype.forEach.call(
      document.querySelectorAll("[data-slides-style]"),
      function (button) {
        if (button._gbSlToggleBound) return; // #3878 — one click, one entry
        button.addEventListener("click", function (event) {
          event.preventDefault();
          var spec = (button.getAttribute("data-slides-style") || "").split(":");
          if (spec.length !== 2) return;
          var style = {};
          style[spec[0]] = spec[1];
          persist(style);
        });
      },
    );

    Array.prototype.forEach.call(
      document.querySelectorAll("[data-slides-bullet]"),
      function (button) {
        if (button._gbSlBulletBound) return;
        button._gbSlBulletBound = true;
        button.addEventListener("click", function (event) {
          event.preventDefault();
          var el = formatTarget();
          if (!el) { syncToolbar(); return; }
          var active = false;
          if (el.querySelector && el.querySelector("[data-bullet]")) active = true;
          if (el.dataset && el.dataset.bullet) active = true;
          var glyph = button.getAttribute("data-slides-bullet") || "•";
          persist({ bullet: active ? "" : (glyph || "•") });
          syncToolbar();
        });
      },
    );

    Array.prototype.forEach.call(
      document.querySelectorAll("[data-slides-rtl]"),
      function (button) {
        if (button._gbSlRtlBound) return;
        button._gbSlRtlBound = true;
        button.addEventListener("click", function (event) {
          event.preventDefault();
          var el = formatTarget();
          if (!el) { syncToolbar(); return; }
          var active = el.style.direction === "rtl" ||
            !!(el.getAttribute && el.getAttribute("dir") === "rtl");
          persist({ rtl: !active });
          syncToolbar();
        });
      },
    );

    var size = document.getElementById("slFontSize");
    if (size) {
      var originalSize = "";
      var applySize = function () {
        var raw = String(size.value || "").trim();
        // Accept a decimal point or one locale decimal comma; reject all
        // other characters instead of silently deleting them (12,5 -> 125).
        if (!/^(?:\d+(?:[.,]\d*)?|[.,]\d+)$/.test(raw)) {
          size.value = originalSize;
          return;
        }
        var value = Number(raw.replace(",", "."));
        if (!isFinite(value) || value <= 0) {
          size.value = originalSize;
          return;
        }
        value = Math.round(value * 100) / 100;
        size.value = String(value);
        var target = formatTarget();
        if (!target || parseFloat(target.style.fontSize) === value) return;
        persist({ font_size: value });
        originalSize = size.value;
      };
      size.addEventListener("focus", function () { originalSize = size.value; });
      size.addEventListener("change", applySize);
      size.addEventListener("blur", applySize);
      size.addEventListener("keydown", function (e) {
        if (e.key === "Enter") { e.preventDefault(); applySize(); }
        else if (e.key === "Escape") {
          e.preventDefault();
          size.value = originalSize;
          size.blur();
        }
      });
    }
    var family = document.getElementById("slFontFamily");
    if (family) {
      family.addEventListener("change", function () {
        persist({ font_family: family.value || "" });
      });
    }

    bindColor("slTextColor", "color", initRoot);
    bindColor("slFillColor", "fill", initRoot);
    syncToolbar();

    var savePptxButton = document.getElementById("slidesSavePptxBtn");
    if (savePptxButton && !savePptxButton._gbSavePptxBound) {
      savePptxButton._gbSavePptxBound = true;
      savePptxButton.addEventListener("click", function () {
        if (window.GBSlidesSavePptx) window.GBSlidesSavePptx();
      });
    }
    if (!window.__slidesSavePptxKeyBound) {
      window.__slidesSavePptxKeyBound = true;
      document.addEventListener("keydown", function (event) {
        var target = event.target;
        if (target && target.nodeType === 1 && (target.isContentEditable ||
          (target.closest && target.closest("input,textarea,select,[contenteditable='true']")))) return;
        if (!(event.ctrlKey || event.metaKey) || !event.shiftKey || event.altKey) return;
        if (String(event.key || "").toLowerCase() !== "s") return;
        event.preventDefault();
        if (window.GBSlidesSavePptx) window.GBSlidesSavePptx();
      });
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initToolbar);
  } else {
    initToolbar();
  }
})();

// #3744 — a print document must keep the deck's own page geometry. The HTML
// export already draws every slide at its logical CSS size (960×540 for a
// deck, 960×1358 for a portrait poster), but the old print stylesheet forced
// every sheet to 960×540. The browser then split a portrait slide across three
// landscape pages. Read each slide's logical width/height from its own style,
// give each distinct size a named CSS page and pin the slide to that page.
function gbSlideStylePixels(style, property) {
  var match = String(style || "").match(
    new RegExp("(?:^|;)\\s*" + property + "\\s*:\\s*([0-9]*\\.?[0-9]+)\\s*px", "i")
  );
  return match ? parseFloat(match[1]) : null;
}

function gbSlidePageName(width, height) {
  function clean(value) {
    return String(Math.round(value * 100) / 100).replace(/\./g, "-");
  }
  return "gb-slide-" + clean(width) + "x" + clean(height);
}

function gbBuildSlidesPrintDocument(html) {
  var source = String(html == null ? "" : html);
  var pages = [];
  var byName = {};

  var withPage = source.replace(/<div\b([^>]*)>/gi, function (tag, attrs) {
    if (!/\bclass\s*=\s*["'][^"']*\bslide\b[^"']*["']/i.test(attrs)) return tag;
    var styleMatch = attrs.match(/\bstyle\s*=\s*["']([^"']*)["']/i);
    if (!styleMatch) return tag;
    var style = styleMatch[1];
    var width = gbSlideStylePixels(style, "width");
    var height = gbSlideStylePixels(style, "height");
    if (!(width > 0) || !(height > 0)) return tag;
    var name = gbSlidePageName(width, height);
    if (!byName[name]) {
      byName[name] = { name: name, width: width, height: height };
      pages.push(byName[name]);
    }
    var nextStyle = style.replace(/;?\s*$/, "") + "; page: " + name + ";";
    return tag.replace(styleMatch[0], 'style="' + nextStyle + '"');
  });

  var pageRules = pages.map(function (page) {
    return "@page " + page.name + " { size: " + page.width + "px " + page.height + "px; margin: 0; }";
  }).join("");
  // A single logical size also gets the default page, so an engine that
  // ignores the `page` property still prints one correctly sized sheet rather
  // than falling back to a landscape default.
  if (pages.length === 1) {
    pageRules =
      "@page { size: " + pages[0].width + "px " + pages[0].height + "px; margin: 0; }" +
      pageRules;
  }

  var printCss =
    "<style>" + pageRules +
    "html,body{margin:0!important;padding:0!important;background:var(--id-surface-solid,#fff)!important;}" +
    "@media print{" +
    "html,body,.slide,.slide *{-webkit-print-color-adjust:exact!important;print-color-adjust:exact!important;}" +
    ".slide{margin:0!important;box-shadow:none!important;break-inside:avoid;page-break-inside:avoid;overflow:hidden;}" +
    ".slide + .slide{break-before:page;page-break-before:always;}" +
    "}" +
    "</style>";
  var doc = withPage.replace(/<\/head>/i, printCss + "</head>");
  if (doc === withPage) doc = printCss + doc;
  return doc;
}

var GB_SLIDES_PRINT_ASSET_TIMEOUT_MS = 15000;

// #4193 — flatten the print document's pictures into slide/image ordinals so
// a failed asset can be reported with its exact page and position.
function gbSlidesPrintAssetEntries(holder) {
  var entries = [];
  if (!holder || typeof holder.querySelectorAll !== "function") return entries;
  var slides = holder.querySelectorAll(".slide") || [];
  for (var s = 0; s < slides.length; s += 1) {
    var slide = slides[s];
    var images = slide && typeof slide.querySelectorAll === "function"
      ? slide.querySelectorAll("img") : [];
    for (var i = 0; i < images.length; i += 1) {
      entries.push({ el: images[i], slide: s + 1, index: i + 1 });
    }
  }
  if (!entries.length) {
    var all = holder.querySelectorAll("img") || [];
    for (var a = 0; a < all.length; a += 1) {
      entries.push({ el: all[a], slide: 1, index: a + 1 });
    }
  }
  return entries;
}

// #4193 — wait for every image to load and decode and for document fonts to
// be ready before printing. A slow/broken asset resolves with slide-scoped
// failures instead of printing an empty box, and the timeout keeps a missing
// font or unavailable image from blocking print forever.
function gbWaitForSlidesPrintAssets(html, options) {
  var opts = options || {};
  return new Promise(function (resolve) {
    var done = false;
    var failures = [];
    var timer = null;
    var entries = [];
    var timeoutMs = typeof opts.timeoutMs === "number" && opts.timeoutMs >= 0
      ? opts.timeoutMs : GB_SLIDES_PRINT_ASSET_TIMEOUT_MS;

    function record(entry) {
      for (var i = 0; i < failures.length; i += 1) {
        if (failures[i].slide === entry.slide && failures[i].index === entry.index) return;
      }
      failures.push({ slide: entry.slide, index: entry.index });
    }
    function finish(timedOut, fontsFailed) {
      if (done) return;
      done = true;
      if (timer) clearTimeout(timer);
      resolve({
        failures: failures.slice(),
        timedOut: !!timedOut,
        fontsFailed: !!fontsFailed
      });
    }

    timer = setTimeout(function () {
      for (var i = 0; i < entries.length; i += 1) {
        if (!entries[i].done) record(entries[i]);
      }
      finish(true, false);
    }, timeoutMs);

    if (typeof document === "undefined" || typeof document.createElement !== "function") {
      finish(false, false);
      return;
    }
    var holder = document.createElement("div");
    holder.innerHTML = String(html == null ? "" : html);
    entries = gbSlidesPrintAssetEntries(holder);
    if (!entries.length) {
      waitForFonts();
      return;
    }
    var remaining = entries.length;

    function waitForFonts() {
      var fonts = document.fonts;
      if (!fonts || !fonts.ready) {
        finish(false, false);
        return;
      }
      Promise.resolve(fonts.ready).then(function () {
        finish(false, false);
      }, function () {
        finish(false, true);
      });
    }

    entries.forEach(function (entry) {
      var img = entry.el;
      var src = img && typeof img.getAttribute === "function"
        ? (img.getAttribute("src") || "") : ((img && img.src) || "");
      function settle(failed) {
        if (entry.done) return;
        entry.done = true;
        if (failed) record(entry);
        remaining -= 1;
        if (remaining <= 0) waitForFonts();
      }
      function afterLoaded() {
        if (img && typeof img.decode === "function") {
          var decoded;
          try {
            decoded = img.decode();
          } catch (_) {
            settle(false);
            return;
          }
          Promise.resolve(decoded).then(function () {
            settle(false);
          }, function () {
            settle(true);
          });
          return;
        }
        settle(false);
      }
      if (img && img.complete) {
        if (src && typeof img.naturalWidth === "number" && img.naturalWidth === 0) {
          settle(true);
        } else {
          afterLoaded();
        }
        return;
      }
      if (!img || typeof img.addEventListener !== "function") {
        settle(true);
        return;
      }
      img.addEventListener("load", afterLoaded, { once: true });
      img.addEventListener("error", function () { settle(true); }, { once: true });
    });
  });
}

window.GBSlidesPrint = {
  pageNameFor: gbSlidePageName,
  buildDocument: gbBuildSlidesPrintDocument,
  waitForAssets: gbWaitForSlidesPrintAssets,
  assetTimeoutMs: GB_SLIDES_PRINT_ASSET_TIMEOUT_MS
};

var __gbSlidesExportInFlight = window.__gbSlidesExportInFlight || (window.__gbSlidesExportInFlight = {});

function gbSlidesExportT(key, fallback, params) {
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  if (text == null || text === key) text = fallback || key;
  if (params && typeof text === "string") {
    Object.keys(params).forEach(function (name) {
      text = String(text).split("{" + name + "}").join(String(params[name]))
        .split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
}

function gbSlidesScopeFor(node) {
  if (node && node.closest) {
    var scope = node.closest('[data-gb-app="slides"]') ||
      node.closest('[id^="window-body-slides"]');
    if (scope) return scope;
  }
  if (typeof document.querySelector === "function") {
    var found = document.querySelector('[id^="window-body-slides"]');
    if (found) return found;
  }
  return document;
}

function gbSlidesActiveDeckId(form) {
  function validId(value) {
    var id = String(value || "").trim();
    return id && id !== "current" && id !== "new" ? id : "";
  }
  var id = validId(form && form.dataset && form.dataset.presentationId);
  if (id) return id;
  if (typeof window.gbSlidesDeckMeta === "function") {
    var meta = window.gbSlidesDeckMeta();
    if (meta && meta.id) {
      id = validId(meta.id);
      if (id) return id;
    }
  }
  id = validId(window.__SLIDES_PRESENTATION_ID);
  if (id) return id;
  if (typeof window.getSlidesPresentationId === "function") {
    id = validId(window.getSlidesPresentationId());
    if (id) return id;
  }
  return validId(form && form.dataset && form.dataset.presentationId);
}

function gbSlidesNormalizeRevision(value) {
  var number = NaN;
  if (typeof value === "number") number = value;
  else if (typeof value === "string" && /^\d+$/.test(value.trim())) {
    number = Number(value.trim());
  }
  if (!isFinite(number) || number < 0) return null;
  return Math.floor(number);
}

function gbSlidesCurrentRevision() {
  var raw = null;
  if (window.GBSlidesClose && typeof window.GBSlidesClose.revision === "function") {
    raw = window.GBSlidesClose.revision();
  }
  if (raw === null || raw === undefined) {
    var meta = typeof window.gbSlidesDeckMeta === "function" ? window.gbSlidesDeckMeta() : null;
    raw = meta && meta.revision;
  }
  return gbSlidesNormalizeRevision(raw);
}

function gbSlidesExportBody(deckId, format, revision) {
  var body = { presentation_id: deckId, format: format };
  if (revision !== null && revision !== undefined) body.revision = revision;
  return body;
}

function gbSlidesSetExportProgress(form, message, percent, state) {
  if (!form || typeof form.querySelector !== "function") return null;
  var host = form.querySelector('[data-slides-export-progress]') ||
    form.querySelector('[data-slides-export-error]') ||
    form.querySelector('[role="status"]');
  if (!host) return null;
  if (host.setAttribute) {
    host.setAttribute("data-state", state || "busy");
    host.setAttribute("role", "status");
    host.setAttribute("aria-live", "polite");
  }
  if (typeof host === "object") host.textContent = message || "";
  if (host.hidden !== undefined) host.hidden = false;
  var bar = form.querySelector && form.querySelector('[data-slides-export-bar]');
  if (bar && bar.setAttribute && percent != null) {
    bar.setAttribute("value", String(percent));
    bar.setAttribute("max", "100");
  }
  return host;
}

function gbSlidesSetExportBusy(form, busy) {
  if (!form) return;
  var submit = typeof form.querySelector === "function"
    ? form.querySelector('[type="submit"]') : null;
  if (submit) submit.disabled = !!busy;
  var close = typeof form.querySelector === "function"
    ? form.querySelector('[data-slides-export-close]') : null;
  if (close) close.disabled = false;
  if (form.setAttribute) form.setAttribute("aria-busy", busy ? "true" : "false");
}

function gbSlidesExportFailureMessage(error, format) {
  var status = error && error.status ? error.status : 0;
  var body = (error && error.body) || {};
  var code = (error && error.code) || body.code || "";
  if (code === "slides_export_unsaved") {
    return gbSlidesExportT("slides-export-unsaved",
      "Save the presentation before exporting it. Choose Save and continue to keep your deck, or Cancel to keep editing.");
  }
  if (code === "slides_export_not_found" || status === 404) {
    return gbSlidesExportT("slides-export-not-found",
      "This presentation was deleted or is no longer available. Your edits are kept here.");
  }
  if (code === "slides_export_refused") {
    return gbSlidesExportT("slides-export-refused",
      "This presentation cannot be exported safely because the original PowerPoint package is unavailable or the edit cannot be written. Your deck is unchanged — keep editing.");
  }
  if (code === "stale_revision" || status === 409) {
    return gbSlidesExportT("slides-export-stale-revision",
      "This presentation changed after the export was selected. Your deck is unchanged — reload the presentation and try again.");
  }
  if (status === 401 || status === 403) {
    return gbSlidesExportT("slides-export-denied",
      "You do not have permission to export this presentation.");
  }
  if (code === "slides_export_unavailable" || status === 503 || status === 408 ||
      status === 429 || status >= 500) {
    return gbSlidesExportT("slides-export-unavailable",
      "Presentation storage is temporarily unavailable. Your deck is still here — try again.");
  }
  if (!status) {
    return gbSlidesExportT("slides-export-offline",
      "You appear to be offline. The export could not be generated — reconnect and try again.");
  }
  if (status === 413) {
    return gbSlidesExportT("slides-export-too-large",
      "This presentation is too large to export. Your deck is unchanged.");
  }
  if (status === 422) {
    return gbSlidesExportT("slides-export-refused",
      "This presentation cannot be exported in the selected format. Review the export notice and try another format.");
  }
  return gbSlidesExportT("slides-export-failed",
    "The export could not be completed. Your deck is unchanged — try again.");
}

function gbSlidesReportExportFailure(form, message) {
  gbSlidesSetExportBusy(form, false);
  var inline = gbSlidesSetExportProgress(form, message, null, "error");
  if (inline) return;
  if (window.GBToasts && typeof window.GBToasts.show === "function") {
    window.GBToasts.show(gbSlidesExportT("action-export", "Export"), message, "error");
  }
}

function gbSlidesCloseExportForm(form) {
  // The direct Save-copy action has no dialog of its own; never clear the
  // shared modal container for it (it may hold an unrelated open modal).
  if (form && form.id === "gb-slides-quick-pptx") return;
  var modal = form && form.closest ? form.closest(".sl-modal") : null;
  if (modal && modal.remove) {
    modal.remove();
    return;
  }
  var scope = gbSlidesScopeFor(form);
  var container = form && form.closest ? form.closest("#slides-modal-container") : null;
  if (!container && scope && scope.querySelector) container = scope.querySelector("#slides-modal-container");
  if (container) container.innerHTML = "";
}

window.GBSlidesExport = function (event) {
  if (event && event.preventDefault) event.preventDefault();
  var form = (event && event.target) || null;
  var formatSelect = form && typeof form.querySelector === "function"
    ? form.querySelector('[name="format"]') : null;
  var format = formatSelect && formatSelect.value ? formatSelect.value : "pptx";
  var deck = gbSlidesActiveDeckId(form);
  var selectedRevision = gbSlidesCurrentRevision();
  var headers = { "Content-Type": "application/json" };
  var security = window.GBSecurity;
  if (security && typeof security.buildAuthHeaders === "function") {
    headers = security.buildAuthHeaders(headers);
  }
  if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
    var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
  }

  // #3410/#4849 — PPTX carries the deck's ordered effects and slide
  // transition as native timing. Other formats still omit them, so disclose
  // that before handing over the file.
  function deckHasAnimationData() {
    var A = window.SlidesAnimation;
    if (!A || !A.state || !A.state.slides) return false;
    var keys = Object.keys(A.state.slides);
    for (var i = 0; i < keys.length; i++) {
      var slide = A.state.slides[keys[i]];
      if (slide && ((slide.effects && slide.effects.length) || slide.transition)) return true;
    }
    return false;
  }
  function discloseAnimationExport(exportFormat) {
    if (exportFormat === "pptx") return;
    if (!deckHasAnimationData() || !window.GBToasts) return;
    var message = gbSlidesExportT("slides-export-animations-omitted",
      "Animation timing and slide transitions are included in PPTX; this export format does not include them.");
    window.GBToasts.show(gbSlidesExportT("action-export", "Export"), message, "warn");
  }

  // #4194 — the file name defaults to the deck's own name; a copied package
  // keeps the same stem so the destination is unambiguous.
  function exportFilename(format) {
    var field = form && typeof form.querySelector === "function"
      ? form.querySelector('[name="filename"]') : null;
    var scope = gbSlidesScopeFor(form);
    var titleEl = scope && scope.querySelector ? scope.querySelector("#presTitle") : null;
    var raw = (field && field.value ? field.value : "") ||
      ((titleEl && titleEl.value) || "") || "presentation";
    var base = String(raw).trim().replace(/\.(pptx|pdf|html|svg|png|odp|md)$/i, "")
      .replace(/[\\/:*?"<>|]+/g, "_").replace(/\s+/g, " ").slice(0, 120) || "presentation";
    var ext = format === "md" ? "md" : format;
    return base + "." + ext;
  }

  function headerValue(headers, name) {
    if (!headers) return "";
    if (typeof headers.get === "function") return headers.get(name) || "";
    if (headers[name]) return headers[name];
    var wanted = String(name).toLowerCase();
    if (typeof headers === "object") {
      var keys = Object.keys(headers);
      for (var i = 0; i < keys.length; i += 1) {
        if (String(keys[i]).toLowerCase() === wanted) return headers[keys[i]] || "";
      }
    }
    return "";
  }

  function degradedExportDetails(headers, format) {
    if (format !== "pptx") return null;
    var fidelity = headerValue(headers, "x-gb-pptx-fidelity") || "preserved";
    var reason = headerValue(headers, "x-gb-pptx-fidelity-reason") || "";
    var codes = headerValue(headers, "x-gb-pptx-warning-codes") || "";
    if (codes === "none") codes = "";
    // #4186 — a preserved package is returned untouched, even when it carries
    // an informational compatibility warning (unsupported media preserved).
    // Only a regenerated/rebuilt package needs the degraded-copy confirm.
    if (fidelity === "preserved") return null;
    var reasonLabel = {
      structural_change: "the slide structure changed",
      timing_change: "animation and transition timing changed",
      patch_refused: "the original package cannot hold this edit",
      text_patch_failed: "the original package could not be patched",
      source_unreadable: "the original package could not be read",
      no_source_package: "no original package was retained"
    }[reason] || reason || "some features cannot be written into PowerPoint";
    var details = "This download will be rebuilt from the editor model (" + reasonLabel + ").";
    var affectedText = "";
    if (typeof window.GBSlidesExportWarningDetails === "function") {
      try {
        var affected = window.GBSlidesExportWarningDetails(codes);
        if (affected && affected.text) affectedText = affected.text;
        if (affected && affected.slides && affected.slides.length) {
          details += " Affected slides: " + affected.slides.join(", ") + ".";
        }
      } catch (_) { affectedText = ""; }
    }
    if (codes) details += " Unsupported changes: " + codes.split(",").map(function (code) {
      return code.trim();
    }).filter(Boolean).join(", ") + ".";
    if (affectedText) details += " Affected: " + affectedText + ".";
    details += " Choose Cancel to keep editing, or continue to save a separate copy.";
    return details;
  }

  function confirmDegradedDownload(details) {
    var title = gbSlidesExportT("slides-export-degraded-title", "Save a separate copy?");
    var proceed = gbSlidesExportT("slides-export-degraded-confirm", "Save a separate copy");
    var cancel = gbSlidesExportT("action-cancel", "Cancel");
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return new Promise(function (resolve) {
        var answered = false;
        function finish(value) {
          if (answered) return;
          answered = true;
          resolve(value === true);
        }
        var result = window.GBModal.confirm(details, {
          title: title,
          confirmLabel: proceed,
          cancelLabel: cancel
        }, function () { finish(true); }, function () { finish(false); });
        if (result && typeof result.then === "function") {
          result.then(finish, function () { finish(false); });
        }
      });
    }
    try {
      return Promise.resolve(typeof window.confirm === "function" ? window.confirm(title + "\n\n" + details) : false);
    } catch (_) {
      return Promise.resolve(false);
    }
  }

  function formatPrintAssetFailures(failures) {
    return failures.map(function (failure) {
      return gbSlidesExportT("slides-export-asset-slide", "Slide {slide}, image {index}", {
        slide: failure.slide,
        index: failure.index
      });
    }).join("; ");
  }

  function printAssetFailureMessage(failures) {
    return gbSlidesExportT("slides-export-images-warn",
      "Some images could not be loaded for print: {assets}. Choose Retry print to try again.",
      { assets: formatPrintAssetFailures(failures) });
  }

  function reportPrintAssetFailure(targetForm, message, retry) {
    gbSlidesSetExportBusy(targetForm, false);
    gbSlidesSetExportProgress(targetForm, message, null, "error");
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(gbSlidesExportT("action-export", "Export"), message, "warn", {
        retry: retry,
        retryLabel: gbSlidesExportT("slides-export-retry-print", "Retry print"),
        persistent: true
      });
    }
  }

  async function retryPrint(documentHtml, targetForm) {
    gbSlidesSetExportBusy(targetForm, true);
    gbSlidesSetExportProgress(targetForm,
      gbSlidesExportT("slides-export-preparing-print", "Preparing the print document…"), 75, "busy");
    try {
      var assets = await gbWaitForSlidesPrintAssets(documentHtml);
      if (assets.failures && assets.failures.length) {
        reportPrintAssetFailure(targetForm, printAssetFailureMessage(assets.failures),
          function () { return retryPrint(documentHtml, targetForm); });
        return false;
      }
      gbPrintHtml(documentHtml);
      gbSlidesSetExportBusy(targetForm, false);
      gbSlidesCloseExportForm(targetForm);
      return true;
    } catch (error) {
      gbSlidesReportExportFailure(targetForm, gbSlidesExportFailureMessage(error, format));
      return false;
    }
  }

  function markLedgerExportFailed(error, headers) {
    if (window.GBSlidesLedger && typeof window.GBSlidesLedger.markExportFailed === "function") {
      try { window.GBSlidesLedger.markExportFailed(error, headers); } catch (_) { /* optional */ }
    }
  }

  function markLedgerFlushPending(value) {
    if (window.GBSlidesLedger && typeof window.GBSlidesLedger.markFlushPending === "function") {
      try { window.GBSlidesLedger.markFlushPending(value !== false); } catch (_) { /* optional */ }
    }
  }

  function readResponseFailure(response) {
    if (response && typeof response.json === "function") {
      return response.json().catch(function () { return null; }).then(function (body) {
        var error = new Error((body && (body.message || body.error)) || "export failed");
        error.status = response.status;
        error.body = body || {};
        error.code = body && body.code;
        return error;
      });
    }
    var error = new Error("export failed");
    error.status = response && response.status ? response.status : 0;
    error.body = {};
    return Promise.resolve(error);
  }

  async function runExport(deckId, targetForm, revision) {
    discloseAnimationExport(format);
    gbSlidesSetExportBusy(targetForm, true);
    gbSlidesSetExportProgress(targetForm,
      gbSlidesExportT("slides-export-preparing", "Preparing {format} export…", { format: format.toUpperCase() }),
      15, "busy");
    try {
      if (format === "pdf") {
        if (typeof gbPrintHtml !== "function") {
          if (window.gbLogError) gbLogError(new Error("gbPrintHtml unavailable"), "GBSlidesExport");
          gbSlidesReportExportFailure(targetForm,
            gbSlidesExportT("slides-export-print-unavailable", "Printing is unavailable in this window. Try another format."));
          return false;
        }
        try {
          gbSlidesSetExportProgress(targetForm,
            gbSlidesExportT("slides-export-generating-html", "Generating printable HTML…"), 35, "busy");
          var response = await fetch("/api/slides/export", {
            method: "POST",
            headers: headers,
            body: JSON.stringify(gbSlidesExportBody(deckId, "html", revision)),
          });
          if (!response.ok) throw await readResponseFailure(response);
          var html = await response.text();
          gbSlidesSetExportProgress(targetForm,
            gbSlidesExportT("slides-export-preparing-print", "Preparing the print document…"), 75, "busy");
          var documentHtml = window.GBSlidesPrint.buildDocument(html);
          var assets = await gbWaitForSlidesPrintAssets(documentHtml);
          if (assets.failures && assets.failures.length) {
            reportPrintAssetFailure(targetForm, printAssetFailureMessage(assets.failures),
              function () { return retryPrint(documentHtml, targetForm); });
            return false;
          }
          gbPrintHtml(documentHtml);
          gbSlidesSetExportBusy(targetForm, false);
          gbSlidesCloseExportForm(targetForm);
        } catch (error) {
          gbSlidesReportExportFailure(targetForm, gbSlidesExportFailureMessage(error, format));
        }
        return false;
      }

      var exportHeaders = null;
      try {
        gbSlidesSetExportProgress(targetForm,
          gbSlidesExportT("slides-export-generating", "Generating {format} export…", { format: format.toUpperCase() }),
          45, "busy");
        var exportResponse = await fetch("/api/slides/export", {
          method: "POST",
          headers: headers,
          body: JSON.stringify(gbSlidesExportBody(deckId, format, revision)),
        });
        if (!exportResponse.ok) throw await readResponseFailure(exportResponse);
        exportHeaders = exportResponse.headers;
        // #4194 — read the fidelity before the browser starts the download. A
        // degraded package is named explicitly and can be cancelled so the user
        // keeps editing instead of silently losing content.
        var degraded = degradedExportDetails(exportHeaders, format);
        if (degraded) {
          gbSlidesSetExportProgress(targetForm, degraded, 70, "confirm");
          var proceed = await confirmDegradedDownload(degraded);
          if (!proceed) {
            gbSlidesSetExportBusy(targetForm, false);
            gbSlidesSetExportProgress(targetForm,
              gbSlidesExportT("slides-export-cancelled", "Export cancelled — your deck is unchanged."), null, "idle");
            return false;
          }
        }
        gbSlidesSetExportProgress(targetForm,
          gbSlidesExportT("slides-export-downloading", "Preparing the download…"), 85, "busy");
        var blob = await exportResponse.blob();
        var filename = exportFilename(format);
        if (typeof document.createElement === "function") {
          var link = document.createElement("a");
          link.href = URL.createObjectURL(blob);
          link.download = filename;
          if (document.body && document.body.appendChild) document.body.appendChild(link);
          if (typeof link.click === "function") link.click();
          if (link.remove) link.remove();
          else if (link.parentNode && link.parentNode.removeChild) link.parentNode.removeChild(link);
          setTimeout(function () { URL.revokeObjectURL(link.href); }, 4000);
        }
        if (window.GBOfficeSaveNotice && exportHeaders) {
          window.GBOfficeSaveNotice.fromHeaders(exportHeaders, {
            filename: filename,
            app: "slides"
          });
        }
        if (typeof window.GBSlidesMarkExported === "function") {
          window.GBSlidesMarkExported(exportHeaders);
        }
        gbSlidesSetExportBusy(targetForm, false);
        gbSlidesCloseExportForm(targetForm);
      } catch (error) {
        markLedgerExportFailed(error, exportHeaders);
        gbSlidesReportExportFailure(targetForm, gbSlidesExportFailureMessage(error, format));
      }
    } finally {
      gbSlidesSetExportBusy(targetForm, false);
    }
    return false;
  }

  function clearExportInFlight() {
    __gbSlidesExportInFlight[(form && form.id) || "quick-pptx"] = false;
  }

  function ensureThenExport() {
    var local = ((typeof window.gbSlidesDeckIsLocal === "function" && window.gbSlidesDeckIsLocal()) ||
      (!(window.gbSlidesDeckMeta && window.gbSlidesDeckMeta().persisted === true) &&
        window.GBSlidesClose && typeof window.GBSlidesClose.notPersisted === "function" &&
        window.GBSlidesClose.notPersisted()));
    var ensure = (window.GBSlidesClose && typeof window.GBSlidesClose.ensurePersisted === "function")
      ? window.GBSlidesClose.ensurePersisted
      : (typeof window.gbSlidesEnsurePersisted === "function" ? window.gbSlidesEnsurePersisted : null);
    if (ensure) {
      gbSlidesSetExportProgress(form,
        local ? gbSlidesExportT("slides-export-waiting-save", "Waiting for the presentation to be saved…")
          : gbSlidesExportT("slides-export-flushing", "Saving pending changes…"),
        10, "busy");
      markLedgerFlushPending(true);
      var pending = ensure({ purpose: format });
      function finishEnsure(result) {
        markLedgerFlushPending(false);
        if (!result || !result.ok) {
          clearExportInFlight();
          if (result && result.cancelled) {
            gbSlidesSetExportBusy(form, false);
            gbSlidesSetExportProgress(form,
              gbSlidesExportT("slides-export-cancelled", "Export cancelled — your deck is unchanged."), null, "idle");
            return;
          }
          markLedgerExportFailed(result || { message: "Pending changes were not saved" });
          gbSlidesReportExportFailure(form,
            (result && result.message) || gbSlidesExportFailureMessage(result, format));
          return;
        }
        if (result.id) {
          deck = result.id;
          if (form && form.dataset) form.dataset.presentationId = deck;
        }
        var ensuredRevision = gbSlidesNormalizeRevision(result.revision);
        if (ensuredRevision !== null) {
          selectedRevision = ensuredRevision;
        } else {
          var latestRevision = gbSlidesCurrentRevision();
          if (latestRevision !== null) selectedRevision = latestRevision;
        }
        runExport(deck, form, selectedRevision).then(clearExportInFlight, function (error) {
          clearExportInFlight();
          markLedgerExportFailed(error);
          gbSlidesReportExportFailure(form, gbSlidesExportFailureMessage(error, format));
        });
      }
      if (pending && typeof pending.then === "function") {
        pending.then(finishEnsure, function (error) {
          markLedgerFlushPending(false);
          clearExportInFlight();
          markLedgerExportFailed(error);
          gbSlidesReportExportFailure(form, gbSlidesExportFailureMessage(error, format));
        });
        return false;
      }
      if (pending) {
        finishEnsure(pending);
        return false;
      }
      markLedgerFlushPending(false);
    } else if (local) {
      clearExportInFlight();
      var unsaved = gbSlidesExportFailureMessage({ code: "slides_export_unsaved" }, format);
      markLedgerExportFailed({ message: unsaved });
      gbSlidesReportExportFailure(form, unsaved);
      return false;
    }
    runExport(deck, form, selectedRevision).then(clearExportInFlight, function (error) {
      clearExportInFlight();
      markLedgerExportFailed(error);
      gbSlidesReportExportFailure(form, gbSlidesExportFailureMessage(error, format));
    });
    return false;
  }

  // A double submit reuses the in-flight export instead of starting a second
  // one; the format and filename fields keep their selection on retry.
  var inFlightKey = (form && form.id) || "quick-pptx";
  if (__gbSlidesExportInFlight[inFlightKey]) return false;
  __gbSlidesExportInFlight[inFlightKey] = true;
  ensureThenExport();
  return false;
};

// #4200 — the export dialog Close control is scoped to its own Slides window.
if (typeof document !== "undefined" && typeof document.addEventListener === "function" &&
    !window.__gbSlidesExportCloseBound) {
  window.__gbSlidesExportCloseBound = true;
  document.addEventListener("click", function (event) {
    var target = event.target;
    var close = target && target.closest ? target.closest("[data-slides-export-close]") : null;
    if (!close) return;
    if (event.preventDefault) event.preventDefault();
    gbSlidesCloseExportForm(close.closest("form") || close);
  });
}

// #4194/#4197 — a direct Save PPTX action (button and Ctrl/Cmd+Shift+S). It
// flows through the same export implementation: resolves the active deck,
// flushes or asks for a destination, reads fidelity before download, and keeps
// the same copy confirmation as the export form.
window.GBSlidesSavePptx = function () {
  var quickForm = {
    id: "gb-slides-quick-pptx",
    dataset: {
      presentationId: gbSlidesActiveDeckId(null)
    },
    querySelector: function (selector) {
      if (selector.indexOf('name="format"') >= 0) return { value: "pptx" };
      return null;
    },
    closest: function () { return null; }
  };
  return window.GBSlidesExport({ preventDefault: function () {}, target: quickForm });
};
