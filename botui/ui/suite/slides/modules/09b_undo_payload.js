"use strict";
/*
 * The element snapshot an undo of a *delete* or a *text edit* replays (#3210,
 * #4187). `09_undo.js` records the element as it was before removal/change;
 * this module builds the complete typed element from the live DOM node. Rich
 * paragraphs and per-run formatting are captured so undo/redo of a mixed-run
 * edit restores both weights instead of a flattened sentence.
 */
(function (window) {
  function rgbToHex(rgb) {
    if (!rgb) return "";
    var text = String(rgb).trim();
    var m = text.match(/rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)/i);
    if (!m) return text;
    function h(n) { n = Math.max(0, Math.min(255, parseInt(n, 10) || 0)); return ("0" + n.toString(16)).slice(-2); }
    return "#" + h(m[1]) + h(m[2]) + h(m[3]);
  }

  function parsedNumber(value) {
    var number = parseFloat(value);
    return isFinite(number) ? number : null;
  }

  function styleFromElement(el) {
    var style = {};
    if (!el || !el.style) return style;
    if (el.style.fontWeight) style.font_weight = el.style.fontWeight;
    if (el.style.fontStyle) style.font_style = el.style.fontStyle;
    if (el.style.textAlign) style.text_align = el.style.textAlign;
    if (el.style.color) style.color = rgbToHex(el.style.color) || el.style.color;
    var fillRaw = el.style.backgroundColor || el.style.background || "";
    if (fillRaw && String(fillRaw) !== "transparent" && String(fillRaw) !== "none") {
      style.fill = rgbToHex(fillRaw) || fillRaw;
    }
    var fs = parseFloat(el.style.fontSize);
    if (isFinite(fs)) style.font_size = fs;
    var ff = el.style.fontFamily;
    if (ff) style.font_family = ff.replace(/["']/g, "");
    var lh = parsedNumber(el.style.lineHeight);
    if (lh !== null) style.line_height = lh;
    var radius = parsedNumber(el.style.borderRadius);
    if (radius !== null) style.border_radius = radius;
    var opacity = parsedNumber(el.style.opacity);
    if (opacity !== null) style.opacity = opacity;
    if (el.style.alignItems) {
      var align = String(el.style.alignItems).toLowerCase();
      if (align === "center") style.vertical_align = "middle";
      else if (align === "flex-end" || align === "end") style.vertical_align = "bottom";
      else if (align === "flex-start" || align === "start") style.vertical_align = "top";
    }
    if (el.style.direction === "rtl" || (el.getAttribute && el.getAttribute("dir") === "rtl")) {
      style.rtl = true;
    } else if (el.style.direction === "ltr") {
      style.rtl = false;
    }
    var bullet = null;
    if (el.dataset && el.dataset.bullet) bullet = el.dataset.bullet;
    if (!bullet && el.querySelector) {
      var bulletNode = el.querySelector("[data-bullet]");
      if (bulletNode && bulletNode.getAttribute) bullet = bulletNode.getAttribute("data-bullet");
    }
    if (bullet) style.bullet = bullet;
    return style;
  }

  function parseRunStyle(node, inherited) {
    var out = {};
    Object.keys(inherited || {}).forEach(function (key) { out[key] = inherited[key]; });
    if (!node) return out;
    var tag = String(node.tagName || "").toLowerCase();
    if (tag === "b" || tag === "strong") out.bold = true;
    if (tag === "i" || tag === "em") out.italic = true;
    if (tag === "u") out.underline = true;
    var attrBold = node.getAttribute && node.getAttribute("data-bold");
    if (attrBold === "true") out.bold = true;
    else if (attrBold === "false") out.bold = false;
    var attrItalic = node.getAttribute && node.getAttribute("data-italic");
    if (attrItalic === "true") out.italic = true;
    else if (attrItalic === "false") out.italic = false;
    if (!node.style) return out;
    var weight = String(node.style.fontWeight || "").toLowerCase();
    if (weight) {
      if (weight === "bold" || weight === "bolder") out.bold = true;
      else if (weight === "normal" || weight === "400") out.bold = false;
      else if (parseInt(weight, 10) >= 600) out.bold = true;
      else if (parseInt(weight, 10) > 0) out.bold = false;
    }
    var fs = String(node.style.fontStyle || "").toLowerCase();
    if (fs) {
      if (fs === "italic" || fs === "oblique") out.italic = true;
      else if (fs === "normal") out.italic = false;
    }
    if (node.style.textDecoration && String(node.style.textDecoration).indexOf("underline") >= 0) out.underline = true;
    if (node.style.color) out.color = rgbToHex(node.style.color) || node.style.color;
    var bg = node.style.backgroundColor || node.style.background;
    if (bg && String(bg) !== "transparent" && !/rgba\([^)]*,\s*0(?:\.0+)?\s*\)/.test(String(bg))) {
      out.highlight = rgbToHex(bg) || bg;
    }
    var size = parsedNumber(node.style.fontSize);
    if (size !== null) out.font_size = size;
    var family = node.style.fontFamily;
    if (family) out.font_family = String(family).replace(/["']/g, "");
    return out;
  }

  function runFromStyle(text, style) {
    var run = { text: text || "" };
    if (style.bold === true || style.bold === false) run.bold = style.bold;
    if (style.italic === true || style.italic === false) run.italic = style.italic;
    if (style.underline === true) run.underline = true;
    if (style.color) run.color = style.color;
    if (style.highlight) run.highlight = style.highlight;
    if (style.font_size !== undefined && style.font_size !== null) run.font_size = style.font_size;
    if (style.font_family) run.font_family = style.font_family;
    return run;
  }

  function sameRunStyle(a, b) {
    var keys = ["bold", "italic", "underline", "color", "highlight", "font_size", "font_family"];
    for (var i = 0; i < keys.length; i += 1) {
      if (JSON.stringify(a[keys[i]]) !== JSON.stringify(b[keys[i]])) return false;
    }
    return true;
  }

  function collectRuns(node, inherited, runs) {
    if (!node) return;
    if (node.nodeType === 3) {
      var value = String(node.nodeValue || "");
      if (!value) return;
      var run = runFromStyle(value, inherited);
      var last = runs[runs.length - 1];
      if (last && sameRunStyle(last, run)) last.text += value;
      else runs.push(run);
      return;
    }
    if (node.nodeType !== 1) return;
    var cls = " " + String(node.className || "") + " ";
    if (cls.indexOf(" sl-bullet ") >= 0 || (node.getAttribute && node.getAttribute("aria-hidden") === "true")) return;
    var tag = String(node.tagName || "").toLowerCase();
    if (tag === "br") {
      var lastRun = runs[runs.length - 1];
      if (lastRun) lastRun.text += "\n";
      else runs.push({ text: "\n" });
      return;
    }
    var style = parseRunStyle(node, inherited);
    var kids = node.childNodes || [];
    for (var i = 0; i < kids.length; i += 1) collectRuns(kids[i], style, runs);
  }

  function paragraphFromNode(node) {
    var paragraph = { runs: [] };
    if (!node) return paragraph;
    if (node.style) {
      if (node.style.textAlign) paragraph.align = node.style.textAlign;
      var lh = parsedNumber(node.style.lineHeight);
      if (lh !== null) paragraph.line_height = lh;
      if (node.style.direction === "rtl") paragraph.rtl = true;
      if (node.style.direction === "ltr") paragraph.rtl = false;
    }
    if ((node.getAttribute && node.getAttribute("dir") === "rtl") || (node.dataset && node.dataset.dir === "rtl")) {
      paragraph.rtl = true;
    }
    var bullet = (node.dataset && node.dataset.bullet) ||
      (node.getAttribute && node.getAttribute("data-bullet"));
    if (bullet) {
      paragraph.bullet = bullet;
      if ((node.dataset && node.dataset.list === "numbered") ||
          (node.getAttribute && node.getAttribute("data-list") === "numbered")) {
        paragraph.numbered = true;
      }
    }
    collectRuns(node, {}, paragraph.runs);
    return paragraph;
  }

  function inlineFallbackText(host) {
    if (window.SlidesTextEditing && typeof window.SlidesTextEditing.serialize === "function") {
      return window.SlidesTextEditing.serialize(host);
    }
    return (host && host.textContent) || "";
  }

  function paragraphsFromElement(el) {
    var host = (el && el.querySelector && el.querySelector(".sl-text")) || el;
    if (!host) return [];
    var nodes = host.querySelectorAll ? host.querySelectorAll("p, h1, h2, h3, li") : [];
    var paragraphs = [];
    if (nodes && nodes.length) {
      for (var i = 0; i < nodes.length; i += 1) paragraphs.push(paragraphFromNode(nodes[i]));
      return paragraphs;
    }
    if (el && el.querySelectorAll && el !== host) {
      var inner = el.querySelectorAll("p, h1, h2, h3, li");
      if (inner && inner.length) {
        for (var j = 0; j < inner.length; j += 1) paragraphs.push(paragraphFromNode(inner[j]));
        return paragraphs;
      }
    }
    var text = inlineFallbackText(host);
    if (!text) return [];
    return String(text).split("\n").map(function (line) {
      return { runs: line ? [{ text: line }] : [] };
    });
  }

  function plainParagraphText(paragraph) {
    return (paragraph.runs || []).map(function (run) { return run.text || ""; }).join("");
  }

  function contentFromElement(el) {
    var type = (el.dataset && el.dataset.type) || "text";
    var content = {};
    if (type === "text" || type === "title") {
      var paragraphs = paragraphsFromElement(el);
      content.paragraphs = paragraphs;
      content.text = paragraphs.map(plainParagraphText).join("\n");
      var host = (el.querySelector && el.querySelector(".sl-text")) || el;
      if (host && host.innerHTML && !paragraphs.length) content.html = host.innerHTML;
      var formatted = window.GBSlidesFormattedRangeUi;
      if (formatted && typeof formatted.textRunFor === "function") {
        var selection = formatted.textRunFor(el, content);
        if (selection) content.text_run = selection;
      } else if (el && el._gbTextRun) {
        content.text_run = JSON.parse(JSON.stringify(el._gbTextRun));
      }
    } else if (type === "shape") {
      content.shape_type = (el.dataset.shapeType || (el.getAttribute && el.getAttribute("data-shape-type")) || "rectangle");
    } else if (type === "image") {
      var img = el.querySelector && el.querySelector("img");
      if (img) content.src = img.getAttribute("src") || "";
    }
    return content;
  }

  /** Complete typed `SlideElement` snapshot of a live canvas node. */
  function elementSnapshot(el) {
    if (!el) return null;
    var type = (el.dataset && el.dataset.type) || "shape";
    return {
      id: (el.dataset && el.dataset.id) || el.id || "",
      element_type: type,
      x: parseFloat(el.style && el.style.left) || 0,
      y: parseFloat(el.style && el.style.top) || 0,
      width: parseFloat(el.style && el.style.width) || el.offsetWidth || 120,
      height: parseFloat(el.style && el.style.height) || el.offsetHeight || 80,
      rotation: parseFloat((el.dataset && el.dataset.rotation) || "0") || 0,
      content: contentFromElement(el),
      style: styleFromElement(el),
      animations: [],
      z_index: parseInt(el.style && el.style.zIndex, 10) || 0,
      locked: false
    };
  }

  /**
   * `POST /api/slides/element/add` body for the element found at `slideIndex`
   * of `deckId` — the deck the element was deleted from.
   */
  function build(el, slideIndex, deckId) {
    if (!el) return null;
    var element = elementSnapshot(el);
    var type = element.element_type;
    var payload = {
      presentation_id: deckId,
      slide_index: slideIndex,
      element: element
    };
    payload.element_id = element.id;
    payload.element_type = type;
    payload.x = element.x; payload.y = element.y;
    payload.width = element.width; payload.height = element.height;
    payload.rotation = element.rotation;
    if (element.content.text) payload.text = element.content.text;
    if (element.content.shape_type) payload.shape_type = element.content.shape_type;
    if (element.content.src) payload.src = element.content.src;
    return payload;
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function cssColor(value) {
    var raw = String(value === null || value === undefined ? "" : value).trim();
    if (!raw) return "";
    if (/^[0-9a-fA-F]{3}$/.test(raw) || /^[0-9a-fA-F]{6}$/.test(raw)) return "#" + raw;
    return raw;
  }

  function runHtml(run) {
    var style = "";
    if (run.bold === true) style += "font-weight:700;";
    else if (run.bold === false) style += "font-weight:400;";
    if (run.italic === true) style += "font-style:italic;";
    else if (run.italic === false) style += "font-style:normal;";
    if (run.underline === true) style += "text-decoration:underline;";
    if (run.color) style += "color:" + escapeHtml(cssColor(run.color)) + ";";
    if (run.highlight) style += "background-color:" + escapeHtml(cssColor(run.highlight)) + ";";
    if (run.font_size) style += "font-size:" + Number(run.font_size) + "px;";
    if (run.font_family) style += "font-family:" + escapeHtml(run.font_family) + ";";
    var text = String(run.text || "");
    var segments = text.split("\n");
    var out = "";
    for (var i = 0; i < segments.length; i += 1) {
      if (i > 0) out += "<br>";
      if (segments[i]) {
        out += '<span class="sl-run"' + (run.bold === true ? ' data-bold="true"' : (run.bold === false ? ' data-bold="false"' : "")) +
          (run.italic === true ? ' data-italic="true"' : (run.italic === false ? ' data-italic="false"' : "")) +
          ' style="' + style + '">' + escapeHtml(segments[i]) + "</span>";
      }
    }
    return out;
  }

  function renderTextInto(el, content) {
    if (!el || !content) return false;
    var host = (el.querySelector && el.querySelector(".sl-text")) || el;
    if (!host) return false;
    var paragraphs = content.paragraphs || [];
    if (!paragraphs.length && content.text) {
      paragraphs = String(content.text).split("\n").map(function (line) {
        return { runs: line ? [{ text: line }] : [] };
      });
    }
    if (paragraphs.length && host) {
      var hostIsText = host.className && (" " + String(host.className) + " ").indexOf(" sl-text ") >= 0;
      var html = hostIsText ? "" : '<div class="sl-text">';
      paragraphs.forEach(function (paragraph) {
        var style = "margin:0;padding:0;width:100%;white-space:pre-wrap;";
        if (paragraph.align) style += "text-align:" + escapeHtml(paragraph.align) + ";";
        if (paragraph.line_height) style += "line-height:" + Number(paragraph.line_height) + ";";
        if (paragraph.rtl) style += "direction:rtl;";
        var attrs = "";
        var glyph = "";
        if (paragraph.rtl) attrs += ' dir="rtl"';
        if (paragraph.bullet) {
          glyph = paragraph.bullet === "auto" ? "•" : paragraph.bullet;
          attrs += ' data-bullet="' + escapeHtml(glyph) + '"';
          if (paragraph.numbered) attrs += ' data-list="numbered"';
          style += "position:relative;" + (paragraph.rtl ? "padding-right:1.2em;" : "padding-left:1.2em;");
        }
        var marker = glyph ? '<span class="sl-bullet" aria-hidden="true" style="position:absolute;' +
          (paragraph.rtl ? "right" : "left") + ':0;">' + escapeHtml(glyph) + "</span>" : "";
        var runs = (paragraph.runs || []).map(runHtml).join("");
        html += '<p class="sl-paragraph"' + attrs + ' style="' + style + '">' + marker + runs + "</p>";
      });
      if (!hostIsText) html += "</div>";
      host.innerHTML = html;
      return true;
    }
    if (content.text !== undefined && host) host.textContent = content.text || "";
    return true;
  }

  /** Optimistically paint an element snapshot before the refresh arrives. */
  function applyToElement(el, element) {
    if (!el || !element) return false;
    if (element.x !== undefined && element.x !== null) el.style.left = element.x + "px";
    if (element.y !== undefined && element.y !== null) el.style.top = element.y + "px";
    if (element.width !== undefined && element.width !== null) el.style.width = element.width + "px";
    if (element.height !== undefined && element.height !== null) el.style.height = element.height + "px";
    if (element.rotation !== undefined && element.rotation !== null) {
      el.dataset.rotation = String(element.rotation);
      if (el.style.transform !== undefined) el.style.transform = "rotate(" + element.rotation + "deg)";
    }
    if (element.style) {
      if (Object.prototype.hasOwnProperty.call(element.style, "fill")) {
        el.style.background = element.style.fill || "";
      }
      if (Object.prototype.hasOwnProperty.call(element.style, "color")) el.style.color = element.style.color || "";
      if (Object.prototype.hasOwnProperty.call(element.style, "font_weight")) el.style.fontWeight = element.style.font_weight || "";
      if (Object.prototype.hasOwnProperty.call(element.style, "font_style")) el.style.fontStyle = element.style.font_style || "";
      if (Object.prototype.hasOwnProperty.call(element.style, "text_align")) el.style.textAlign = element.style.text_align || "";
      if (Object.prototype.hasOwnProperty.call(element.style, "line_height")) el.style.lineHeight = element.style.line_height || "";
      if (Object.prototype.hasOwnProperty.call(element.style, "border_radius")) {
        el.style.borderRadius = (element.style.border_radius === null ? "" : element.style.border_radius + "px");
      }
      if (Object.prototype.hasOwnProperty.call(element.style, "rtl")) {
        el.style.direction = element.style.rtl ? "rtl" : "ltr";
        if (el.setAttribute) el.setAttribute("dir", element.style.rtl ? "rtl" : "ltr");
      }
      if (Object.prototype.hasOwnProperty.call(element.style, "bullet")) {
        if (el.dataset) el.dataset.bullet = element.style.bullet || "";
      }
    }
    if (el._gbRangeEdit) el._gbRangeEdit = null;
    if (element.content) {
      el._gbTextRun = element.content.text_run && typeof element.content.text_run === "object"
        ? JSON.parse(JSON.stringify(element.content.text_run))
        : null;
      renderTextInto(el, element.content);
    }
    return true;
  }

  window.SlidesUndoPayload = {
    build: build,
    rgbToHex: rgbToHex,
    styleFromElement: styleFromElement,
    contentFromElement: contentFromElement,
    elementSnapshot: elementSnapshot,
    renderTextInto: renderTextInto,
    applyToElement: applyToElement
  };
})(typeof window !== "undefined" ? window : globalThis);
