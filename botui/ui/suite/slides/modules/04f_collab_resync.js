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
    set("fontFamily", style.font_family);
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
    if (typeof update.text === "string" || (update.content && typeof update.content === "object")) {
      var host = el.querySelector ? el.querySelector(".sl-text, p, span") : null;
      var payload = window.SlidesUndoPayload;
      var rich = !!(update.content && Array.isArray(update.content.paragraphs) &&
        update.content.paragraphs.length);
      var rendered = false;
      if (update.content && payload && typeof payload.renderTextInto === "function" && (rich || host)) {
        rendered = payload.renderTextInto(el, update.content);
      }
      if (rendered) {
        changed = true;
      } else if (typeof update.text === "string") {
        var target = host || el;
        if (target.textContent !== update.text) {
          target.textContent = update.text;
          changed = true;
        }
      }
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
      if (inFlight === promise) {
        inFlight = null;
        inFlightId = "";
      }
    }, function () {
      if (inFlight === promise) {
        inFlight = null;
        inFlightId = "";
      }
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
