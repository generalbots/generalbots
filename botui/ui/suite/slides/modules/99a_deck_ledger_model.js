"use strict";

// #4194 — deck diff model for the dirty-property ledger. Keeps every user
// edit class (position, rotation, fill, media, layout, notes, animation,
// paragraphs, slide media) keyed by slide part and stable source element id.
(function (window) {
  if (!window || !window.document) return;
  var doc = window.document;

  function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === null || text === undefined || text === key) text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function validDeckId() {
    var id = "";
    try {
      if (typeof window.getSlidesPresentationId === "function") id = window.getSlidesPresentationId();
    } catch (_) { id = ""; }
    if (!id) id = window.__SLIDES_PRESENTATION_ID || "";
    id = String(id || "");
    return id && id !== "current" && id !== "new" ? id : "";
  }

  function authHeaders(extra) {
    var headers = Object.assign({ Accept: "application/json" }, extra || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(doc.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

  function headerValue(headers, name) {
    if (!headers) return "";
    if (typeof headers.get === "function") return headers.get(name) || "";
    var wanted = String(name).toLowerCase();
    var keys = Object.keys(headers);
    for (var i = 0; i < keys.length; i += 1) {
      if (String(keys[i]).toLowerCase() === wanted) return headers[keys[i]] || "";
    }
    return "";
  }

  function canonical(value) {
    if (value === null || value === undefined) return "";
    if (typeof value === "string") {
      var text = value.trim();
      if (/^#[0-9a-f]{3,8}$/i.test(text)) return text.toLowerCase();
      if (/^\d{1,3}$/.test(text)) return text;
      return text;
    }
    if (typeof value === "number") {
      return isFinite(value) ? String(Math.round(value * 1000) / 1000) : String(value);
    }
    try { return JSON.stringify(value); } catch (_) { return String(value); }
  }

  var ELEMENT_FIELDS = [
    "element_type", "x", "y", "width", "height", "rotation", "locked",
    "z_index", "animations"
  ];
  var STYLE_FIELDS = [
    "fill", "stroke", "stroke_width", "opacity", "shadow", "font_family",
    "font_size", "font_weight", "font_style", "text_align", "vertical_align",
    "color", "line_height", "border_radius", "rtl", "bullet", "font_scale"
  ];
  var CONTENT_FIELDS = [
    "text", "html", "src", "shape_type", "crop", "chart_data", "table_data",
    "text_run", "paragraphs"
  ];
  var SLIDE_FIELDS = [
    "layout", "notes", "transition", "transition_config", "media"
  ];

  function elementProps(before, after) {
    var changed = [];
    if (!before || !after) return changed;
    ELEMENT_FIELDS.forEach(function (field) {
      if (canonical(before[field]) !== canonical(after[field])) changed.push(field);
    });
    var beforeStyle = before.style || {};
    var afterStyle = after.style || {};
    STYLE_FIELDS.forEach(function (field) {
      if (canonical(beforeStyle[field]) !== canonical(afterStyle[field])) changed.push("style." + field);
    });
    var beforeContent = before.content || {};
    var afterContent = after.content || {};
    CONTENT_FIELDS.forEach(function (field) {
      if (canonical(beforeContent[field]) !== canonical(afterContent[field])) {
        changed.push("content." + field);
      }
    });
    return changed;
  }

  function slideKeyFor(index) {
    try {
      var canvas = doc.getElementById("slide-canvas");
      if (canvas && String(canvas.dataset.slideId) === String(index) && canvas.dataset.slideKey) {
        return canvas.dataset.slideKey;
      }
      var thumbs = doc.querySelectorAll(".sl-thumb");
      for (var i = 0; i < thumbs.length; i += 1) {
        if (String(thumbs[i].dataset.index) === String(index) && thumbs[i].dataset.slideKey) {
          return thumbs[i].dataset.slideKey;
        }
      }
    } catch (_) { /* fall through */ }
    return "slide-" + (index + 1);
  }

  function diffDecks(baseline, current) {
    var out = [];
    var baseSlides = (baseline && baseline.slides) || [];
    var curSlides = (current && current.slides) || [];
    var maxSlides = Math.max(baseSlides.length, curSlides.length);
    for (var si = 0; si < maxSlides; si += 1) {
      var beforeSlide = baseSlides[si] || { elements: [] };
      var afterSlide = curSlides[si] || { elements: [] };
      var key = slideKeyFor(si);
      var slideProps = [];
      SLIDE_FIELDS.forEach(function (field) {
        if (canonical(beforeSlide[field]) !== canonical(afterSlide[field])) {
          slideProps.push(field);
        }
      });
      if (slideProps.length) {
        out.push({
          slideIndex: si, slideKey: key, elementId: "slide", elementType: "slide",
          change: "changed", props: slideProps
        });
      }
      if (canonical(beforeSlide.background) !== canonical(afterSlide.background)) {
        out.push({
          slideIndex: si, slideKey: key, elementId: "slide", elementType: "background",
          change: "changed", props: ["background"]
        });
      }
      var beforeEls = {};
      (beforeSlide.elements || []).forEach(function (element) { beforeEls[element.id] = element; });
      var afterEls = {};
      (afterSlide.elements || []).forEach(function (element) { afterEls[element.id] = element; });
      Object.keys(afterEls).forEach(function (id) {
        var before = beforeEls[id];
        var after = afterEls[id];
        if (!before) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: after.element_type || "element", change: "added", props: ["new"]
          });
          return;
        }
        var props = elementProps(before, after);
        if (props.length) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: after.element_type || before.element_type || "element",
            change: "changed", props: props
          });
        }
      });
      Object.keys(beforeEls).forEach(function (id) {
        if (!afterEls[id]) {
          out.push({
            slideIndex: si, slideKey: key, elementId: id,
            elementType: beforeEls[id].element_type || "element", change: "removed", props: ["removed"]
          });
        }
      });
    }
    return out;
  }

  function propLabel(prop) {
    var labels = {
      rotation: "rotation", x: "position x", y: "position y", width: "width", height: "height",
      element_type: "element type", z_index: "layer order", locked: "locked",
      animations: "animations",
      "style.fill": "fill", "style.color": "text colour", "style.font_weight": "font weight",
      "style.font_style": "font style", "style.text_align": "text alignment",
      "style.font_size": "font size", "style.font_family": "font family",
      "style.stroke": "outline", "style.stroke_width": "outline width",
      "style.opacity": "opacity", "style.shadow": "shadow",
      "style.vertical_align": "vertical alignment", "style.line_height": "line height",
      "style.border_radius": "corner radius", "style.rtl": "text direction",
      "style.bullet": "bullets", "style.font_scale": "font scale",
      "content.text": "text", "content.html": "rich text", "content.src": "media source",
      "content.chart_data": "chart data", "content.table_data": "table data",
      "content.shape_type": "shape type", "content.crop": "image crop",
      "content.text_run": "text run", "content.paragraphs": "paragraph formatting",
      notes: "notes", background: "background", layout: "layout",
      transition: "transition", transition_config: "transition settings",
      media: "slide media", removed: "removed", new: "added"
    };
    return labels[prop] || prop.replace(/^style\./, "").replace(/^content\./, "");
  }

  function featureLabel(code) {
    var labels = {
      shape_rotation_unsupported: "Shape rotation",
      picture_transform_unsupported: "Picture move / resize / replace",
      element_removed: "Removed picture / chart / object",
      element_added: "Added object",
      shape_fill_unsupported: "Shape fill / colour",
      shape_stroke_unsupported: "Shape outline",
      shape_geometry_unsupported: "Shape geometry",
      run_formatting_unsupported: "Text run formatting",
      paragraph_unanchored: "Paragraph formatting",
      paragraph_insert_unanchored: "Added paragraph",
      native_graph_incomplete: "Native chart / table content",
      media_added_unsupported: "Added media",
      media_replaced_unsupported: "Replaced media",
      notes_unanchored: "Speaker notes"
    };
    return labels[code] || String(code || tr("slides-ledger-feature", "unsupported change")).replace(/_/g, " ");
  }

  function matchingDirty(list, code) {
    var match = function (entry) {
      var type = String(entry.elementType || "").toLowerCase();
      var props = entry.props || [];
      switch (code) {
        case "shape_rotation_unsupported":
          return type !== "image" && props.indexOf("rotation") >= 0;
        case "picture_transform_unsupported":
          return type === "image" && props.some(function (p) {
            return p === "x" || p === "y" || p === "width" || p === "height" ||
              p === "rotation" || p === "content.src" || p === "content.crop";
          });
        case "element_removed":
          return entry.change === "removed";
        case "element_added":
          return entry.change === "added";
        case "shape_fill_unsupported":
          return props.indexOf("style.fill") >= 0 || props.indexOf("style.color") >= 0;
        case "shape_stroke_unsupported":
          return props.indexOf("style.stroke") >= 0 || props.indexOf("style.stroke_width") >= 0;
        case "shape_geometry_unsupported":
          return props.indexOf("content.shape_type") >= 0 || props.indexOf("width") >= 0 ||
            props.indexOf("height") >= 0;
        case "native_graph_incomplete":
          return type === "chart" || type === "table";
        case "run_formatting_unsupported":
        case "paragraph_unanchored":
        case "paragraph_insert_unanchored":
          return props.indexOf("content.text") >= 0 || props.indexOf("content.paragraphs") >= 0 ||
            props.indexOf("content.text_run") >= 0;
        case "media_added_unsupported":
          return entry.change === "added" && (type === "image" || type === "video");
        case "media_replaced_unsupported":
          return type === "image" && props.indexOf("content.src") >= 0;
        case "notes_unanchored":
          return props.indexOf("notes") >= 0;
        default:
          return true;
      }
    };
    var selected = list.filter(match);
    return selected.length ? selected : list;
  }

  function warningDetails(codes, dirtyList) {
    var list = dirtyList || [];
    var codeList = String(codes || "").split(",").map(function (code) {
      return code.trim();
    }).filter(Boolean);
    var lines = [];
    var seen = {};
    var slides = {};
    if (!codeList.length) {
      list.forEach(function (entry) {
        slides[entry.slideIndex + 1] = true;
        var key = "slide:" + entry.slideIndex + ":" + entry.elementId;
        if (!seen[key]) {
          seen[key] = true;
          lines.push({
            slide: entry.slideIndex + 1,
            slideKey: entry.slideKey,
            elementId: entry.elementId,
            features: entry.props.map(propLabel)
          });
        }
      });
      return { codes: [], lines: lines, slides: Object.keys(slides).map(Number), text: lines.map(function (line) {
        return tr("slides-ledger-warning-line", "Slide {slide} ({element}): {features}", {
          slide: line.slide, element: line.elementId, features: line.features.join(", ")
        });
      }).join("; ") };
    }
    codeList.forEach(function (code) {
      var entries = matchingDirty(list, code);
      var slidesForCode = [];
      entries.forEach(function (entry) {
        var slideNo = entry.slideIndex + 1;
        if (slidesForCode.indexOf(slideNo) < 0) slidesForCode.push(slideNo);
        slides[slideNo] = true;
        var key = code + ":" + slideNo;
        if (!seen[key]) {
          seen[key] = true;
          lines.push({
            code: code,
            feature: featureLabel(code),
            slide: slideNo,
            slideKey: entry.slideKey,
            elementId: entry.elementId,
            props: (entry.props || []).map(propLabel)
          });
        }
      });
      if (!slidesForCode.length) {
        var unknownKey = code + ":unknown";
        if (!seen[unknownKey]) {
          seen[unknownKey] = true;
          lines.push({ code: code, feature: featureLabel(code), slide: null });
        }
      }
    });
    var text = lines.map(function (line) {
      var feature = line.feature + (line.code ? " (" + line.code + ")" : "");
      if (line.slide) {
        return tr("slides-ledger-warning-code-line",
          "Slide {slide} · {element} · {features}", {
            slide: line.slide,
            element: line.elementId || tr("slides-ledger-slide-level", "slide"),
            features: feature
          });
      }
      return feature;
    }).join("; ");
    return {
      codes: codeList,
      lines: lines,
      slides: Object.keys(slides).map(Number),
      text: text
    };
  }

  window.GBSlidesLedgerModel = {
    tr: tr,
    canonical: canonical,
    validDeckId: validDeckId,
    authHeaders: authHeaders,
    headerValue: headerValue,
    elementProps: elementProps,
    slideKeyFor: slideKeyFor,
    diffDecks: diffDecks,
    propLabel: propLabel,
    featureLabel: featureLabel,
    matchingDirty: matchingDirty,
    warningDetails: warningDetails
  };
})(typeof window !== "undefined" ? window : null);
