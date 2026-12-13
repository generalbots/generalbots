"use strict";
// Resolve one glossary difference in place (#3544).
//
// The server sends, per segment, the terms its target still misses together
// with the exact form the glossary requires. A click applies the term to the
// text the reviewer is looking at and saves it through the same PATCH route a
// manual edit uses, so the glossary pass runs again and the chip disappears
// only when the stored text really honours the term.
(function () {
  var A = window.GBTranslation;
  if (!A) return;

  function escapeRegExp(value) {
    return String(value == null ? "" : value).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }

  function replaceIgnoreCase(text, needle, replacement) {
    if (!needle) return text;
    var pattern = new RegExp(escapeRegExp(needle), "gi");
    return text.replace(pattern, function () {
      return replacement;
    });
  }

  // Applies one difference to the current target text. A term that is already
  // present with the wrong casing is normalised; a term the model left in the
  // source language is translated; anything else is appended so the reviewer
  // can immediately edit the sentence around it.
  function apply(target, difference) {
    var text = String(target == null ? "" : target);
    var wanted = difference && difference.target ? String(difference.target) : "";
    if (!wanted) return text;
    var lower = text.toLowerCase();
    if (lower.indexOf(wanted.toLowerCase()) !== -1) {
      return replaceIgnoreCase(text, wanted, wanted);
    }
    var source = difference && difference.source ? String(difference.source) : "";
    if (source && lower.indexOf(source.toLowerCase()) !== -1) {
      return replaceIgnoreCase(text, source, wanted);
    }
    var trimmed = text.replace(/\s+$/, "");
    return trimmed ? trimmed + " " + wanted : wanted;
  }

  function segmentById(segmentId) {
    var segments = (A.state.draft && A.state.draft.segments) || [];
    for (var index = 0; index < segments.length; index += 1) {
      if (String(segments[index].id) === String(segmentId)) return segments[index];
    }
    return null;
  }

  function differenceOf(segment, source) {
    var differences = (segment && segment.glossary_differences) || [];
    for (var index = 0; index < differences.length; index += 1) {
      if (String(differences[index].source) === String(source)) return differences[index];
    }
    return null;
  }

  function resolveGlossary(segmentId, source) {
    var segment = segmentById(segmentId);
    var difference = differenceOf(segment, source);
    if (!difference) {
      A.setStatus(A.t("translation-error-difference"), "error");
      return;
    }
    var dirty = (A.state.dirtySegments || {})[segmentId];
    var row = document.querySelector('[data-segment-id="' + segmentId + '"]');
    var box = row ? row.querySelector(".gb-tr-seg-target") : null;
    var base =
      dirty !== undefined
        ? dirty
        : box
          ? box.value
          : segment
            ? segment.target
            : "";
    var resolved = apply(base, difference);
    return A.api
      .editSegment(segmentId, resolved)
      .then(function (data) {
        if (A.dirty && typeof A.dirty.clear === "function") A.dirty.clear(segmentId);
        A.state.draft = data.draft;
        A.render.draftMeta(data.draft);
        A.render.segments(data.draft);
        A.setStatus(A.t("translation-notice-resolved"), "busy");
      })
      .catch(A.actions.fail);
  }

  A.glossary = { apply: apply, replaceIgnoreCase: replaceIgnoreCase };
  A.actions.resolveGlossary = resolveGlossary;
})();
