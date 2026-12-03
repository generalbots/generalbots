"use strict";
/* Docs view-fragment decoding (#GHSA-pg7j-pqpj-87m3).
 *
 * The server renders a document body entity-escaped
 * (botserver/crates/botdocs/src/ui_fragments/sidebars.rs) so a collaborator's
 * markup never travels as live HTML. The viewer decodes it once through
 * textContent, then runs the decoded body through the shared Docs allowlist
 * (docs-sanitize.js) before it becomes a DOM subtree.
 *
 * Used by both open paths: the JSON fetch in docs/modules/00_boot.js and the
 * HTMX card (hx-get /suite/docs/fragments/view-by-id -> #docs-content).
 *
 * Loaded by docs.html before docs/modules/00_boot.js. Exposes window.DocsViewHtml.
 */
(function (global) {
  "use strict";

  function escapeText(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  /* Fail closed: without the allowlist the content is escaped, never inserted
   * as markup. */
  function sanitize(html) {
    if (typeof global.docsSanitizeHtml === "function") return global.docsSanitizeHtml(html);
    if (global.DocsSanitize && typeof global.DocsSanitize.sanitize === "function") {
      return global.DocsSanitize.sanitize(html);
    }
    return escapeText(html);
  }

  /* A fragment that already carries live markup (older server) is allowlisted
   * as-is; an escaped body has no element children and is decoded first. */
  function decodeFragment(html) {
    var template = document.createElement("template");
    template.innerHTML = String(html === null || html === undefined ? "" : html);
    var article = template.content.querySelector("article.docs-doc-view, article.dc-content");
    if (article) {
      var body = article.children.length === 0
        ? article.textContent || ""
        : article.innerHTML || "";
      article.innerHTML = sanitize(body);
    }
    return template.innerHTML;
  }

  global.DocsViewHtml = { sanitize: sanitize, decodeFragment: decodeFragment };
  /* Short alias for the other Docs modules (editor restore/translate/draft
   * sinks). Same allowlist, same inert-text fallback when absent. */
  global.docsSanitizeDocHtml = sanitize;
})(typeof window !== "undefined" ? window : this);
