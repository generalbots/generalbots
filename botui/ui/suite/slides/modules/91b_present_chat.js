"use strict";
// #3505 — the contextual presenter handoff. The panel receives only the deck
// revision and slide id; speaker notes are included by an explicit action and
// stay in the private Chat draft.
(function (window) {
  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function deck() {
    return (typeof window.getSlidesPresentationId === "function" && window.getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
  }

  function currentSlide() {
    var thumb = document.querySelector("#sidebar-thumbs .sl-thumb.active");
    if (thumb) return String(thumb.getAttribute("data-slide") || thumb.getAttribute("data-index") || "0");
    var canvas = document.getElementById("slide-canvas");
    return canvas ? (canvas.getAttribute("data-slide-id") || "0") : "0";
  }

  function openPanel(title, question, extraLabel) {
    window.GBEntityChat.open({
      app: "slides",
      title: title,
      context: {
        label: t("slides-present-context", "Deck {deck} · revision {rev} · slide {slide} · private draft", {
          deck: String(deck()).slice(0, 8),
          rev: (window.__SLIDES_REVISION__ || "draft"),
          slide: currentSlide(),
        }) + (extraLabel ? " · " + extraLabel : ""),
      },
      question: question,
      placeholder: t("slides-present-placeholder", "Ask about this slide"),
      resolve: function () {
        return document.getElementById("slide-canvas")
          ? { allowed: true }
          : { allowed: false, message: t("slides-present-lost", "The deck changed, so the draft was not created.") };
      },
    });
  }

  function openPresentChat(withNotes) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    var question = t("slides-present-question", "Help me present this slide: what should I emphasise and what question might the audience ask?");
    if (!withNotes) {
      openPanel(t("slides-present-chat", "Help present this slide"), question, "");
      return;
    }
    var index = parseInt(currentSlide(), 10);
    fetch("/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(deck()) +
      "&slide_index=" + (isNaN(index) ? 0 : index), { credentials: "same-origin" })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (data) {
        var notes = data && data.notes ? String(data.notes).trim() : "";
        var extended = notes
          ? question + "\n\n" + t("slides-present-notes-included", "Speaker notes (included explicitly, private draft): {notes}", { notes: notes })
          : question;
        openPanel(t("slides-present-notes-chat", "Help present with speaker notes"), extended,
          notes ? t("slides-present-notes-label", "speaker notes included") : t("slides-present-notes-empty", "no speaker notes"));
      })
      .catch(function () {
        openPanel(t("slides-present-notes-chat", "Help present with speaker notes"), question,
          t("slides-present-notes-empty", "no speaker notes"));
      });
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
