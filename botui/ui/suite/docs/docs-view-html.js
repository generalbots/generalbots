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

  // The server view fragment still ships a legacy dark chrome wrapper. The
  // editor page owns its paper surface and ink through the theme tokens, so
  // strip those legacy declarations before the fragment enters the DOM.
  var LEGACY_ARTICLE_STYLE = /^(background|background-color|background-image|color|font-family|font-size|line-height|min-height|padding|padding-(top|right|bottom|left)|outline)$/;

  function normalizeArticle(article) {
    if (!article || typeof article.getAttribute !== "function") return;
    var raw = article.getAttribute("style");
    if (!raw) return;
    var kept = String(raw).split(";").map(function (decl) {
      return decl.trim();
    }).filter(function (decl) {
      var idx = decl.indexOf(":");
      if (idx < 0) return false;
      var prop = decl.slice(0, idx).trim().toLowerCase();
      return !LEGACY_ARTICLE_STYLE.test(prop);
    });
    if (kept.length) article.setAttribute("style", kept.join(";"));
    else article.removeAttribute("style");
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
      normalizeArticle(article);
    }
    return template.innerHTML;
  }

  global.DocsViewHtml = { sanitize: sanitize, decodeFragment: decodeFragment, normalizeArticle: normalizeArticle };
  global.docsSanitizeDocHtml = sanitize;
})(typeof window !== "undefined" ? window : this);
