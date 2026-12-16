"use strict";
// #3505/#3833/#3834 — the contextual presenter handoff. The panel receives the
// deck revision, the stable slide identity and the slide's own text; speaker
// notes are included by an explicit action and stay in the private Chat draft.
// The slide is resolved when the button is pressed, never when it was rendered,
// so a moved deck still hands over the slide the presenter is looking at. Notes
// are fetched into a review panel keyed to that slide, outside the short
// question, and stale responses are discarded (see 91c_present_notes_review.js).
(function (window) {
  function substitute(text, params) {
    if (!params) return String(text == null ? "" : text);
    return String(text).replace(/\{(\w+)\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    return substitute(text, params);
  }

  function deck() {
    return (typeof window.getSlidesPresentationId === "function" && window.getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
  }

  function revision() {
    return String(window.__SLIDES_REVISION__ || "draft");
  }

  function cleanText(value) {
    return String(value == null ? "" : value)
      .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
      .replace(/\s+/g, " ").trim();
  }

  // The deck renders the title element as plain text (or as an editable
  // heading after a dblclick); read whichever form is on screen.
  function titleOf(root) {
    if (!root || typeof root.querySelectorAll !== "function") return "";
    var elements = root.querySelectorAll(".sl-element");
    var fallback = "";
    for (var i = 0; i < elements.length; i += 1) {
      var text = cleanText(elements[i].textContent).slice(0, 120);
      if (!text) continue;
      if (String(elements[i].getAttribute("data-type") || "") === "title") return text;
      if (!fallback) fallback = text;
    }
    return fallback;
  }

  // The body is the text the audience reads; the title travels separately.
  // Read it from the same rendered slide so a reordered deck hands over the
  // text on screen instead of the text of the slide that used to sit there.
  function bodyOf(root, title) {
    if (!root || typeof root.querySelectorAll !== "function") return "";
    var elements = root.querySelectorAll(".sl-element");
    var parts = [];
    for (var i = 0; i < elements.length; i += 1) {
      if (String(elements[i].getAttribute("data-type") || "") === "title") continue;
      var text = cleanText(elements[i].textContent);
      if (text && text !== title) parts.push(text);
    }
    return parts.join(" \u00b7 ");
  }

  function thumbnailFor(id) {
    var host = document.getElementById("sidebar-thumbs");
    if (!host || typeof host.querySelectorAll !== "function") return null;
    var thumbs = host.querySelectorAll(".sl-thumb");
    for (var i = 0; i < thumbs.length; i += 1) {
      var key = thumbs[i].getAttribute("data-slide") || thumbs[i].getAttribute("data-index");
      if (key !== null && String(key) === id) return thumbs[i];
    }
    return null;
  }

  // Resolve at click time. A stale `.sl-thumb.active` from a previous render
  // must not win over the canvas identity, so the exact slide is matched; the
  // canvas supplies the body and the fallback title.
  function activeSlide() {
    var canvas = document.getElementById("slide-canvas");
    if (!canvas) return null;
    var raw = canvas.getAttribute("data-slide-id");
    if (raw === null || raw === undefined || String(raw).trim() === "") return null;
    var index = parseInt(String(raw), 10);
    if (!isFinite(index) || index < 0) return null;
    var id = String(index);
    var thumb = thumbnailFor(id);
    var title = titleOf(thumb) || titleOf(canvas);
    title = title || t("slides-outline-untitled", "Slide {n}", { n: index + 1 });
    return {
      id: id,
      index: index,
      title: title,
      content: bodyOf(canvas, title) || bodyOf(thumb, title),
    };
  }

  function statusRegion() {
    var shared = document.getElementById("slides-tools-status");
    if (shared) return shared;
    var existing = document.getElementById("slPresentChatStatus");
    if (existing) return existing;
    var bar = document.querySelector("#slides-app .slides-toolbar-row-main");
    if (!bar) return null;
    var node = document.createElement("div");
    node.id = "slPresentChatStatus";
    node.className = "slides-tools-status";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    bar.appendChild(node);
    return node;
  }

  function announce(message) {
    var node = statusRegion();
    if (node) node.textContent = message || "";
    return !!node;
  }

  function fail(message) {
    announce(message);
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(t("slides-present-chat", "Help present this slide"), message, "error");
    }
    return false;
  }

  // Chat keeps the context line at 240 characters. Clip the slide body here,
  // with an explicit ellipsis, instead of letting the shared handoff cut the
  // snapshot silently.
  var CONTEXT_LIMIT = 240;

  function contextWith(slide, base) {
    var excerpt = cleanText(slide.content);
    if (!excerpt) return base;
    var shell = t("slides-present-content", "slide text: {content}", { content: "\u0002" });
    var at = shell.indexOf("\u0002");
    if (at < 0) return base;
    var before = shell.slice(0, at);
    var after = shell.slice(at + 1);
    var separator = " \u00b7 ";
    var room = CONTEXT_LIMIT - (base.length + separator.length + before.length + after.length) - 1;
    if (room < 12) return base;
    var text = excerpt.length > room
      ? excerpt.slice(0, room).replace(/\s+$/, "") + "\u2026"
      : excerpt;
    return base + separator + before + text + after;
  }

  // #3833 — handoff takes the slide context and a reviewed question, opens Chat
  // and leaves the composer unsent; checkAccess re-reads the active slide before
  // delivering. #3834 — notes travel as a separate, removable context item.
  function stage(slide, notes) {
    var helper = window.GBEntityChat;
    if (!helper || typeof helper.handoff !== "function") {
      return fail(t("slides-present-unavailable", "Could not open the chat."));
    }
    var slideLabel = t("slides-present-slide-label", "Slide {n} \u2014 {title}", {
      n: slide.index + 1,
      title: slide.title,
    });
    // Read the deck once so the source, the context line and the notes key can
    // never disagree about which presentation the snapshot belongs to.
    var deckId = String(deck());
    var base = t("slides-present-context", "Deck {deck} \u00b7 revision {rev} \u00b7 {slide} \u00b7 private draft", {
      deck: deckId.slice(0, 8),
      rev: revision(),
      slide: slideLabel,
    });
    if (notes) base += " \u00b7 " + t("slides-present-notes-label", "speaker notes included");
    var context = contextWith(slide, base);
    var question = t("slides-present-question",
      "Help me present slide {n} \u2014 {title}. What should I emphasise, and what question might the audience ask?",
      { n: slide.index + 1, title: slide.title });
    var result;
    try {
      result = helper.handoff("slides:" + deckId.slice(0, 40) + ":slide:" + slide.id, context, question, {
        notes: notes || "",
        notesKey: "slides:" + deckId.slice(0, 40) + ":slide:" + slide.id,
        checkAccess: function () {
          var current = activeSlide();
          return !!current && current.id === slide.id && String(deck()) === deckId;
        },
      });
    } catch (error) {
      return fail(t("slides-present-unavailable", "Could not open the chat."));
    }
    if (!result || result.ok !== true) {
      return fail((result && result.reason) || t("slides-present-unavailable", "Could not open the chat."));
    }
    announce(notes
      ? t("slides-present-staged-notes",
        "Slide {n} is ready to discuss in Chat with its speaker notes. Review the draft before sending.",
        { n: slide.index + 1 })
      : t("slides-present-staged",
        "Slide {n} is ready to discuss in Chat. Review the draft before sending.", { n: slide.index + 1 }));
    return true;
  }

  function openPresentChat(withNotes) {
    var slide = activeSlide();
    if (!slide) {
      return fail(t("slides-present-no-slide", "Select a slide, then try again."));
    }
    if (!withNotes) return stage(slide, "");
    var notes = window.GBSlidesPresentNotes;
    if (!notes || typeof notes.open !== "function") {
      return stage(slide, "");
    }
    return notes.open(slide);
  }

  function button(id, titleKey, title, glyph, withNotes) {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn-icon";
    btn.id = id;
    btn.setAttribute("data-i18n-title", titleKey);
    btn.setAttribute("data-i18n-aria-label", titleKey);
    btn.title = t(titleKey, title);
    btn.setAttribute("aria-label", btn.title);
    btn.innerHTML = glyph;
    btn.addEventListener("click", function () { openPresentChat(withNotes); });
    return btn;
  }

  function ensure() {
    if (document.getElementById("slPresentChatBtn")) return;
    var bar = document.querySelector("#slides-app .slides-toolbar-row-main");
    if (!bar) return;
    bar.appendChild(button("slPresentChatBtn", "slides-present-chat", "Help present this slide",
      '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>', false));
    bar.appendChild(button("slPresentNotesChatBtn", "slides-present-notes-chat", "Help present with speaker notes",
      '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 4h16v12H8l-4 4z"></path><path d="M8 8h8M8 12h5"></path></svg>', true));
  }

  function delegate(name, args) {
    var notes = window.GBSlidesPresentNotes;
    if (!notes || typeof notes[name] !== "function") return false;
    return notes[name].apply(notes, args || []);
  }

  var Observer = window.MutationObserver || window.WebKitMutationObserver;
  if (Observer) new Observer(ensure).observe(document.body || document.documentElement, { childList: true, subtree: true });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ensure);
  else ensure();
  window.setTimeout(ensure, 0);
  window.GBSlidesPresentChat = {
    open: openPresentChat,
    ensure: ensure,
    activeSlide: activeSlide,
    deck: deck,
    announce: announce,
    fail: fail,
    stage: stage,
    retry: function () { return delegate("retry"); },
    addNotes: function () { return delegate("add"); },
    continueWithoutNotes: function () { return delegate("continueWithout"); },
    removeNotes: function () { return delegate("remove"); },
    cancel: function () { return delegate("cancel"); },
  };
})(window);
