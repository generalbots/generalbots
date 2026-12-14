"use strict";
(function () {
  function deckId(payload) {
    return (payload && payload.file) || (window.getSlidesPresentationId && window.getSlidesPresentationId()) || window.__SLIDES_PRESENTATION_ID || "";
  }

  function insertIndex(op) {
    var raw = op ? (op.position !== undefined ? op.position : op.after) : undefined;
    if (raw === undefined || raw === null || raw === "") return null;
    var parsed = parseInt(raw, 10);
    return isNaN(parsed) ? null : parsed;
  }

  function addSlide(op, payload) {
    var position = insertIndex(op);
    var body = {
      presentation_id: deckId(payload),
      layout: (op && op.layout) || "two_column"
    };
    if (position !== null) body.position = position;
    return fetch("/api/slides/slide/add", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function () {
        // #3210 — a slide inserted above an element moves its undo entry with
        // it; the anchor registry records the shift for the slides history.
        if (position !== null && window.SlidesAnchors) window.SlidesAnchors.shift("insertSpace", position);
        if (window.refreshSlideView) {
          window.refreshSlideView(position === null ? undefined : position);
        }
      })
      .catch(function (error) {
        if (window.GBToasts && window.GBToasts.show) {
          window.GBToasts.show("Slides", "Insert failed: " + error.message, "error");
        }
      });
  }

  window.SlidesEditor = window.SlidesEditor || {};
  window.SlidesEditor.addSlide = addSlide;
  window.addSlide = addSlide;

(function () {
  function registerWhenReady(attempt) {
    if (window.GBDocDelta && typeof window.GBDocDelta.register === "function") {
      window.GBDocDelta.register("slides", apply);
      return;
    }
    if ((attempt || 0) >= 20) return;
    setTimeout(function () { registerWhenReady((attempt || 0) + 1); }, 250);
  }

  function fillTitle(value) {
    var input = document.getElementById("deck-title") ||
      document.querySelector("#presentation-title, .presentation-title, [data-presentation-title]");
    if (input) {
      if ("value" in input) input.value = String(value || "");
      else input.textContent = String(value || "");
    }
    var id = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || window.__SLIDES_PRESENTATION_ID || "";
    fetch("/api/slides/rename", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ presentation_id: id, title: String(value || "") })
    }).then(function (response) {
      if (!response.ok) {
        return response.json().catch(function () { return {}; }).then(function (body) {
          var error = new Error((body && (body.error || body.message)) || ("HTTP " + response.status));
          error.status = response.status;
          error.retryable = !!(body && body.retryable) || response.status >= 500;
          throw error;
        });
      }
      return response.json();
    }).then(function (saved) {
      // #3270 — renaming still rewrites the .gbslides.pptx sibling; show what
      // was written instead of dropping the fidelity report on the floor.
      if (window.GBOfficeSaveNotice) {
        window.GBOfficeSaveNotice.show(saved, { app: "slides", dedupe: true });
      }
    }).catch(function (err) {
      console.error("[gb-slides] Rename failed:", err);
      // #3734 — a failed read during rename must leave the edited deck exactly
      // as it is and tell the caller the title change can be retried.
      var message = (err && err.retryable)
        ? (window.gbT ? window.gbT("slides-deck-rename-retry", "Could not rename the presentation. Your edits were kept — try again.")
          : "Could not rename the presentation. Your edits were kept — try again.")
        : (err && err.message ? err.message : null);
      if (window.GBOfficeSaveNotice) {
        window.GBOfficeSaveNotice.show({ success: false, message: message }, { app: "slides" });
      }
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show("Slides", message || "Could not rename presentation", "error");
      }
    });
  }

  function fillSlides(value) {
    var text = String(value || "");
    var slides = Array.isArray(value) ? value : text.split(/\n{2,}/).filter(function (part) { return part.trim(); });
    if (!slides.length) slides = [text];
    slides.forEach(function (body) {
      addSlide({ layout: "title_content", title: String(body).split("\n")[0].slice(0, 80), body: body }, null);
    });
  }

  function apply(payload) {
    var ops = payload.ops || [];
    ops.forEach(function (op) {
      if (!op) return;
      if (op.op === "add_slide") {
        addSlide(op, payload);
      } else if (op.op === "finalize" && window.GBToasts) {
        window.GBToasts.show("Slides", "Generation complete", "success");
      } else if (op.op === "fill") {
        var field = String(op.field || "").toLowerCase();
        if (field.indexOf("title") >= 0) {
          fillTitle(op.value);
        } else if (field.indexOf("body") >= 0 || field.indexOf("slide") >= 0) {
          fillSlides(op.value);
        }
      }
    });
  }

  registerWhenReady(0);
  if (!window.GBDocDelta) {
    document.addEventListener("gb-doc-delta", function (e) {
      apply((e && e.detail) || {});
    });
  }
})();
})();
