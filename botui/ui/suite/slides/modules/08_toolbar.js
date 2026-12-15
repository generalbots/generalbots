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
    return document.querySelector('#slide-canvas [data-id="' + id + '"]');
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
    var canvas = document.getElementById("slide-canvas");
    return owner && canvas && canvas.contains(owner) ? owner : null;
  }

  function formatTarget() {
    return selectedElement() || caretElement();
  }

  function propertyOf(key) {
    return key === "font_weight" ? "fontWeight" : "fontStyle";
  }

  function currentValue(el, key) {
    if (!el) return "";
    var property = propertyOf(key);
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

  // The pressed state is read from the element every time, so it also follows
  // undo/redo, collaboration updates and a newly selected element.
  function syncToolbar() {
    var el = formatTarget();
    TOGGLES.forEach(function (spec) {
      var button = document.getElementById(spec.id);
      setPressed(button, !!el && isActive(currentValue(el, spec.key), spec.key));
    });
  }
  window.GBSlidesToolbar = { sync: syncToolbar };

  function applyLocal(el, style) {
    if (Object.prototype.hasOwnProperty.call(style, "font_weight")) {
      el.style.fontWeight = style.font_weight || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_style")) {
      el.style.fontStyle = style.font_style || "";
    }
    if (style.text_align) el.style.textAlign = style.text_align;
    if (style.color) el.style.color = style.color;
    if (style.fill) el.style.background = style.fill;
    if (style.font_size) el.style.fontSize = style.font_size + "px";
    if (style.font_family !== undefined) el.style.fontFamily = style.font_family || "";
  }

  function applyLocalOnly(style) {
    var el = selectedElement();
    if (!el) return;
    applyLocal(el, style);
  }

  function readCurrentStyle(el, keys) {
    var before = {};
    keys.forEach(function (k) {
      if (k === "font_weight") before[k] = el.style.fontWeight || "normal";
      else if (k === "font_style") before[k] = el.style.fontStyle || "normal";
      else if (k === "text_align") before[k] = el.style.textAlign || "left";
      else if (k === "color") before[k] = el.style.color || "";
      else if (k === "fill") before[k] = el.style.background || "";
      else if (k === "font_size") {
        var v = parseFloat(el.style.fontSize);
        before[k] = isFinite(v) ? v : null;
      } else if (k === "font_family") {
        before[k] = el.style.fontFamily || "";
      } else {
        before[k] = null;
      }
    });
    return before;
  }

  function persist(style) {
    var el = formatTarget();
    if (!el) return;
    var keys = Object.keys(style || {});
    var before = readCurrentStyle(el, keys);
    applyLocal(el, style);
    var after = {};
    keys.forEach(function (k) { after[k] = style[k]; });
    if (window.SlidesUndo && typeof window.SlidesUndo.recordStyleChange === "function") {
      window.SlidesUndo.recordStyleChange(el.dataset.id, before, after);
    }
    var canvas = document.getElementById("slide-canvas");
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
    }).catch(function (err) {
      console.error("[gb-slides] Failed to save toolbar style:", err);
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
      // Off clears the property instead of writing "normal": the mark leaves
      // the markup, so no later render can turn the same value back into bold.
      style[key] = active ? "" : on;
      persist(style);
      syncToolbar();
    });
  }

  function bindColor(id, styleKey) {
    var input = document.getElementById(id);
    if (!input) return;
    var trigger = document.querySelector('[data-gb-color-for="' + id + '"]');
    if (window.GBColorPicker) {
      window.GBColorPicker.enhance(input, { trigger: trigger });
    }
    input.addEventListener("gb-color-preview", function () {
      var style = {};
      style[styleKey] = input.value;
      applyLocalOnly(style);
    });
    input.addEventListener("gb-color-commit", function () {
      var style = {};
      style[styleKey] = input.value;
      persist(style);
    });
    input.addEventListener("change", function () {
      if (input._gbColorEnhanced) return;
      var style = {};
      style[styleKey] = input.value;
      persist(style);
    });
  }

  function initToolbar() {
    TOGGLES.forEach(function (spec) {
      var button = document.getElementById(spec.id);
      if (button) bindToggle(button, spec.key, spec.on);
    });
    syncToolbar();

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

    var size = document.getElementById("slFontSize");
    if (size) {
      var applySize = function () {
        var raw = String(size.value || "").replace(/[^0-9.]/g, "");
        var value = parseFloat(raw);
        if (!isFinite(value) || value <= 0) return;
        value = Math.round(value * 100) / 100;
        size.value = String(value);
        persist({ font_size: value });
      };
      size.addEventListener("change", applySize);
      size.addEventListener("blur", applySize);
      size.addEventListener("keydown", function (e) {
        if (e.key === "Enter") { e.preventDefault(); applySize(); }
      });
    }
    var family = document.getElementById("slFontFamily");
    if (family) {
      family.addEventListener("change", function () {
        persist({ font_family: family.value || "" });
      });
    }

    bindColor("slTextColor", "color");
    bindColor("slFillColor", "fill");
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
    ".slide{margin:0!important;box-shadow:none!important;break-inside:avoid;page-break-inside:avoid;overflow:hidden;}" +
    ".slide + .slide{break-before:page;page-break-before:always;}" +
    "}" +
    "</style>";
  var doc = withPage.replace(/<\/head>/i, printCss + "</head>");
  if (doc === withPage) doc = printCss + doc;
  return doc;
}

