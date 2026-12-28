"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("translation");

window.GBTranslation = (function () {
  // English fallbacks. Every key is also authored in botlib/locales/en/
  // translation.ftl and translated in the nine other catalogs; this map only
  // keeps the panel readable before /api/i18n answers.
  var STRINGS = {
    "translation-title": "Translation",
    "translation-subtitle": "Translate a document, review every segment and approve a version.",
    "translation-refresh": "Refresh",
    "translation-new-draft": "New draft",
    "translation-field-title": "Title",
    "translation-field-title-placeholder": "Untitled draft",
    "translation-field-source": "Source text",
    "translation-field-source-placeholder": "Paste the text to translate",
    "translation-field-source-language": "Source language",
    "translation-field-target-language": "Target language",
    "translation-field-strategy": "Strategy",
    "translation-field-mode": "Mode",
    "translation-field-glossaries": "Glossaries",
    "translation-field-glossary-name": "Glossary name",
    "translation-field-glossary-terms": "Terms",
    "translation-field-glossary-terms-placeholder": "One term per line: source = target",
    "translation-mode-fast": "Fast",
    "translation-mode-faithful": "Faithful",
    "translation-mode-hint": "Fast translates in one pass. Faithful enforces a glossary on every segment.",
    "translation-glossary-new": "Add terminology",
    "translation-glossary-none": "No glossary yet.",
    "translation-glossary-required": "Faithful mode needs a glossary or at least one term.",
    "translation-action-detect": "Detect language",
    "translation-action-start": "Start draft",
    "translation-action-translate": "Translate",
    "translation-action-cancel": "Cancel run",
    "translation-action-approve": "Approve version",
    "translation-action-export-csv": "Export CSV",
    "translation-action-export-text": "Export text",
    "translation-action-save": "Save",
    "translation-action-restore": "Restore",
    "translation-action-create-glossary": "Save glossary",
    "translation-source-lang-auto": "Detect automatically",
    "translation-drafts": "Drafts",
    "translation-drafts-empty": "No draft yet.",
    "translation-review": "Review",
    "translation-review-empty": "Start a draft or pick one from the list.",
    "translation-review-complete": "Review complete. No unreviewed segments remain.",
    "translation-review-wrap": "End of review reached. Back to the first unreviewed segment.",
    "translation-next-unreviewed": "Next unreviewed",
    "translation-direction": "{source} → {target}",
    "translation-estimate-done": "No paid operation pending.",
    "translation-estimate-usage": "Estimated usage: ~{tokens} tokens for {count} segment(s)",
    "translation-segments": "Segments",
    "translation-segments-empty": "This draft has no segment.",
    "translation-segments-count": "Segments: { $count }",
    "translation-col-position": "Position",
    "translation-col-source": "Source",
    "translation-col-target": "Target",
    "translation-col-status": "Status",
    "translation-glossary-differences": "Glossary differences",
    "translation-glossary-difference": "{ $source } should read { $target }",
    "translation-action-resolve": "Apply term",
    "translation-notice-resolved": "Glossary term applied.",
    "translation-error-difference": "That glossary difference no longer applies.",
    "translation-detected": "Detected: { $language } ({ $confidence }%)",
    "translation-detected-none": "Language not detected yet.",
    "translation-status-pending": "Pending",
    "translation-status-translated": "Translated",
    "translation-status-edited": "Edited",
    "translation-status-draft": "Draft",
    "translation-status-approved": "Approved",
    "translation-run-queued": "Queued",
    "translation-run-running": "Running",
    "translation-run-done": "Done",
    "translation-run-failed": "Failed",
    "translation-run-cancelled": "Cancelled",
    "translation-meta-pair": "{ $source } to { $target }",
    "translation-meta-version": "Version { $version }",
    "translation-meta-cost": "Cost: { $cost } { $unit }",
    "translation-unit-usd": "USD",
    "translation-budget-unlimited": "Budget: unlimited",
    "translation-budget-left": "Budget left: { $amount }",
    "translation-budget-reached": "Budget reached",
    "translation-approve-note": "Approval note",
    "translation-approve-note-placeholder": "What changed, for the audit trail",
    "translation-versions": "Versions",
    "translation-versions-empty": "No approved version yet.",
    "translation-notice-started": "Draft created.",
    "translation-notice-translating": "Translating. Each segment appears as it is ready.",
    "translation-notice-translated": "Translation finished.",
    "translation-notice-approved": "Version approved.",
    "translation-notice-restored": "Version restored.",
    "translation-notice-saved": "Segment saved.",
    "translation-notice-glossary": "Glossary saved.",
    "translation-empty-source": "Paste a text to translate first.",
    "translation-empty-glossary": "No terminology pair could be read from that text.",
    "translation-glossary-skipped": "Lines skipped: { $count }",
    "translation-error-generic": "The workspace could not complete that request.",
    "translation-error-access-denied": "You do not have access to this translation workspace.",
    "translation-error-no-provider": "No translation provider is configured for this bot.",
    "translation-error-budget": "The translation budget for this run is exhausted.",
    "translation-error-nothing-pending": "Every segment of this draft is already translated.",
    "translation-export-empty": "Nothing to export yet."
  };

  function t(key, params) {
    var fallback = STRINGS[key] || key;
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback, params || undefined);
      if (value !== null && value !== undefined && String(value) !== "") {
        // The catalogue may hand the text back with its placeholders intact
        // (a locale that lacks the key, or a runtime without parameters), so
        // the substitution runs here as well; a resolved text is a no-op.
        return format(String(value), params);
      }
    }
    return format(fallback, params);
  }

  function format(text, params) {
    var out = String(text == null ? "" : text);
    Object.keys(params || {}).forEach(function (name) {
      out = out.split("{" + name + "}").join(String(params[name]));
      out = out.split("{ $" + name + " }").join(String(params[name]));
    });
    return out;
  }

  // Escapes a value for an HTML slot without touching the DOM, so the renderer
  // behaves the same in the browser and in the offline vm harness.
  function esc(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function money(micro) {
    var units = Number(micro || 0) / 1000000;
    return units.toFixed(2);
  }

  var SEGMENT_STATUS = {
    pending: "translation-status-pending",
    translated: "translation-status-translated",
    edited: "translation-status-edited"
  };

  var DRAFT_STATUS = {
    draft: "translation-status-draft",
    approved: "translation-status-approved"
  };

  var RUN_STATUS = {
    queued: "translation-run-queued",
    running: "translation-run-running",
    done: "translation-run-done",
    failed: "translation-run-failed",
    cancelled: "translation-run-cancelled"
  };

  function statusLabel(value, table) {
    var key = (table || SEGMENT_STATUS)[value];
    return key ? t(key) : String(value == null ? "" : value);
  }

  function applyI18n(root) {
    var scope = root || document;
    scope.querySelectorAll("[data-i18n]").forEach(function (el) {
      el.textContent = t(el.getAttribute("data-i18n"));
    });
    scope.querySelectorAll("[data-i18n-placeholder]").forEach(function (el) {
      el.setAttribute("placeholder", t(el.getAttribute("data-i18n-placeholder")));
    });
    scope.querySelectorAll("[data-i18n-aria-label]").forEach(function (el) {
      el.setAttribute("aria-label", t(el.getAttribute("data-i18n-aria-label")));
    });
  }

  function setStatus(message, kind) {
    var el = document.getElementById("trStatus");
    if (!el) return;
    el.textContent = message || "";
    el.classList.remove("is-error", "is-busy");
    if (kind === "error") el.classList.add("is-error");
    if (kind === "busy") el.classList.add("is-busy");
  }

  var state = {
    strategies: [],
    languages: [],
    glossaries: [],
    drafts: [],
    draft: null,
    versions: [],
    budget: null,
    detected: null,
    busy: false,
    controller: null,
    dirtySegments: {},
    dirtyDraftId: null,
    segmentRevisions: {},
    saveSequence: 0,
    latestSaveBySegment: {},
    loadSequence: 0,
    activeDraftId: null,
    reviewDraftId: null,
    reviewSegmentId: null,
    reviewHasDraft: false,
    reviewHasSegments: false
  };

  return {
    t: t,
    esc: esc,
    money: money,
    applyI18n: applyI18n,
    setStatus: setStatus,
    statusLabel: statusLabel,
    SEGMENT_STATUS: SEGMENT_STATUS,
    DRAFT_STATUS: DRAFT_STATUS,
    RUN_STATUS: RUN_STATUS,
    state: state
  };
})();
