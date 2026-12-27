"use strict";

// #3100 — prompt-to-deck / poster bar inside Slides.
// Contracts (#3095), verified against
// `botserver/crates/botslides/src/deckgen/wire.rs` and
// `handlers/deckgen.rs`:
//   POST /api/slides/generate {prompt,page_count?,audience?,identity?} -> {deck,poster,history}
//   POST /api/slides/refine   {presentation_id,command,slide_index?,identity?}
// `presentation_id` must be a real deck id: `deckgen.rs:131` refuses the
// `current` / `new` sentinels with 400, so the bar always sends the id the
// editor has open (or the id the generate call just produced).
(function deckPromptInit() {
  var generateButton = document.getElementById("slidesDeckGenerateBtn");
  var refineButton = document.getElementById("slidesDeckRefineBtn");
  var status = document.getElementById("slidesDeckPromptStatus");
  if (!generateButton || !refineButton) return;

  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  var say = function (message, tone) {
    if (!status) return;
    status.textContent = message;
    if (tone) status.setAttribute("data-state", tone);
    else status.removeAttribute("data-state");
  };

  var headers = function () {
    var base = { "Content-Type": "application/json" };
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      base = security.buildAuthHeaders(base);
    }
    return base;
  };

  var read = function (id) {
    var node = document.getElementById(id);
    return node && node.value ? node.value.trim() : "";
  };

  var identity = function () {
    var tokens = window.GBIdentityTokens;
    return tokens && typeof tokens.snapshot === "function" ? tokens.snapshot() : null;
  };

  // The deck the editor has open. `getSlidesPresentationId()` mints an id when
  // none is set, which is right for a brand-new deck but would point a
  // refinement at a deck that does not exist; `currentDeckId()` therefore
  // reports only an id that is already adopted.
  function currentDeckId() {
    var id = window.__SLIDES_PRESENTATION_ID || "";
    return id === "current" || id === "new" ? "" : id;
  }

  function hasGeneratedDeck(result) {
    var deck = result && result.deck;
    return !!deck && typeof deck.id === "string" && !!deck.id.trim() &&
      Array.isArray(deck.slides) && deck.slides.length > 0;
  }

  function openSlideIndex() {
    var canvas = document.getElementById("slide-canvas");
    var index = canvas ? parseInt(canvas.dataset.slideId, 10) : NaN;
    return Number.isFinite(index) && index >= 0 ? index : null;
  }

  function generate() {
    if (generateButton.disabled || generateButton.getAttribute("aria-busy") === "true") return;
    var prompt = read("slidesDeckPrompt");
    if (!prompt) {
      say(t("slides-deck-prompt-needed", "Describe the deck first."), "error");
      return;
    }
    var payload = { prompt: prompt };
    var pageCount = read("slidesDeckPageCount");
    var audience = read("slidesDeckAudience");
    if (pageCount) {
      var parsedCount = Number(pageCount);
      if (Number.isFinite(parsedCount) && parsedCount > 0) {
        payload.page_count = Math.max(1, Math.min(40, Math.round(parsedCount)));
      }
    }
    if (audience) payload.audience = audience;
    var tokens = identity();
    if (tokens) payload.identity = tokens;
    generateButton.disabled = true;
    generateButton.setAttribute("aria-busy", "true");
    if (status) status.setAttribute("aria-busy", "true");
    say(t("slides-deck-generating", "Generating the deck and the poster…"), "busy");
    fetch("/api/slides/generate", {
      method: "POST",
      credentials: "include",
      headers: headers(),
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then(function (result) {
        if (!hasGeneratedDeck(result)) throw new Error("Invalid deck generation response");
        var slides = result.deck.slides.length;
        var deckId = result.deck.id;
        var message = t("slides-deck-generated", "Generated {count} slides.").replace("{count}", String(slides));
        if (result && result.poster && result.poster.slides && result.poster.slides.length) {
          message += " " + t("slides-deck-generated-poster", "A poster was created too.");
        }
        // Adopt the deck the server built: without this the editor keeps its
        // previous (or minted) id and a refinement would target nothing.
        if (deckId && typeof window.loadDeckById === "function") {
          window.loadDeckById(deckId);
        } else if (deckId) {
          window.__SLIDES_PRESENTATION_ID = deckId;
        }
        say(message, "success");
      })
      .catch(function () {
        say(t("slides-deck-error", "The deck could not be generated."), "error");
      })
      .finally(function () {
        generateButton.disabled = false;
        generateButton.removeAttribute("aria-busy");
        if (status) status.removeAttribute("aria-busy");
      });
  }

  function refine() {
    if (refineButton.disabled || refineButton.getAttribute("aria-busy") === "true") return;
    var command = read("slidesDeckRefine");
    if (!command) {
      say(t("slides-deck-refine-needed", "Write the refinement command first."), "error");
      return;
    }
    var deckId = currentDeckId();
    if (!deckId) {
      say(t("slides-deck-no-deck", "Open or create a deck before refining a slide."), "error");
      return;
    }
    var payload = { presentation_id: deckId, command: command };
    var slideIndex = openSlideIndex();
    if (slideIndex != null) payload.slide_index = slideIndex;
    var tokens = identity();
    if (tokens) payload.identity = tokens;
    refineButton.disabled = true;
    refineButton.setAttribute("aria-busy", "true");
    if (status) status.setAttribute("aria-busy", "true");
    say(t("slides-deck-refining", "Applying the refinement…"), "busy");
    fetch("/api/slides/refine", {
      method: "POST",
      credentials: "include",
      headers: headers(),
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        if (response.status === 422) {
          var refused = new Error("refused");
          refused.refused = true;
          throw refused;
        }
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then(function (result) {
        var action = result && result.action ? result.action : "";
        var summary = result && result.summary ? result.summary : "";
        var message = t("slides-deck-refined", "Refinement applied: {action}").replace("{action}", action);
        if (summary) message += " " + summary;
        say(message, "success");
      })
      .catch(function (error) {
        var refused = error && error.refused;
        say(
          t(
            refused ? "slides-deck-prompt-refused" : "slides-deck-refine-error",
            refused
              ? "The refinement was refused. Try a different instruction."
              : "The refinement could not be applied. Try again.",
          ),
          "error",
        );
      })
      .finally(function () {
        refineButton.disabled = false;
        refineButton.removeAttribute("aria-busy");
        if (status) status.removeAttribute("aria-busy");
      });
  }

  generateButton.addEventListener("click", generate);
  refineButton.addEventListener("click", refine);

  function bindEnter(id, action) {
    var node = document.getElementById(id);
    if (!node || typeof node.addEventListener !== "function") return;
    node.addEventListener("keydown", function (event) {
      if (!event || event.key !== "Enter" || event.isComposing) return;
      if (event.preventDefault) event.preventDefault();
      action();
    });
  }
  bindEnter("slidesDeckPrompt", generate);
  bindEnter("slidesDeckPageCount", generate);
  bindEnter("slidesDeckAudience", generate);
  bindEnter("slidesDeckRefine", refine);
})();
