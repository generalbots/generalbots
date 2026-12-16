/* #4000 — word-level OCR review view: queue, threshold and correction trail.
 *
 * Renders the state owned by GBVisionWordReviewCore into the evidence panel
 * and binds the delegated actions (mouse, keyboard, threshold). The module
 * decorates GBVisionEvidence.renderAnalysis so no existing renderer is
 * rewritten. */
(function (global) {
  "use strict";

  var C = global.GBVisionWordReviewCore;
  if (!C) return;

  function t(key, fallback, params) {
    return C.t(key, fallback, params);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function safeId(record) {
    return C.runKey(record).replace(/[^a-zA-Z0-9_-]/g, "");
  }

  function wordLocation(word) {
    if (!word.box) return t("vision-word-review-no-region",
      "No source area was recorded for this word.");
    return t("vision-word-review-location",
      "Source area: left {left}%, top {top}%, width {width}%, height {height}%", {
        left: Math.round(word.box.x * 100),
        top: Math.round(word.box.y * 100),
        width: Math.round(word.box.width * 100),
        height: Math.round(word.box.height * 100)
      });
  }

  function renderUnscored(words, state, listId, total) {
    if (!words.length) return "";
    var items = words.map(function (word) {
      return '<li><button type="button" class="btn btn-sm vision-word-review-select"' +
        ' data-vision-word-action="select" data-word-id="' + esc(word.id) + '"' +
        ' aria-pressed="' + (state.current === word.id ? "true" : "false") + '">' +
        esc(t("vision-word-review-select", "Review this word")) + "</button>" +
        ' <code>' + esc(word.text) + "</code>" +
        ' <span class="vision-word-review-index">' +
        esc(t("vision-word-review-position", "Word {position} of {total}", {
          position: word.index + 1, total: total
        })) + "</span>" +
        ' <span class="vision-word-review-noscore">' +
        esc(t("vision-word-review-no-score", "No score")) + "</span></li>";
    }).join("");
    return '<div class="vision-word-review-unscored" aria-labelledby="' + esc(listId) + '">' +
      '<h5 id="' + esc(listId) + '">' +
      esc(t("vision-word-review-unscored-heading", "Words without a score")) + "</h5>" +
      '<p class="vision-word-review-note">' +
      esc(t("vision-word-review-unscored-hint",
        "These words have no engine score, so they are not ranked. Select one and check it against the source.")) +
      '</p><ul class="vision-word-review-list">' + items + "</ul></div>";
  }

  function renderTrail(state, total) {
    var changed = state.trail.filter(function (entry) { return entry.kind === "correct"; });
    if (!state.trail.length) return "";
    var items = state.trail.map(function (entry) {
      var arrow = entry.kind === "keep"
        ? esc(t("vision-word-review-keep", "Keep original"))
        : '<code>' + esc(entry.original) + "</code> → <code>" + esc(entry.current) + "</code>";
      return '<li data-trail-word="' + esc(entry.wordId) + '">' + arrow +
        ' <span class="vision-word-review-index">' +
        esc(t("vision-word-review-position", "Word {position} of {total}", {
          position: entry.index + 1, total: total
        })) + "</span></li>";
    }).join("");
    return '<div class="vision-word-review-trail" role="group" aria-label="' +
      esc(t("vision-word-review-trail-heading", "Correction trail")) + '">' +
      '<h5>' + esc(t("vision-word-review-trail-heading", "Correction trail")) + "</h5>" +
      '<p class="vision-word-review-note">' +
      esc(t("vision-word-review-trail-count", "{count} corrected", { count: changed.length })) +
      '</p><ul class="vision-word-review-list">' + items + "</ul></div>";
  }

  function renderSection(record, options) {
    var words = C.normalizeWords(record);
    if (!words.length) return "";
    var state = C.stateFor(record);
    if (options && options.threshold != null) state.threshold = options.threshold;
    var pending = C.pendingWords(words, state);
    var unscored = C.unscoredWords(words, state);
    var current = C.currentWord(words, state);
    var suffix = safeId(record);
    var headingId = "visionWordReviewHeading-" + suffix;
    var thresholdId = "visionWordThreshold-" + suffix;
    var explainId = "visionWordExplain-" + suffix;
    var inputId = "visionWordCurrent-" + suffix;
    var unscoredId = "visionWordUnscored-" + suffix;
    var progress = pending.length
      ? t("vision-word-review-remaining", "{count} to review", { count: pending.length })
      : unscored.length
        ? t("vision-word-review-unscored-hint",
          "These words have no engine score, so they are not ranked. Select one and check it against the source.")
        : t("vision-word-review-done", "No uncertain words left in this run.");
    var threshold = Math.round(state.threshold * 100);
    var html = '<section class="vision-word-review" data-vision-word-review' +
      ' data-run-key="' + esc(C.runKey(record)) + '" aria-labelledby="' + esc(headingId) + '">' +
      '<div class="vision-word-review-head"><h4 id="' + esc(headingId) + '" class="evidence-heading">' +
      esc(t("vision-word-review-heading", "Review uncertain words")) + "</h4>" +
      '<p class="vision-word-review-progress" role="status" aria-live="polite">' +
      esc(progress) + "</p></div>" +
      '<div class="vision-word-review-threshold"><label for="' + esc(thresholdId) + '">' +
      esc(t("vision-word-review-threshold", "Review words below {percent}% confidence",
        { percent: threshold })) + "</label>" +
      '<input type="range" id="' + esc(thresholdId) + '" min="0" max="100" step="5"' +
      ' value="' + threshold + '" data-vision-word-threshold aria-describedby="' +
      esc(explainId) + '">' +
      '<p class="vision-word-review-explain" id="' + esc(explainId) + '">' +
      esc(t("vision-word-review-threshold-explanation",
        "Only words the engine scored below this threshold are queued. A missing score is never treated as zero.")) +
      "</p></div>";

    if (current) {
      var value = C.displayOf(current, state);
      var confidence = current.confidence == null
        ? t("vision-word-review-no-score", "No score")
        : t("vision-word-review-confidence", "Engine score: {percent}%",
          { percent: Math.round(current.confidence * 100) });
      html += '<div class="vision-word-review-body">' +
        '<p class="vision-word-review-position">' +
        esc(t("vision-word-review-position", "Word {position} of {total}", {
          position: current.index + 1, total: words.length
        })) + " · " + esc(confidence) + "</p>" +
        '<div class="vision-word-review-values">' +
        '<label class="vision-word-review-field" for="' + esc(inputId) + '">' +
        esc(t("vision-word-review-current", "Current text")) +
        '<input type="text" id="' + esc(inputId) + '" data-vision-word-input' +
        ' data-word-id="' + esc(current.id) + '" value="' + esc(value) + '"' +
        ' aria-describedby="' + esc(explainId) + '" autocomplete="off" spellcheck="false"></label>' +
        '<div class="vision-word-review-field"><span>' +
        esc(t("vision-word-review-original", "Original text")) + "</span><code>" +
        esc(current.text) + "</code></div></div>" +
        '<p class="vision-word-review-location">' + esc(wordLocation(current)) + "</p>" +
        '<div class="vision-word-review-actions">' +
        '<button type="button" class="btn" data-vision-word-action="next">' +
        esc(t("vision-word-review-next", "Next uncertain word")) + "</button>" +
        '<button type="button" class="btn" data-vision-word-action="keep">' +
        esc(t("vision-word-review-keep", "Keep original")) + "</button>" +
        '<button type="button" class="btn btn-primary" data-vision-word-action="correct">' +
        esc(t("vision-word-review-correct", "Correct")) + "</button>" +
        '<button type="button" class="btn" data-vision-word-action="undo"' +
        (state.trail.length ? "" : " disabled") + ">" +
        esc(t("vision-word-review-undo", "Undo")) + "</button>" +
        '<button type="button" class="btn" data-vision-word-action="redo"' +
        (state.redo.length ? "" : " disabled") + ">" +
        esc(t("vision-word-review-redo", "Redo")) + "</button>" +
        "</div></div>";
    }

    html += renderUnscored(unscored, state, unscoredId, words.length);
    html += renderTrail(state, words.length);
    return html + "</section>";
  }

  function syncTextarea(record) {
    var area = document.getElementById && document.getElementById("visionRecognizedText");
    if (!area) return;
    area.value = C.reviewedText(record, C.stateFor(record));
  }

  function focusBox(record) {
    var overlay = document.getElementById && document.getElementById("visionSourceFocus");
    if (!overlay) return;
    var state = C.stateFor(record);
    var word = C.currentWord(C.normalizeWords(record), state);
    if (!word || !word.box) { overlay.hidden = true; return; }
    overlay.style.left = (word.box.x * 100) + "%";
    overlay.style.top = (word.box.y * 100) + "%";
    overlay.style.width = (word.box.width * 100) + "%";
    overlay.style.height = (word.box.height * 100) + "%";
    overlay.hidden = false;
  }

  function rerender(section, focusInput) {
    var key = section && section.getAttribute ? section.getAttribute("data-run-key") : "";
    var record = key ? C.recordFor(key) : null;
    if (!record || !section.parentNode) return;
    var holder = document.createElement("div");
    holder.innerHTML = renderSection(record);
    var next = holder.firstElementChild || holder.children[0];
    if (!next) return;
    section.parentNode.replaceChild(next, section);
    syncTextarea(record);
    focusBox(record);
    if (focusInput === false) return;
    var input = next.querySelector && next.querySelector("[data-vision-word-input]");
    if (input && input.focus) input.focus();
  }

  function onDelegatedClick(event) {
    var target = event && event.target;
    var button = target && target.closest ? target.closest("[data-vision-word-action]") : null;
    if (!button) return;
    var section = button.closest("[data-vision-word-review]");
    if (!section) return;
    var record = C.recordFor(section.getAttribute("data-run-key"));
    if (!record) return;
    var state = C.stateFor(record);
    var words = C.normalizeWords(record);
    var action = button.getAttribute("data-vision-word-action");
    var current = C.currentWord(words, state);
    if (action === "select") {
      state.current = button.getAttribute("data-word-id");
    } else if (action === "next" && C.pendingWords(words, state).length) {
      var pending = C.pendingWords(words, state);
      var index = current ? pending.map(function (word) { return word.id; }).indexOf(current.id) : -1;
      state.current = pending[(index + 1) % pending.length].id;
    } else if (action === "keep" && current) {
      C.keepWord(state, words, current.id);
    } else if (action === "correct" && current) {
      var input = section.querySelector ? section.querySelector("[data-vision-word-input]") : null;
      C.correctWord(state, words, current.id, input ? input.value : current.text);
    } else if (action === "undo") {
      C.undo(state);
    } else if (action === "redo") {
      C.redo(state);
    }
    rerender(section);
  }

  function onDelegatedKeydown(event) {
    var target = event && event.target;
    if (!target || !target.getAttribute || !target.closest) return;
    if (!target.hasAttribute || !target.hasAttribute("data-vision-word-input")) return;
    var section = target.closest("[data-vision-word-review]");
    if (!section) return;
    var record = C.recordFor(section.getAttribute("data-run-key"));
    if (!record) return;
    var words = C.normalizeWords(record);
    var state = C.stateFor(record);
    var id = target.getAttribute("data-word-id");
    if (event.key === "Enter") {
      event.preventDefault();
      C.correctWord(state, words, id, target.value);
    } else if (event.key === "Escape") {
      event.preventDefault();
      C.keepWord(state, words, id);
    } else {
      return;
    }
    rerender(section);
  }

  function onDelegatedChange(event) {
    var target = event && event.target;
    if (!target || !target.getAttribute || !target.closest) return;
    var slider = target.closest("[data-vision-word-threshold]");
    if (!slider) return;
    var section = target.closest("[data-vision-word-review]");
    var record = section ? C.recordFor(section.getAttribute("data-run-key")) : null;
    if (!record) return;
    var value = Number(slider.value);
    if (!Number.isFinite(value)) return;
    C.stateFor(record).threshold = Math.min(1, Math.max(0, value / 100));
    rerender(section, false);
  }

  function install() {
    var base = global.GBVisionEvidence;
    if (!base || typeof base.renderAnalysis !== "function" || base.renderAnalysis.__gbWordReview) {
      return false;
    }
    var original = base.renderAnalysis;
    var patched = function (data, options) {
      var html = original.call(base, data, options);
      var extra = renderSection(data, options);
      if (!extra) return html;
      var marker = '<details class="vision-raw">';
      var at = html.indexOf(marker);
      if (at >= 0) return html.slice(0, at) + extra + html.slice(at);
      return html.replace(/<\/div>\s*$/, extra + "</div>");
    };
    patched.__gbWordReview = true;
    base.renderAnalysis = patched;
    return true;
  }

  install();
  if (typeof document !== "undefined" && document.addEventListener) {
    document.addEventListener("click", onDelegatedClick);
    document.addEventListener("keydown", onDelegatedKeydown);
    document.addEventListener("change", onDelegatedChange);
  }

  global.GBVisionWordReview = {
    DEFAULT_THRESHOLD: C.DEFAULT_THRESHOLD,
    runKey: C.runKey,
    normalizeWords: C.normalizeWords,
    stateFor: C.stateFor,
    recordFor: C.recordFor,
    pendingWords: C.pendingWords,
    unscoredWords: C.unscoredWords,
    currentWord: C.currentWord,
    displayOf: C.displayOf,
    reviewedText: C.reviewedText,
    correctWord: C.correctWord,
    keepWord: C.keepWord,
    undo: C.undo,
    redo: C.redo,
    corrections: C.corrections,
    serialize: C.serialize,
    render: renderSection,
    focusBox: focusBox,
    reset: C.reset
  };
})(window);
