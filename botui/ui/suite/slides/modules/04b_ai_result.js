"use strict";

// #3845 — the AI result surface used to show only the model's prose, so a
// typed `slides.slide.notes` proposal was dropped. A proposal is now kept
// inert (nothing is written on receipt), previewed against the notes the
// editor already has, and applied through the same POST the notes dialog
// uses. Apply is single-shot, discard restores focus, and undo writes the
// previous notes back to the slide the proposal was bound to. The rendered
// slide/deck the proposal was read on is captured with its element ids, so an
// approval after a navigation, deck switch or reorder is refused instead of
// writing the proposal to a slide that moved.
(function (window, document) {
  function t(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") {
      text = window.gbT(key, fallback, params);
      if (text === key) text = fallback;
    }
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function node(tag, className, text) {
    var el = document.createElement(tag);
    if (className) el.className = className;
    if (text) el.textContent = text;
    return el;
  }

  function button(id, className, key, fallback) {
    var el = node("button", className, t(key, fallback));
    el.id = id;
    el.type = "button";
    el.setAttribute("data-i18n", key);
    return el;
  }

  function deckId() {
    var id = "";
    try {
      id = typeof getSlidesPresentationId === "function"
        ? getSlidesPresentationId()
        : (window.__SLIDES_PRESENTATION_ID || "");
    } catch (error) {
      id = window.__SLIDES_PRESENTATION_ID || "";
    }
    id = String(id == null ? "" : id).trim();
    return id === "current" || id === "new" ? "" : id;
  }

  // The canvas index alone cannot tell two slides apart after a reorder, so
  // the rendered element ids are part of the identity (same heuristic as the
  // AI request binding in 04b_ai_request.js). A text edit keeps the ids.
  function slideView() {
    var canvas = document.getElementById("slide-canvas");
    if (!canvas || !canvas.getAttribute) return null;
    var raw = canvas.getAttribute("data-slide-id");
    var index = parseInt(String(raw == null ? "" : raw), 10);
    if (!isFinite(index) || index < 0) return null;
    var elements = canvas.querySelectorAll ? canvas.querySelectorAll(".sl-element") : [];
    var ids = [];
    for (var i = 0; i < elements.length; i += 1) {
      var id = elements[i].getAttribute("data-id");
      if (id) ids.push(String(id));
    }
    return { deckId: deckId(), index: index, identity: ids.join(",") };
  }

  function staleText() {
    return t("slides-ai-stale-slide", "The deck or slide changed. Check the selection and try again.");
  }

  function staleReason(snapshot) {
    if (!snapshot) return "";
    var live = slideView();
    if (!live) return staleText();
    if (snapshot.deckId !== live.deckId) return staleText();
    if (snapshot.index !== live.index) return staleText();
    if (snapshot.identity !== live.identity) return staleText();
    return "";
  }

  function notesField() {
    var host = document.getElementById("slides-modal-container");
    var field = host && host.querySelector ? host.querySelector('textarea[name="notes"]') : null;
    if (!field && document.querySelector) field = document.querySelector('textarea[name="notes"]');
    return field || null;
  }

  function slideIndex(value) {
    var index = typeof value === "number" ? value : parseInt(String(value), 10);
    return isFinite(index) && index >= 0 ? Math.floor(index) : null;
  }

  function proposalFor(data, context) {
    if (!data || data.action !== "slides.slide.notes") return null;
    var fields = data.data;
    if (!fields || typeof fields !== "object") return null;
    var notes = [fields.notes, fields.speaker_notes, fields.text].filter(function (value) {
      return typeof value === "string" && value.trim() !== "";
    })[0];
    if (!notes) return null;
    var index = slideIndex(fields.slide_index);
    if (index === null) index = slideIndex(context.slideIndex);
    if (index === null) return null;
    // The deck is the one the request was made against; a deck named by the
    // model is not trusted to redirect the write anywhere else.
    var deck = typeof context.deckId === "string" && context.deckId
      ? context.deckId
      : deckId();
    if (!deck && typeof fields.presentation_id === "string") {
      deck = fields.presentation_id.trim();
    }
    if (!deck) return null;
    return { deckId: deck, slideIndex: index, notes: notes };
  }

  function postNotes(proposal, text) {
    var headers = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    return fetch("/api/slides/slide/notes", {
      method: "POST",
      credentials: "same-origin",
      headers: headers,
      body: JSON.stringify({
        presentation_id: proposal.deckId,
        slide_index: proposal.slideIndex,
        notes: text,
      }),
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json().catch(function () { return {}; }).then(function (body) {
        if (typeof window.gbSlidesRememberSlideNotes === "function") {
          window.gbSlidesRememberSlideNotes(proposal.deckId, proposal.slideIndex, text);
        }
        return body;
      });
    });
  }

  function focusPrompt() {
    var host = document.getElementById("slides-modal-container");
    var field = host && host.querySelector ? host.querySelector('textarea[name="prompt"]') : null;
    if (field && typeof field.focus === "function") field.focus();
  }

  function build(target, proposal) {
    var field = notesField();
    var before = field ? String(field.value || "") : "";
    var card = node("section", "sl-ai-notes-proposal");
    card.id = "slides-ai-notes-proposal";
    card.setAttribute("role", "group");
    card.setAttribute("aria-label", t("slides-ai-notes-review", "Review notes for slide {n}", {
      n: proposal.slideIndex + 1,
    }));
    card.setAttribute("data-slide-index", String(proposal.slideIndex));
    card.setAttribute("data-presentation-id", proposal.deckId);

    var title = node("h4", "sl-ai-notes-title", t("slides-ai-notes-review", "Review notes for slide {n}", {
      n: proposal.slideIndex + 1,
    }));
    title.setAttribute("data-i18n", "slides-ai-notes-review");
    card.appendChild(title);

    var preview = node("blockquote", "sl-ai-notes-preview", proposal.notes);
    preview.id = "slides-ai-notes-preview";
    preview.setAttribute("aria-label", t("slides-ai-notes-preview", "Proposed speaker notes"));
    card.appendChild(preview);

    var currentLabel = node("p", "sl-ai-notes-current-label",
      t("slides-ai-notes-current", "Current notes"));
    card.appendChild(currentLabel);
    var current = node("p", "sl-ai-notes-current",
      before.trim() ? before : t("slides-ai-notes-empty", "No current notes"));
    card.appendChild(current);

    var status = node("p", "sl-ai-notes-status", "");
    status.id = "slides-ai-notes-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    card.appendChild(status);

    var actions = node("div", "sl-ai-notes-actions");
    var apply = button("slides-ai-notes-apply", "sl-ai-notes-apply", "slides-ai-notes-apply", "Apply");
    var discard = button("slides-ai-notes-discard", "sl-ai-notes-discard", "slides-ai-notes-discard", "Discard");
    var undo = button("slides-ai-notes-undo", "sl-ai-notes-undo", "slides-ai-notes-undo", "Undo");
    undo.disabled = true;
    actions.appendChild(apply);
    actions.appendChild(discard);
    actions.appendChild(undo);
    card.appendChild(actions);

    target.appendChild(card);

    var snapshot = slideView();
    var busy = false;
    var applied = false;

    function setBusy(value) {
      busy = value;
      discard.disabled = value;
      apply.disabled = value || applied;
      undo.disabled = value || !applied;
    }

    // An approval is only valid for the slide that was rendered when the
    // proposal arrived. Navigating, opening another deck or a reorder (same
    // index, different elements) refuses the write and asks for a refresh.
    function checkStale() {
      if (busy || applied || !card.parentNode) return "";
      var reason = staleReason(snapshot);
      if (!reason) return "";
      apply.disabled = true;
      card.setAttribute("data-state", "stale");
      status.textContent = reason;
      return reason;
    }

    function sameView() {
      return !staleReason(snapshot);
    }

    function updateField(text) {
      // Never overwrite the open notes editor when it no longer shows the
      // slide the proposal was bound to.
      var live = sameView() ? notesField() : null;
      if (live) live.value = text;
      current.textContent = text.trim() ? text : t("slides-ai-notes-empty", "No current notes");
    }

    function fail(error) {
      setBusy(false);
      status.textContent = t("slides-ai-notes-failed", "The notes could not be saved. Try again.");
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(t("slides-title", "Slides"), status.textContent, "warning");
      }
      if (window.gbLogError) window.gbLogError(error, "slides-ai-notes-save");
    }

    // The notes card lives while the slide view can still swap underneath it.
    // The document listener below marks it stale as soon as that happens,
    // before the user reaches Apply.
    card.__gbSlidesAiCheckStale = checkStale;

    apply.addEventListener("click", function () {
      if (busy || applied) return;
      if (checkStale()) return;
      setBusy(true);
      status.textContent = t("slides-ai-notes-applying", "Applying the proposed notes…");
      postNotes(proposal, proposal.notes).then(function () {
        applied = true;
        setBusy(false);
        apply.disabled = true;
        undo.disabled = false;
        updateField(proposal.notes);
        status.textContent = t("slides-ai-notes-applied", "Notes applied to slide {n}.", {
          n: proposal.slideIndex + 1,
        });
      }, fail);
    });

    discard.addEventListener("click", function () {
      if (busy) return;
      card.remove();
      target.setAttribute("data-ai-proposal", "discarded");
      focusPrompt();
    });

    undo.addEventListener("click", function () {
      if (busy || !applied) return;
      setBusy(true);
      status.textContent = t("slides-ai-notes-restoring", "Restoring the previous notes…");
      postNotes(proposal, before).then(function () {
        applied = false;
        setBusy(false);
        apply.disabled = false;
        undo.disabled = true;
        updateField(before);
        status.textContent = t("slides-ai-notes-undone", "The previous notes were restored.");
      }, fail);
    });
  }

  function render(target, data, context) {
    if (!target) return null;
    var responseText = data && typeof data.response === "string"
      ? data.response
      : (data && typeof data.result === "string" ? data.result : "");
    target.textContent = "";
    target.setAttribute("data-ai-result", "1");
    target.appendChild(node("p", "sl-ai-response", responseText));
    var proposal = proposalFor(data || {}, context || {});
    if (!proposal) {
      target.setAttribute("data-ai-proposal", "none");
      return null;
    }
    target.setAttribute("data-ai-proposal", "notes");
    build(target, proposal);
    return target.querySelector("#slides-ai-notes-proposal");
  }

  // A slide swap re-renders the canvas while the review card stays in the
  // modal. One document listener serves the card currently on screen.
  if (document && document.addEventListener) {
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      if (!target || typeof target.closest !== "function") return;
      if (target.id !== "slides-content" && !target.closest("#slides-content")) return;
      var card = document.getElementById("slides-ai-notes-proposal");
      if (card && typeof card.__gbSlidesAiCheckStale === "function") card.__gbSlidesAiCheckStale();
    });
  }

  window.GBSlidesAiResult = { render: render, proposalFor: proposalFor };
})(typeof window !== "undefined" ? window : globalThis, typeof document !== "undefined" ? document : null);
