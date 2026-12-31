"use strict";
/*
 * #3716 — reconnect and explicit-resync catch-up for Slides.
 *
 * Slide edits travel as `slide_update` deltas while the socket is connected.
 * A peer that reconnects (or that the server tells to resync after its room
 * buffer lagged) missed those deltas. Fetch the authoritative deck once and
 * merge each element's geometry/text/style into the live canvas; structural
 * differences (added/removed elements or slides) reload only the current slide
 * view in place instead of reloading the whole page.
 */
(function (window) {
  var inFlight = null;
  var inFlightId = "";

  function activeCanvas() {
    if (typeof window.gbSlidesActiveCanvas === "function") {
      var canvas = window.gbSlidesActiveCanvas();
      if (canvas) return canvas;
    }
    if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
      var live = window.SlideCanvas.activeCanvas();
      if (live) return live;
    }
    return document.getElementById("slide-canvas");
  }

  function currentDeckId() {
    var id = window.__SLIDES_PRESENTATION_ID || "";
    if (!id) {
      var canvas = activeCanvas();
      var view = canvas && canvas.closest ? canvas.closest(".sl-view[data-presentation-id]") : null;
      id = view && view.dataset ? view.dataset.presentationId || "" : "";
    }
    if (!id && typeof window.getSlidesPresentationId === "function") {
      id = window.getSlidesPresentationId() || "";
    }
    return id && id !== "current" && id !== "new" ? String(id) : "";
  }

  function headers() {
    var base = {};
    if (window.GBSidebarConvos && typeof window.GBSidebarConvos.authHeaders === "function") {
      base = window.GBSidebarConvos.authHeaders() || {};
    } else if (window.GBSession && typeof window.GBSession.token === "function") {
      var token = window.GBSession.token();
      if (token) base.Authorization = "Bearer " + token;
    }
    return base;
  }

  function fetchDeck(id) {
    var request = typeof window.fetch === "function" ? window.fetch.bind(window) : null;
    if (!request) return Promise.resolve(null);
    return Promise.resolve(request("/api/slides/" + encodeURIComponent(id), {
      method: "GET",
      headers: headers(),
      credentials: "same-origin"
    })).then(function (response) {
      return response && response.ok ? response.json() : null;
    }).catch(function () { return null; });
  }

  function elementUpdateOf(element) {
    if (!element || !element.id) return null;
    var update = {
      element_id: element.id,
      element_type: element.element_type,
      x: element.x,
      y: element.y,
      width: element.width,
      height: element.height,
      rotation: element.rotation
    };
    if (element.content && typeof element.content.text === "string") {
      update.text = element.content.text;
    }
    // #4187 — carry the structured paragraphs/runs/bullet/RTL so resync paints
    // the same DOM as the server fragment instead of flattening to plain text.
    if (element.content && typeof element.content === "object") {
      update.content = element.content;
    }
    if (element.style && typeof element.style === "object") {
      update.style = element.style;
    }
    return update;
  }
  function normalizeColor(value) {
    var raw = String(value === null || value === undefined ? "" : value).trim();
    if (!raw) return "";
    if (/^[0-9a-fA-F]{3}$/.test(raw) || /^[0-9a-fA-F]{6}$/.test(raw)) return "#" + raw;
    return raw;
  }
  // #4186 — keep the authored family but restore the server's local fallback
  // stack; applying the raw model family overwrote Arial/Calibri stacks.
  var FONT_FALLBACKS = {
    arial: 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif',
    helvetica: 'Helvetica, Arial, "Liberation Sans", sans-serif',
    calibri: 'Calibri, Carlito, "Segoe UI", Arial, "Liberation Sans", sans-serif',
    aptos: 'Aptos, Carlito, Calibri, "Segoe UI", sans-serif',
    "aptos display": 'Aptos Display, Carlito, Calibri, "Segoe UI", sans-serif',
    cambria: 'Cambria, Caladea, Georgia, "Liberation Serif", serif',
    "times new roman": '"Times New Roman", "Liberation Serif", Times, serif',
    georgia: 'Georgia, "Liberation Serif", Times, serif',
    "courier new": '"Courier New", "Liberation Mono", Courier, monospace',
    consolas: 'Consolas, "Liberation Mono", Menlo, monospace',
    verdana: 'Verdana, "DejaVu Sans", "Liberation Sans", sans-serif',
    tahoma: 'Tahoma, "DejaVu Sans", "Liberation Sans", sans-serif',
    "trebuchet ms": '"Trebuchet MS", "DejaVu Sans", "Liberation Sans", sans-serif',
    "segoe ui": '"Segoe UI", Carlito, Arial, "Liberation Sans", sans-serif'
  };
  function fontStack(value) {
    var raw = String(value === null || value === undefined ? "" : value).trim();
    if (!raw) return "";
    if (raw.indexOf("var(") >= 0) return raw.replace(/[;{}<>\\]/g, "").trim();
    var first = raw.split(",")[0].trim().replace(/^["']|["']$/g, "").toLowerCase();
    if (FONT_FALLBACKS[first]) return FONT_FALLBACKS[first];
    var cleaned = raw.replace(/["']/g, "");
    return /(sans-serif|serif|monospace|system-ui|cursive|fantasy)\s*$/i.test(cleaned)
      ? cleaned : cleaned + ", sans-serif";
  }
  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function tokenizedText(text) {
    var parts = String(text === null || text === undefined ? "" : text).match(/\s+|\S+/g) || [];
    var out = "";
    for (var i = 0; i < parts.length; i += 1) {
      var part = parts[i];
      out += /^\s+$/.test(part) ? escapeHtml(part)
        : (/[0-9]/.test(part) ? '<span class="sl-nowrap">' + escapeHtml(part) + "</span>" : escapeHtml(part));
    }
    return out;
  }
  function runHtml(run) {
    var style = "", dataBold = "", dataItalic = "";
    if (run.bold === true) { style += "font-weight:700;"; dataBold = ' data-bold="true"'; }
    else if (run.bold === false) { style += "font-weight:400;"; dataBold = ' data-bold="false"'; }
    if (run.italic === true) { style += "font-style:italic;"; dataItalic = ' data-italic="true"'; }
    else if (run.italic === false) { style += "font-style:normal;"; dataItalic = ' data-italic="false"'; }
    if (run.underline === true) style += "text-decoration:underline;";
    if (run.color) style += "color:" + escapeHtml(normalizeColor(run.color)) + ";";
    if (run.highlight) style += "background-color:" + escapeHtml(normalizeColor(run.highlight)) + ";";
    if (run.font_size) style += "font-size:" + Number(run.font_size) + "px;";
    if (run.font_family) style += "font-family:" + escapeHtml(fontStack(run.font_family)) + ";";
    var segments = String(run.text || "").split("\n"), out = "";
    for (var i = 0; i < segments.length; i += 1) {
      if (i > 0) out += "<br>";
      if (segments[i]) {
        out += '<span class="sl-run"' + dataBold + dataItalic + ' style="' + style + '">' +
          tokenizedText(segments[i]) + "</span>";
      }
    }
    return out;
  }
  function paragraphsFor(content) {
    if (content && Array.isArray(content.paragraphs) && content.paragraphs.length) return content.paragraphs;
    var text = content && typeof content.text === "string" ? content.text : "";
    if (!text) return [];
    return text.split("\n").map(function (line) {
      return { runs: line ? [{ text: line }] : [] };
    });
  }
  function renderRichTextInto(el, content, style) {
    if (!el || !content) return false;
    var host = el.querySelector ? el.querySelector(".sl-text") : null;
    var paragraphs = paragraphsFor(content);
    if (paragraphs.length) {
      var baseAlign = (style && style.text_align) || "left";
      var baseRtl = !!(style && style.rtl);
      var baseBullet = style && style.bullet;
      var baseLineHeight = style && style.line_height;
      var html = "";
      paragraphs.forEach(function (paragraph) {
        var align = paragraph.align || baseAlign;
        var safeAlign = /^(center|centre|middle)$/i.test(align) ? "center" :
          (/^(right|end)$/i.test(align) ? "right" : (/^(justify|just)$/i.test(align) ? "justify" : "left"));
        var rtl = paragraph.rtl !== undefined && paragraph.rtl !== null ? !!paragraph.rtl : baseRtl;
        var lineHeight = paragraph.line_height || baseLineHeight;
        var bullet = paragraph.bullet || (baseBullet && baseBullet !== "none" ? baseBullet : "");
        var css = "margin:0;padding:0;width:100%;text-align:" + safeAlign +
          ";overflow-wrap:break-word;word-break:normal;line-break:auto;hyphens:none;white-space:pre-wrap;";
        if (rtl) css += "direction:rtl;unicode-bidi:isolate;";
        if (lineHeight) css += "line-height:" + Number(lineHeight) + ";";
        var attrs = "", marker = "";
        if (bullet) {
          var glyph = bullet === "auto" ? "•" : bullet;
          css += "position:relative;" + (rtl ? "padding-right:1.2em;" : "padding-left:1.2em;");
          marker = '<span class="sl-bullet" aria-hidden="true" style="position:absolute;' +
            (rtl ? "right" : "left") + ':0;">' + escapeHtml(glyph) + "</span>";
          attrs += ' data-bullet="' + escapeHtml(glyph) + '"' +
            (bullet === "auto" ? ' data-list="numbered"' : ' data-list="bullet"');
        }
        if (rtl) attrs += ' dir="rtl"';
        var runs = (paragraph.runs || []).map(runHtml).join("");
        html += '<p class="sl-paragraph"' + attrs + ' style="' + css + '">' + marker + runs + "</p>";
      });
      if (host) { host.innerHTML = html; return true; }
      if (Array.isArray(content.paragraphs) && content.paragraphs.length) {
        el.innerHTML = '<div class="sl-text">' + html + "</div>";
        return true;
      }
    }
    if (typeof content.text === "string") {
      var target = host || (el.querySelector ? el.querySelector("p, h1, h2, h3") : null) || el;
      if (target.textContent !== content.text) target.textContent = content.text;
      return true;
    }
    return false;
  }
  function isTextElement(el, update) {
    var type = (el && el.dataset && el.dataset.type) || (update && update.element_type) || "text";
    type = String(type).toLowerCase();
    if (type === "chart" || type === "table" || type === "image" || type === "media") return false;
    if (el && typeof el.querySelector === "function" &&
        (el.querySelector(".gbch-chart") || el.querySelector("table") ||
         el.querySelector(".picture-crop") || el.querySelector("img"))) return false;
    return type === "text" || type === "title" || type === "shape";
  }
  function applyStyle(el, style) {
    if (!el || !style || typeof style !== "object") return false;
    var changed = false;
    function set(prop, value, suffix) {
      if (value === undefined || value === null || value === "") return;
      var next = suffix ? String(value) + suffix : String(value);
      if (el.style && el.style[prop] !== next) {
        el.style[prop] = next;
        changed = true;
      }
    }
    set("fontWeight", style.font_weight);
    set("fontStyle", style.font_style);
    set("textAlign", style.text_align);
    set("color", style.color ? normalizeColor(style.color) : style.color);
    set("background", style.fill ? normalizeColor(style.fill) : style.fill);
    set("fontSize", style.font_size, "px");
    if (style.font_family !== undefined && style.font_family !== null && style.font_family !== "") {
      set("fontFamily", fontStack(style.font_family));
    }
    var lineHeight = Number(style.line_height);
    if (style.line_height !== undefined && style.line_height !== null && style.line_height !== "" &&
        isFinite(lineHeight) && lineHeight > 0) set("lineHeight", lineHeight);
    var radius = Number(style.border_radius);
    if (style.border_radius !== undefined && style.border_radius !== null && style.border_radius !== "" &&
        isFinite(radius) && radius >= 0) set("borderRadius", radius, "px");
    if (style.vertical_align) {
      var vertical = String(style.vertical_align).toLowerCase();
      var alignItems = vertical === "middle" || vertical === "center" ? "center" :
        (vertical === "bottom" || vertical === "end" ? "flex-end" : "flex-start");
      set("alignItems", alignItems);
    }
    if (style.rtl !== undefined && style.rtl !== null) {
      var direction = style.rtl ? "rtl" : "ltr";
      if (el.style && el.style.direction !== direction) {
        el.style.direction = direction;
        changed = true;
      }
      if (el.setAttribute) el.setAttribute("dir", direction);
    }
    if (style.bullet !== undefined && style.bullet !== null) {
      if (el.dataset) {
        if (style.bullet) {
          el.dataset.bullet = style.bullet;
        } else {
          delete el.dataset.bullet;
          if (el.removeAttribute) el.removeAttribute("data-bullet");
        }
      }
    }
    if (style.opacity !== undefined && style.opacity !== null) {
      var opacity = Number(style.opacity);
      if (isFinite(opacity)) set("opacity", Math.max(0, Math.min(1, opacity)));
    }
    return changed;
  }
  function applyElementUpdate(el, update) {
    if (!el || !update) return false;
    var changed = false;
    function px(prop, value) {
      if (value === undefined || value === null) return;
      var n = Number(value);
      if (!isFinite(n)) return;
      var next = n + "px";
      if (el.style && el.style[prop] !== next) {
        el.style[prop] = next;
        changed = true;
      }
    }
    px("left", update.x);
    px("top", update.y);
    px("width", update.width);
    px("height", update.height);
    if (update.rotation !== undefined && update.rotation !== null && isFinite(Number(update.rotation))) {
      var rotation = Number(update.rotation);
      var nextTransform = "rotate(" + rotation + "deg)";
      if (el.dataset && String(el.dataset.rotation) !== String(rotation)) {
        el.dataset.rotation = String(rotation);
        changed = true;
      }
      if (el.style && el.style.transform !== nextTransform) {
        el.style.transform = nextTransform;
        changed = true;
      }
      if (window.SlideCanvas && typeof window.SlideCanvas.updateRotationInput === "function") {
        window.SlideCanvas.updateRotationInput(el);
      }
    }
    var textLike = isTextElement(el, update);
    if (textLike && (typeof update.text === "string" || (update.content && typeof update.content === "object"))) {
      var content = update.content && typeof update.content === "object"
        ? update.content
        : { text: typeof update.text === "string" ? update.text : "" };
      var rendered = renderRichTextInto(el, content, update.style || {});
      if (!rendered && typeof update.text === "string") {
        var host = el.querySelector ? el.querySelector(".sl-text, p, h1, h2, h3, span") : null;
        var target = host || el;
        if (target.textContent !== update.text) {
          target.textContent = update.text;
          rendered = true;
        }
      }
      if (rendered) changed = true;
    }
    if (update.style && applyStyle(el, update.style)) changed = true;
    if (changed && window.SlideCanvas && typeof window.SlideCanvas.syncHandles === "function") {
      window.SlideCanvas.syncHandles(el);
    }
    return changed;
  }
  function findElement(canvas, id) {
    if (!id) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      var found = window.SlideCanvas.elementById(id);
      if (found) return found;
    }
    if (!canvas || typeof canvas.querySelector !== "function") return null;
    var escaped = String(id).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    return canvas.querySelector('.sl-element[data-id="' + escaped + '"]');
  }

  function currentSlideIndex(canvas, deck) {
    var index = canvas && canvas.dataset ? parseInt(canvas.dataset.slideId, 10) : 0;
    if (!isFinite(index) || index < 0) index = 0;
    if (deck && Array.isArray(deck.slides) && deck.slides.length && index >= deck.slides.length) {
      index = 0;
    }
    return index;
  }

  function refreshInPlace(id, slideIndex) {
    if (typeof window.refreshSlideView === "function" && window.htmx) {
      window.refreshSlideView(slideIndex);
      return true;
    }
    if (typeof window.loadDeckById === "function") {
      window.loadDeckById(id);
      return true;
    }
    return false;
  }

  function applyDeck(deck, options) {
    if (!deck || !Array.isArray(deck.slides)) {
      return { ok: false, applied: 0, structural: false, refreshed: false };
    }
    var opts = options || {};
    var id = opts.id || currentDeckId();
    var canvas = activeCanvas();
    var slideIndex = currentSlideIndex(canvas, deck);
    var slide = deck.slides[slideIndex];
    if (!slide || !Array.isArray(slide.elements) || !canvas) {
      var refreshed = id ? refreshInPlace(id, slideIndex) : false;
      return { ok: true, applied: 0, structural: true, refreshed: refreshed };
    }
    var localList = canvas.querySelectorAll
      ? Array.prototype.slice.call(canvas.querySelectorAll(".sl-element"))
      : [];
    var localIds = {};
    for (var l = 0; l < localList.length; l += 1) {
      var localEl = localList[l];
      if (localEl && localEl.classList && localEl.classList.contains &&
          localEl.classList.contains("sl-preview-element")) continue;
      var localId = localEl && localEl.dataset ? localEl.dataset.id : "";
      if (localId) localIds[localId] = localEl;
    }
    var serverIds = {};
    var applied = 0;
    var structural = false;
    for (var i = 0; i < slide.elements.length; i += 1) {
      var element = slide.elements[i];
      var update = elementUpdateOf(element);
      if (!update) continue;
      serverIds[update.element_id] = true;
      var el = findElement(canvas, update.element_id) || localIds[update.element_id] || null;
      if (!el) {
        structural = true;
        continue;
      }
      if (applyElementUpdate(el, update)) applied += 1;
    }
    if (localList.length) {
      if (localList.length !== slide.elements.length) structural = true;
      Object.keys(localIds).forEach(function (localId) {
        if (!serverIds[localId]) structural = true;
      });
    }
    if (deck.id || id) {
      window.__SLIDES_PRESENTATION__ = deck;
      window.__SLIDES_CURRENT_DECK__ = deck;
    }
    var didRefresh = false;
    if (structural && opts.refresh !== false) didRefresh = refreshInPlace(id, slideIndex);
    return { ok: true, applied: applied, structural: structural, refreshed: didRefresh };
  }

  function catchUp(options) {
    if (typeof window.slidesDeckIsLocal === "function" && window.slidesDeckIsLocal()) {
      return Promise.resolve({ ok: false, skipped: "local" });
    }
    var id = currentDeckId();
    if (!id) return Promise.resolve({ ok: false, skipped: "no-id" });
    if (inFlight && inFlightId === id) return inFlight;
    var promise = fetchDeck(id).then(function (deck) {
      if (!deck) return { ok: false, skipped: "no-deck" };
      if (deck.id && String(deck.id) !== id) return { ok: false, skipped: "stale" };
      if (currentDeckId() !== id) return { ok: false, skipped: "switched" };
      return applyDeck(deck, { id: id, refresh: !(options && options.refresh === false) });
    }).catch(function () { return { ok: false }; });
    inFlight = promise;
    inFlightId = id;
    promise.then(function () {
      if (inFlight === promise) { inFlight = null; inFlightId = ""; }
    }, function () {
      if (inFlight === promise) { inFlight = null; inFlightId = ""; }
    });
    return promise;
  }

  window.SlidesCollabResync = {
    catchUp: catchUp,
    fetchDeck: fetchDeck,
    applyDeck: applyDeck,
    applyElementUpdate: applyElementUpdate,
    currentDeckId: currentDeckId
  };
  window.SlidesCollabCatchUp = catchUp;
})(typeof window !== "undefined" ? window : globalThis);
