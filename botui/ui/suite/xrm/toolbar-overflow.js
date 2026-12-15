"use strict";
/*
 * #3659 — XRM adapter for the shared toolbar overflow module.
 *
 * The business apps use two configurations:
 *   - compact record: campaign controls, contact filters and the pipeline bar;
 *   - two-row editor: the pipelines editor toolbar inside #xp-editor.
 * Search fields are pinned by the shared module, so the record action group
 * never swallows the search landmark.
 */
(function (window, document) {
  function base(name, roots, moreKey, moreFallback, emptyKey, emptyFallback) {
    var options = window.GBToolbarOverflow.preset(name);
    options.roots = roots;
    options.moreKey = moreKey;
    options.moreFallback = moreFallback;
    options.emptyKey = emptyKey;
    options.emptyFallback = emptyFallback;
    options.commandSelector = "button, select, input, label, [role='button']";
    return options;
  }

  function init() {
    if (!window.GBToolbarOverflow) return false;
    window.GBToolbarOverflow.init(base(
      "compactRecord",
      ".cp-toolbar, .pipeline-toolbar, .xrm-list-header .list-filters",
      "xrm-overflow-more",
      "More commands",
      "xrm-overflow-empty",
      "No hidden commands"
    ));
    window.GBToolbarOverflow.init(base(
      "twoRowEditor",
      "#xp-editor .xp-toolbar",
      "xrm-overflow-more",
      "More commands",
      "xrm-overflow-empty",
      "No hidden commands"
    ));
    return true;
  }

  window.xrmInitToolbarOverflow = init;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  document.addEventListener("htmx:afterSettle", init);
  document.addEventListener("gb:window-first-frame", init);
  window.setTimeout(init, 300);
})(window, document);
