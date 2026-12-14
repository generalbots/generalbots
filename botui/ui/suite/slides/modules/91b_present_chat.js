"use strict";
// #3505/#3833 — the contextual presenter handoff. The panel receives only the
// deck revision and slide identity; speaker notes are included by an explicit
// action and stay in the private Chat draft. The slide is resolved when the
// button is pressed, never when it was rendered, so a moved deck still hands
// over the slide the presenter is looking at.
(function (window) {
  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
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
  // must not win over the canvas identity, so the exact slide is matched and
  // only its title is read; the canvas is the fallback.
  function activeSlide() {
    var canvas = document.getElementById("slide-canvas");
    if (!canvas) return null;
    var raw = canvas.getAttribute("data-slide-id");
    if (raw === null || raw === undefined || String(raw).trim() === "") return null;
    var index = parseInt(String(raw), 10);
    if (!isFinite(index) || index < 0) return null;
    var id = String(index);
    var title = titleOf(thumbnailFor(id)) || titleOf(canvas);
    return {
      id: id,
      index: index,
      title: title || t("slides-outline-untitled", "Slide {n}", { n: index + 1 }),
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

  // #3833 — the previous version called GBEntityChat.open without a record
  // identity, so makeReference rejected it and Chat never opened. handoff takes
  // the slide context and a reviewed question, opens Chat and leaves the
  // composer unsent; checkAccess re-reads the active slide before delivering.
  function stage(slide, notesLabel, notes) {
    var helper = window.GBEntityChat;
    if (!helper || typeof helper.handoff !== "function") {
      return fail(t("slides-present-unavailable", "Could not open the chat."));
    }
    var slideLabel = t("slides-present-slide-label", "Slide {n} — {title}", {
      n: slide.index + 1,
      title: slide.title,
    });
    var context = t("slides-present-context", "Deck {deck} · revision {rev} · {slide} · private draft", {
      deck: String(deck()).slice(0, 8),
      rev: revision(),
      slide: slideLabel,
    });
    if (notesLabel) context += " · " + notesLabel;
    var question = t("slides-present-question",
      "Help me present slide {n} — {title}. What should I emphasise, and what question might the audience ask?",
      { n: slide.index + 1, title: slide.title });
    if (notes) {
      question += "\n\n" + t("slides-present-notes-included",
        "Speaker notes (included explicitly, private draft): {notes}", { notes: notes });
    }
    var result;
    try {
      result = helper.handoff("slides:" + String(deck()).slice(0, 40) + ":slide:" + slide.id, context, question, {
        checkAccess: function () {
          var current = activeSlide();
          return !!current && current.id === slide.id;
        },
      });
    } catch (error) {
      return fail(t("slides-present-unavailable", "Could not open the chat."));
    }
    if (!result || result.ok !== true) {
      return fail((result && result.reason) || t("slides-present-unavailable", "Could not open the chat."));
    }
    announce(t("slides-present-staged",
      "Slide {n} is ready to discuss in Chat. Review the draft before sending.", { n: slide.index + 1 }));
    return true;
  }

  // The notes request is asynchronous: re-check the slide after it resolves so
  // notes for the old position cannot be handed to a deck that has moved.
  function stageIfCurrent(slide, notesLabel, notes) {
    var current = activeSlide();
    if (!current || current.id !== slide.id) {
      return fail(t("slides-present-lost", "The deck changed, so the draft was not created."));
    }
    return stage(current, notesLabel, notes);
  }

  function openPresentChat(withNotes) {
    var slide = activeSlide();
    if (!slide) {
      return fail(t("slides-present-no-slide", "Select a slide, then try again."));
    }
    if (!withNotes) {
      return stage(slide, t("slides-present-notes-empty", "no speaker notes"), "");
    }
    fetch("/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(deck()) +
      "&slide_index=" + slide.index, { credentials: "same-origin" })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (data) {
        var notes = data && data.notes ? String(data.notes).trim() : "";
        stageIfCurrent(slide, notes
          ? t("slides-present-notes-label", "speaker notes included")
          : t("slides-present-notes-empty", "no speaker notes"), notes);
      })
      .catch(function () {
        stageIfCurrent(slide, t("slides-present-notes-empty", "no speaker notes"), "");
      });
    return true;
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

  var Observer = window.MutationObserver || window.WebKitMutationObserver;
  if (Observer) new Observer(ensure).observe(document.body || document.documentElement, { childList: true, subtree: true });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ensure);
  else ensure();
  window.setTimeout(ensure, 0);
  window.GBSlidesPresentChat = { open: openPresentChat, ensure: ensure };
})(window);