window.GBSlidesPrint = {
  pageNameFor: gbSlidePageName,
  buildDocument: gbBuildSlidesPrintDocument
};

window.GBSlidesExport = function (event) {
  event.preventDefault();
  var form = event.target;
  var formatSelect = form.querySelector('[name="format"]');
  var format = formatSelect ? formatSelect.value : "pptx";
  var deck = (form.dataset && form.dataset.presentationId) ||
    window.__SLIDES_PRESENTATION_ID || "current";
  var token = (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
    window.localStorage.getItem("gb-access-token") ||
    window.sessionStorage.getItem("gb-access-token") || "";
  var headers = { "Content-Type": "application/json" };
  if (token) headers.Authorization = "Bearer " + token;

  // #3410 — animation timing lives in the deck, not in any of the export
  // formats this server writes. Say so before handing over the file.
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
  function discloseAnimationExport() {
    if (!deckHasAnimationData() || !window.GBToasts) return;
    var message = window.gbT
      ? window.gbT("slides-export-animations-omitted",
        "Animation timing and slide transitions stay in the deck; this export does not include them.")
      : "Animation timing and slide transitions stay in the deck; this export does not include them.";
    window.GBToasts.show(window.gbT ? window.gbT("action-export", "Export") : "Export", message, "warn");
  }

  function closeExportModal() {
    var modal = form.closest ? form.closest(".sl-modal") : null;
    if (modal) modal.remove();
    else {
      var container = form.closest ? form.closest("#slides-modal-container") : null;
      if (container) container.innerHTML = "";
    }
  }

  discloseAnimationExport();
  if (format === "pdf") {
    if (typeof gbPrintHtml !== "function") {
      if (window.gbLogError) gbLogError(new Error("gbPrintHtml unavailable"), "GBSlidesExport");
      return false;
    }
    fetch("/api/slides/export", {
      method: "POST",
      headers: headers,
      body: JSON.stringify({ presentation_id: deck, format: "html" }),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.text();
      })
      .then(function (html) {
        gbPrintHtml(window.GBSlidesPrint.buildDocument(html));
        closeExportModal();
      })
      .catch(function (error) {
        if (window.GBToasts && GBToasts.show) GBToasts.show("Export", error.message, "error");
      });
    return false;
  }

  var exportHeaders = null;
  fetch("/api/slides/export", {
    method: "POST",
    headers: headers,
    body: JSON.stringify({ presentation_id: deck, format: format }),
  })
    .then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      // #3270 — the PPTX export reports whether the package was preserved or
      // rebuilt (and why) in headers; show it once the file is handed over.
      exportHeaders = response.headers;
      return response.blob();
    })
    .then(function (blob) {
      var link = document.createElement("a");
      link.href = URL.createObjectURL(blob);
      link.download = "presentation." + format;
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(function () { URL.revokeObjectURL(link.href); }, 4000);
      if (window.GBOfficeSaveNotice && exportHeaders) {
        window.GBOfficeSaveNotice.fromHeaders(exportHeaders, {
          filename: "presentation." + format,
          app: "slides"
        });
      }
      closeExportModal();
    })
    .catch(function (error) {
      if (window.GBOfficeSaveNotice) {
        window.GBOfficeSaveNotice.show(
          { success: false, message: error.message },
          { kind: "export", app: "slides" }
        );
      }
      if (window.GBToasts && GBToasts.show) GBToasts.show("Export", error.message, "error");
    });
  return false;
};
