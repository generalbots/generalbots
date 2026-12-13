"use strict";

/*
 * Message templates — variable rendering for the live preview (#3480).
 *
 * Rendering is pure: given a body/subject and the accepted variable list, it
 * returns HTML with synthetic sample values substituted and every unresolved
 * `{{token}}` wrapped in a marked element, plus the list of unresolved field
 * names so the editor can warn before saving. No message is ever sent from a
 * preview.
 */
(function (window) {
  if (window.GBTemplatesPreview) return;

  var SAMPLES = {
    "contact.name": "John Doe",
    "contact.email": "john@example.com",
    company: "Acme Corp",
    "bot.name": "Support Bot",
    "user.name": "Admin User",
  };

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function sample(name) {
    if (name === "date") {
      try {
        return new Date().toLocaleDateString();
      } catch (e) {
        return new Date().toISOString().slice(0, 10);
      }
    }
    return SAMPLES[name] != null ? SAMPLES[name] : null;
  }

  function tokens(text) {
    var names = [];
    String(text || "").replace(/\{\{\s*([\w.]+)\s*\}\}/g, function (match, name) {
      if (names.indexOf(name) < 0) names.push(name);
      return match;
    });
    return names;
  }

  /**
   * render(text, knownVariables) -> { html, missing }
   * `knownVariables` is the catalog the editor offers. When it is supplied it
   * is an allowlist: a token outside it is unresolved even if a sample exists,
   * because the server may not know that field. Without a catalog every token
   * with a shared sample resolves, which keeps the module usable on its own.
   */
  function render(text, knownVariables) {
    var catalog = Array.isArray(knownVariables) ? knownVariables : null;
    var known = {};
    if (catalog) catalog.forEach(function (name) { known[name] = true; });
    var missing = [];
    var html = esc(text).replace(/\{\{\s*([\w.]+)\s*\}\}/g, function (match, name) {
      var value = sample(name);
      if (value != null && (!catalog || known[name] === true)) return esc(value);
      if (missing.indexOf(name) < 0) missing.push(name);
      return '<mark class="tpl-missing" data-token="' + esc(name) + '">' + esc(match) + "</mark>";
    });
    return { html: html.replace(/\n/g, "<br>"), missing: missing };
  }

  window.GBTemplatesPreview = {
    render: render,
    tokens: tokens,
    sample: sample,
    escape: esc,
  };
})(window);
