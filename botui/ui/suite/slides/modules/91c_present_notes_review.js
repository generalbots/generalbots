"use strict";
// #3834 — speaker-notes retrieval and its review panel. The panel is keyed to
// the slide snapshot taken when the presenter asked for notes: a response that
// arrives after a slide or deck change is discarded, and empty, failed and
// removed notes stay visibly distinct from a successful retrieval. Nothing is
// handed to Chat until the presenter reviews the notes and adds them.
(function (window) {
  var PANEL_ID = "slPresentNotesPanel";
  var state = null;
  var token = 0;
  var pending = false;
  var P = null;

  function api() {
    P = P || window.GBSlidesPresentChat || null;
    return P;
  }

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function delivery() {
    return window.GBSlidesDelivery || null;
  }

  function stableIdOf(slide) {
    var D = delivery();
    if (!slide) return "";
    if (slide.stableId) return String(slide.stableId);
    if (D && typeof D.slideKey === "function" && typeof slide.index === "number") {
      var key = D.slideKey(slide.index);
      if (key) return String(key);
    }
    return String(slide.id === undefined || slide.id === null ? (slide.index || 0) : slide.id);
  }

  function revisionOf() {
    var D = delivery();
    if (D && typeof D.revision === "function") return String(D.revision());
    if (window.__SLIDES_REVISION__ !== undefined && window.__SLIDES_REVISION__ !== null) {
      return String(window.__SLIDES_REVISION__);
    }
    return "";
  }

  function abortPending() {
    if (state && state.controller && typeof state.controller.abort === "function") {
      try { state.controller.abort(); } catch (error) { /* already finished */ }
    }
  }

  // Notes keep their paragraphs; control and bidi characters are removed and an
  // oversized draft is marked, never silently cut in half.
  function notesText(value) {
    var text = String(value == null ? "" : value)
      .replace(/\r\n?/g, "\n")
      .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, " ")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    return text.length <= 4000 ? text : text.slice(0, 3999) + "\u2026";
  }

  function notesButton() {
    return document.getElementById("slPresentNotesChatBtn");
  }

  function clearChildren(node) {
    while (node && node.children && node.children.length) node.removeChild(node.children[0]);
  }

  function closePanel(restoreFocus) {
    var panel = document.getElementById(PANEL_ID);
    if (panel && panel.parentNode) panel.parentNode.removeChild(panel);
    var trigger = notesButton();
    if (restoreFocus && trigger && typeof trigger.focus === "function") trigger.focus();
  }

  function ensurePanel() {
    var existing = document.getElementById(PANEL_ID);
    if (existing) return existing;
    var panel = document.createElement("div");
    panel.id = PANEL_ID;
    panel.className = "sl-present-notes-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-modal", "false");
    panel.setAttribute("aria-labelledby", PANEL_ID + "-title");

    var head = document.createElement("div");
    head.className = "sl-present-notes-head";
    var title = document.createElement("h3");
    title.id = PANEL_ID + "-title";
    title.className = "sl-present-notes-title";
    var close = document.createElement("button");
    close.type = "button";
    close.className = "sl-present-notes-close";
    close.textContent = "\u00d7";
    close.addEventListener("click", cancel);
    head.appendChild(title);
    head.appendChild(close);

    var status = document.createElement("p");
    status.className = "sl-present-notes-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    var body = document.createElement("div");
    body.className = "sl-present-notes-body";
    var actions = document.createElement("div");
    actions.className = "sl-present-notes-actions";
    panel.appendChild(head);
    panel.appendChild(status);
    panel.appendChild(body);
    panel.appendChild(actions);
    panel.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        cancel();
      }
    });
    panel.__slNotes = { title: title, status: status, body: body, actions: actions, close: close };
    (document.getElementById("slides-app") || document.body).appendChild(panel);
    return panel;
  }

  function statusFor(current) {
    if (current.phase === "loading") return t("slides-present-notes-loading", "Loading speaker notes\u2026");
    if (current.phase === "ready") {
      return t("slides-present-notes-review", "Review the speaker notes before adding them to Chat.");
    }
    if (current.phase === "removed") {
      return t("slides-present-notes-removed", "Speaker notes removed. The draft will open without them.");
    }
    if (current.phase === "empty") {
      return t("slides-present-notes-empty-panel", "No speaker notes for this slide. Continue without them.");
    }
    return t("slides-present-notes-failed", "Could not load the speaker notes.");
  }

  function panelAction(actions, key, fallback, handler, primary) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = primary ? "is-primary" : "";
    button.setAttribute("data-i18n", key);
    button.textContent = t(key, fallback);
    button.addEventListener("click", handler);
    actions.appendChild(button);
    return button;
  }

  function render(focus) {
    if (!state) return;
    var panel = ensurePanel();
    var nodes = panel.__slNotes;
    nodes.title.textContent = t("slides-present-notes-title", "Speaker notes \u2014 slide {n}",
      { n: state.slide.index + 1 });
    var cancelLabel = t("slides-present-notes-cancel", "Cancel");
    nodes.close.setAttribute("aria-label", cancelLabel);
    nodes.close.setAttribute("title", cancelLabel);
    nodes.status.textContent = statusFor(state);
    nodes.body.textContent = state.phase === "ready" ? state.notes : "";
    nodes.body.hidden = state.phase !== "ready";
    clearChildren(nodes.actions);
    if (state.phase === "loading") {
      panelAction(nodes.actions, "slides-present-notes-cancel", "Cancel", cancel, false);
    } else if (state.phase === "ready") {
      panelAction(nodes.actions, "slides-present-notes-remove", "Notes included \u00b7 Remove",
        remove, false);
      panelAction(nodes.actions, "slides-present-notes-add", "Add to Chat", add, true);
      panelAction(nodes.actions, "slides-present-notes-cancel", "Cancel", cancel, false);
    } else if (state.phase === "removed") {
      panelAction(nodes.actions, "slides-present-notes-add", "Add to Chat", add, true);
      panelAction(nodes.actions, "slides-present-notes-cancel", "Cancel", cancel, false);
    } else if (state.phase === "empty") {
      panelAction(nodes.actions, "slides-present-notes-continue", "Continue without notes",
        continueWithout, true);
      panelAction(nodes.actions, "slides-present-notes-cancel", "Cancel", cancel, false);
    } else {
      panelAction(nodes.actions, "slides-present-notes-retry", "Try again", retry, true);
      panelAction(nodes.actions, "slides-present-notes-continue", "Continue without notes",
        continueWithout, false);
      panelAction(nodes.actions, "slides-present-notes-cancel", "Cancel", cancel, false);
    }
    if (focus) {
      var target = nodes.actions.querySelector(".is-primary") ||
        nodes.actions.querySelector("button");
      if (target && typeof target.focus === "function") target.focus();
    }
  }

  function isCurrent(snapshot) {
    var current = api() && typeof api().activeSlide === "function" ? api().activeSlide() : null;
    if (!current) return false;
    if (api().deck() !== snapshot.deckId) return false;
    if (snapshot.revision && revisionOf() && snapshot.revision !== revisionOf()) return false;
    var currentStable = stableIdOf(current);
    if (snapshot.stableId && currentStable) {
      return String(currentStable) === String(snapshot.stableId);
    }
    return String(current.id) === String(snapshot.slide.id) &&
      Number(current.index) === Number(snapshot.slide.index);
  }

  function currentSlideFor(snapshot) {
    var current = api() && typeof api().activeSlide === "function" ? api().activeSlide() : null;
    if (!current) return snapshot.slide;
    return {
      id: stableIdOf(current) || snapshot.slide.id,
      index: current.index,
      title: current.title,
      content: current.content,
      stableId: stableIdOf(current)
    };
  }

  function stale(snapshot) {
    if (snapshot.token !== token) return;
    token += 1;
    pending = false;
    abortPending();
    state = null;
    closePanel(false);
    api().fail(t("slides-present-lost", "The deck changed, so the draft was not created."));
  }

  function finish() {
    token += 1;
    pending = false;
    abortPending();
    state = null;
    closePanel(true);
  }

  function fetchNotes(snapshot) {
    var controller = null;
    var Ctor = typeof window.AbortController === "function" ? window.AbortController
      : (typeof AbortController !== "undefined" ? AbortController : null);
    if (Ctor) controller = new Ctor();
    if (state) state.controller = controller;
    var url = "/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(api().deck()) +
      "&slide_index=" + snapshot.slide.index +
      "&slide_id=" + encodeURIComponent(snapshot.stableId || stableIdOf(snapshot.slide));
    if (snapshot.revision) url += "&revision=" + encodeURIComponent(snapshot.revision);
    var options = { credentials: "same-origin" };
    if (controller) options.signal = controller.signal;
    var request;
    try {
      request = fetch(url, options);
    } catch (error) {
      request = Promise.reject(error);
    }
    Promise.resolve(request).then(function (response) {
      if (!response || response.ok !== true) throw new Error("notes request failed");
      return response.json();
    }).then(function (data) {
      if (snapshot.token !== token) return;
      if (!isCurrent(snapshot)) { stale(snapshot); return; }
      pending = false;
      state.slide = currentSlideFor(snapshot);
      state.notes = notesText(data && data.notes);
      state.phase = state.notes ? "ready" : "empty";
      render(true);
      api().announce(state.notes
        ? t("slides-present-notes-ready",
          "Speaker notes included. Review them before adding them to the draft.")
        : t("slides-present-notes-none", "No speaker notes for this slide."));
    }).catch(function (error) {
      if (snapshot.token !== token) return;
      if (error && error.name === "AbortError") return;
      if (!isCurrent(snapshot)) { stale(snapshot); return; }
      pending = false;
      state.phase = "error";
      render(true);
      api().announce(t("slides-present-notes-failed", "Could not load the speaker notes."));
    });
  }

  function start(slide) {
    abortPending();
    token += 1;
    pending = true;
    state = {
      token: token,
      slide: {
        id: slide.id,
        index: slide.index,
        title: slide.title,
        content: slide.content,
        stableId: stableIdOf(slide)
      },
      stableId: stableIdOf(slide),
      revision: revisionOf(),
      deckId: api().deck(),
      phase: "loading",
      notes: "",
      controller: null
    };
    render(true);
    api().announce(t("slides-present-notes-loading", "Loading speaker notes\u2026"));
    fetchNotes(state);
  }

  function open(slide) {
    if (pending) {
      api().announce(t("slides-present-notes-pending", "Speaker notes are still loading."));
      render(true);
      return false;
    }
    start(slide);
    return true;
  }

  function add() {
    if (!state || state.phase === "loading") {
      api().announce(t("slides-present-notes-pending", "Speaker notes are still loading."));
      return false;
    }
    if (!isCurrent(state)) { stale(state); return false; }
    var slide = currentSlideFor(state);
    var ok = api().stage(slide, state.phase === "ready" ? state.notes : "");
    if (ok) finish();
    return ok;
  }

  function continueWithout() {
    if (!state || state.phase === "loading") {
      api().announce(t("slides-present-notes-pending", "Speaker notes are still loading."));
      return false;
    }
    if (!isCurrent(state)) { stale(state); return false; }
    var slide = currentSlideFor(state);
    var ok = api().stage(slide, "");
    if (ok) finish();
    return ok;
  }

  function remove() {
    if (!state || state.phase !== "ready") return false;
    state.notes = "";
    state.phase = "removed";
    render(true);
    api().announce(t("slides-present-notes-removed",
      "Speaker notes removed. The draft will open without them."));
    return true;
  }

  function retry() {
    var slide = api().activeSlide();
    if (!slide) {
      pending = false;
      state = null;
      closePanel(false);
      return api().fail(t("slides-present-no-slide", "Select a slide, then try again."));
    }
    start(slide);
    return true;
  }

  function cancel() {
    token += 1;
    pending = false;
    abortPending();
    state = null;
    closePanel(true);
    api().announce(t("slides-present-notes-closed", "Speaker notes review closed."));
    return true;
  }

  window.GBSlidesPresentNotes = {
    open: open,
    add: add,
    continueWithout: continueWithout,
    remove: remove,
    retry: retry,
    cancel: cancel,
    isPending: function () { return pending; },
  };
})(window);
