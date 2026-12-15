"use strict";

// #3845 — the AI result surface used to show only the model's prose, so a
// typed `slides.slide.notes` proposal was dropped. A proposal is now kept
// inert (nothing is written on receipt), previewed against the notes the
// editor already has, and applied through the same POST the notes dialog
// uses. Apply is single-shot, discard restores focus, and undo writes the
// previous notes back to the slide the proposal was bound to.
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

  function currentSlide() {
    var canvas = document.getElementById("slide-canvas");
    var index = canvas ? parseInt(canvas.dataset.slideId, 10) : NaN;
    return isFinite(index) && index >= 0 ? index : null;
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
    var deck = typeof fields.presentation_id === "string" && fields.presentation_id.trim()
      ? fields.presentation_id
      : context.deckId;
    if (!deck) return null;
    return { deckId: deck, slideIndex: index, notes: notes };
  }

  function postNotes(proposal, text) {
    var headers = { "Content-Type": "application/json" };
    try {
      var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
      if (!token && window.localStorage) token = window.localStorage.getItem("gb-access-token") || "";
      if (token) headers.Authorization = "Bearer " + token;
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slides-ai-notes-auth");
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
      return response.json().catch(function () { return {}; });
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

    var busy = false;
    var applied = false;

    function setBusy(value) {
      busy = value;
      discard.disabled = value;
      apply.disabled = value || applied;
      undo.disabled = value || !applied;
    }

    function updateField(text) {
      var live = notesField();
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

    apply.addEventListener("click", function () {
      if (busy || applied) return;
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

  window.GBSlidesAiResult = { render: render, proposalFor: proposalFor };
})(typeof window !== "undefined" ? window : globalThis, typeof document !== "undefined" ? document : null);
