"use strict";

// #3842 — the Slides AI request is built from the editor, not from the shell.
// `POST /api/slides/ai` (`SlidesAiRequest`) names the active slide
// `slide_index`; the htmx bridge's legacy `current_slide` is not part of that
// contract. Bind the deck and slide the modal was opened on, then emit the
// expected index at submit. Moving to another slide (or deck) while the modal
// is open refuses the request instead of asking about the wrong slide.
(function (window) {
  var MODAL_PATH = "/suite/slides/modals/ai";
  var REQUEST_PATH = "/api/slides/ai";
  var pending = Object.create(null);

  function label(key, fallback) {
    var translated = "";
    try {
      translated = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    } catch (error) {
      translated = fallback;
    }
    return translated && translated !== key ? translated : fallback;
  }

  function staleMessage() {
    return label(
      "slides-ai-stale-slide",
      "The deck or slide changed. Check the selection and try again."
    );
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function deckId() {
    var id = window.__SLIDES_PRESENTATION_ID || "";
    id = String(id).trim();
    return id === "current" || id === "new" ? "" : id;
  }

  function cleanText(value) {
    return String(value == null ? "" : value)
      .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
      .replace(/\s+/g, " ").trim();
  }

  function slideText(node) {
    if (!node || typeof node.querySelectorAll !== "function") return "";
    var elements = node.querySelectorAll(".sl-element");
    var fallback = "";
    for (var i = 0; i < elements.length; i += 1) {
      var text = cleanText(elements[i].textContent).slice(0, 160);
      if (!text) continue;
      if (String(elements[i].getAttribute("data-type") || "") === "title") return text;
      if (!fallback) fallback = text;
    }
    return fallback;
  }

  // The model needs what is on the slide, not only its number. Read the
  // rendered elements (title, body/bullets, table cells, chart labels) and keep
  // the speaker-notes textarea out: notes stay private until the presenter
  // explicitly opts in (#3842).
  function slideContent(node) {
    if (!node || typeof node.querySelectorAll !== "function") return "";
    var elements = node.querySelectorAll(".sl-element");
    var lines = [];
    var size = 0;
    for (var i = 0; i < elements.length; i += 1) {
      var text = cleanText(elements[i].textContent).slice(0, 240);
      if (!text) continue;
      var type = String(elements[i].getAttribute("data-type") || "text");
      var line = type + ": " + text;
      if (size + line.length > 2000) break;
      lines.push(line);
      size += line.length + 1;
    }
    return lines.join("\n");
  }

  // The rendered canvas carries the 0-based index in `data-slide-id` and the
  // stable element ids inside it. The element set distinguishes two slides
  // that occupy the same index after a reorder; a text edit leaves it intact,
  // so unsaved wording does not make the dialog look stale.
  function activeSlide() {
    var canvas = document.getElementById("slide-canvas");
    if (!canvas) return null;
    var raw = canvas.getAttribute("data-slide-id");
    if (raw === null || raw === undefined || String(raw).trim() === "") return null;
    var index = parseInt(String(raw), 10);
    if (!isFinite(index) || index < 0) return null;
    var elements = canvas.querySelectorAll ? canvas.querySelectorAll(".sl-element") : [];
    var ids = [];
    for (var i = 0; i < elements.length; i += 1) {
      var id = elements[i].getAttribute("data-id");
      if (id) ids.push(String(id));
    }
    return {
      index: index,
      identity: ids.length ? ids.join(",") : String(index),
      title: slideText(canvas),
      content: slideContent(canvas),
    };
  }

  function capture() {
    var slide = activeSlide();
    if (!slide) return null;
    return {
      deckId: deckId(),
      index: slide.index,
      identity: slide.identity,
      title: slide.title,
      content: slide.content,
      key: slide.index + "|" + slide.identity,
    };
  }

  function liveKey(slide) {
    return slide ? slide.index + "|" + slide.identity : "";
  }

  function staleReason(snapshot) {
    if (!snapshot) return "";
    if (String(deckId()) !== String(snapshot.deckId)) return staleMessage();
    var live = activeSlide();
    if (!live || liveKey(live) !== snapshot.key) return staleMessage();
    return "";
  }

  // The response handler calls these with the snapshot stamped on the request.
  // A late answer is rejected on the spot and never rendered against the slide
  // the presenter switched to; a live one is bound to the requested slide.
  function rejectResult(snapshot, target) {
    var stale = snapshot ? staleReason(snapshot) : "";
    if (!stale || !target) return "";
    target.setAttribute("data-ai-result", "stale");
    target.setAttribute("role", "alert");
    target.setAttribute("aria-live", "assertive");
    target.setAttribute("data-state", "error");
    target.textContent = stale;
    return stale;
  }

  function resultContext(snapshot) {
    if (snapshot && isFinite(snapshot.index)) {
      return { deckId: snapshot.deckId, slideIndex: snapshot.index };
    }
    var canvas = document.getElementById("slide-canvas");
    var index = canvas ? parseInt(canvas.dataset.slideId, 10) : NaN;
    return {
      deckId: deckId(),
      slideIndex: isFinite(index) && index >= 0 ? index : null,
    };
  }

  function windowIdFor(node) {
    var current = node;
    while (current && current.nodeType === 1) {
      if (current.id && String(current.id).indexOf("window-body-") === 0) {
        return String(current.id);
      }
      current = current.parentNode;
    }
    return "active";
  }

  function remember(node, snapshot) {
    var key = windowIdFor(node);
    if (snapshot) pending[key] = snapshot;
    return key;
  }

  function formFrom(node) {
    if (!node) return null;
    if (node.tagName === "FORM") return node;
    return node.closest ? node.closest("form") : null;
  }

  function findAiForm(node) {
    if (!node) return null;
    if (node.tagName === "FORM") return node;
    if (node.querySelector) {
      var form = node.querySelector("form[hx-post='/api/slides/ai']") ||
        node.querySelector("#ai-modal form");
      if (form) return form;
    }
    return node.closest ? node.closest("#ai-modal form") : null;
  }

  function bind(form, snapshot) {
    if (!form || !snapshot) return;
    form.__slidesAiSnapshot = snapshot;
    form.setAttribute("data-slide-index", String(snapshot.index));
  }

  function showStale(form, message) {
    var modal = form && form.closest ? form.closest("#ai-modal") : null;
    var target = (modal && modal.querySelector ? modal.querySelector("#ai-result") : null) ||
      document.getElementById("ai-result");
    if (!target) return;
    target.setAttribute("role", "alert");
    target.setAttribute("aria-live", "assertive");
    target.setAttribute("data-state", "error");
    target.textContent = message;
  }

  function onBeforeRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) return;
    remember(detail.elt || detail.target, capture());
  }

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) return;
    var form = findAiForm(detail.target || detail.elt) ||
      findAiForm(document.getElementById("slides-modal-container"));
    if (!form) return;
    var snapshot = pending[windowIdFor(form)] || capture();
    if (snapshot) {
      bind(form, snapshot);
      delete pending[windowIdFor(form)];
    }
  }

  function onConfigRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt);
    if (!form) return;
    var key = windowIdFor(form);
    var snapshot = form.__slidesAiSnapshot || pending[key] || capture();
    if (!snapshot) return;
    var stale = staleReason(snapshot);
    if (stale) {
      if (event.preventDefault) event.preventDefault();
      showStale(form, stale);
      return;
    }
    var parameters = detail.parameters || {};
    if (snapshot.deckId) parameters.presentation_id = snapshot.deckId;
    parameters.slide_index = snapshot.index;
    if (snapshot.title) parameters.slide_title = snapshot.title;
    else delete parameters.slide_title;
    if (snapshot.content) parameters.slide_content = snapshot.content;
    else delete parameters.slide_content;
    // The AI endpoint takes `slide_index`; do not leak the presenter/shell
    // aliases that the generic /slides/ htmx bridge injects.
    delete parameters.current_slide;
    delete parameters.slide;
    delete parameters.slide_text;
    // Keep the bound slide on the request so the response handler can reject
    // a result that arrives after the presenter moved to another slide.
    detail.__gbSlidesAiSnapshot = snapshot;
    delete pending[key];
  }

  document.addEventListener("htmx:beforeRequest", onBeforeRequest);
  document.addEventListener("htmx:afterSwap", onAfterSwap);
  document.addEventListener("htmx:configRequest", onConfigRequest);

  window.SlidesAI = {
    capture: capture,
    bind: bind,
    staleReason: staleReason,
    rejectResult: rejectResult,
    resultContext: resultContext,
    pending: pending,
  };
})(window);
