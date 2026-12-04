"use strict";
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

  function sanitize(html) {
    if (typeof global.docsSanitizeHtml === "function") return global.docsSanitizeHtml(html);
    if (global.DocsSanitize && typeof global.DocsSanitize.sanitize === "function") {
      return global.DocsSanitize.sanitize(html);
    }
    return escapeText(html);
  }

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
  global.docsSanitizeDocHtml = sanitize;
})(typeof window !== "undefined" ? window : this);
