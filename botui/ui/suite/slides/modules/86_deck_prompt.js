"use strict";

// #3095 / #3100 — the prompt bar behind the deck and poster generator and the
// refinement commands. One prompt produces a deck and a poster; a refinement
// sentence applies to exactly one slide. Every write lands in the polite live
// region and every string goes through gbT.

(function deckPromptInit() {
  var generateButton = document.getElementById("slidesDeckGenerateBtn");
  var refineButton = document.getElementById("slidesDeckRefineBtn");
  var status = document.getElementById("slidesDeckPromptStatus");
  if (!generateButton || !refineButton) return;

  var t = function (key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  };

  var say = function (message) {
    if (status) status.textContent = message;
  };

  var headers = function () {
    var base = { "Content-Type": "application/json" };
    var token = "";
    if (typeof window.getGBAccessToken === "function") {
      token = window.getGBAccessToken() || "";
    }
    if (!token && window.localStorage) {
      token = window.localStorage.getItem("gb-access-token") || window.localStorage.getItem("gb_token") || "";
    }
    if (token) base.Authorization = "Bearer " + token;
    return base;
  };

  var read = function (id) {
    var node = document.getElementById(id);
    return node && node.value ? node.value.trim() : "";
  };

  /* #3169 — the deck and the poster are built from the person's active
   * identity, not from a preset picked out of their prompt: accent, surfaces,
   * ink, type stacks and the accent-derived series ladder travel with the
   * request. The server builds its theme from these values. */
  var identity = function () {
    var tokens = window.GBIdentityTokens;
    return tokens && typeof tokens.snapshot === "function" ? tokens.snapshot() : null;
  };

  function generate() {
    var prompt = read("slidesDeckPrompt");
    if (!prompt) {
      say(t("slides-deck-prompt-needed", "Describe the deck first."));
      return;
    }
    var payload = { prompt: prompt };
    var pageCount = read("slidesDeckPageCount");
    var audience = read("slidesDeckAudience");
    if (pageCount) payload.page_count = Number(pageCount);
    if (audience) payload.audience = audience;
    var tokens = identity();
    if (tokens) payload.identity = tokens;
    say(t("slides-deck-generating", "Generating the deck and the poster…"));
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
        var slides = result && result.deck && result.deck.slides ? result.deck.slides.length : 0;
        var message = t("slides-deck-generated", "Generated {count} slides.").replace("{count}", String(slides));
        if (result && result.poster && result.poster.slides && result.poster.slides.length) {
          message += " " + t("slides-deck-generated-poster", "A poster was created too.");
        }
        say(message);
      })
      .catch(function () {
        say(t("slides-deck-error", "The deck could not be generated."));
      });
  }

  function refine() {
    var command = read("slidesDeckRefine");
    if (!command) {
      say(t("slides-deck-refine-needed", "Write the refinement command first."));
      return;
    }
    var slideIndex = read("slidesDeckSlideIndex");
    var payload = { presentation_id: "current", command: command };
    if (slideIndex) payload.slide_index = Number(slideIndex);
    var tokens = identity();
    if (tokens) payload.identity = tokens;
    say(t("slides-deck-refining", "Applying the refinement…"));
    fetch("/api/slides/refine", {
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
        var action = result && result.action ? result.action : "";
        var summary = result && result.summary ? result.summary : "";
        var message = t("slides-deck-refined", "Refinement applied: {action}").replace("{action}", action);
        if (summary) message += " " + summary;
        say(message);
      })
      .catch(function () {
        say(t("slides-deck-refine-error", "The refinement was refused."));
      });
  }

  generateButton.addEventListener("click", generate);
  refineButton.addEventListener("click", refine);
})();