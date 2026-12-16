"use strict";

function docsEscapeHtml(s) {
  return String(s == null ? "" : s)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function docsRenderInline(text) {
  var out = docsEscapeHtml(text);
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/(^|[^*])\*([^*]+)\*/g, "$1<em>$2</em>");
  out = out.replace(/`([^`]+)`/g, "<code>$1</code>");
  return out;
}

function docsRenderBlocks(text) {
  var html = [];
  var listTag = "";
  function closeList() {
    if (listTag) {
      html.push("</" + listTag + ">");
      listTag = "";
    }
  }
  String(text == null ? "" : text)
    .split(/\r?\n/)
    .forEach(function (line) {
      var t = line.replace(/\s+$/, "");
      var heading = /^(#{1,6})\s+(.*)$/.exec(t);
      if (heading) {
        closeList();
        var level = heading[1].length;
        html.push("<h" + level + ">" + docsRenderInline(heading[2]) + "</h" + level + ">");
        return;
      }
      var bullet = /^\s*[-*]\s+(.*)$/.exec(t);
      if (bullet) {
        if (listTag !== "ul") { closeList(); listTag = "ul"; html.push("<ul>"); }
        html.push("<li>" + docsRenderInline(bullet[1]) + "</li>");
        return;
      }
      var numbered = /^\s*\d+[.)]\s+(.*)$/.exec(t);
      if (numbered) {
        if (listTag !== "ol") { closeList(); listTag = "ol"; html.push("<ol>"); }
        html.push("<li>" + docsRenderInline(numbered[1]) + "</li>");
        return;
      }
      if (!t.trim()) {
        closeList();
        return;
      }
      closeList();
      html.push("<p>" + docsRenderInline(t) + "</p>");
    });
  closeList();
  return html.join("");
}

function ensureDocArticle() {
  var host = document.getElementById("docs-content");
  if (!host) return null;
  var article = host.querySelector("article[contenteditable]");
  if (!article) {
    article = document.createElement("article");
    article.className = "docs-doc-view";
    article.id = "doc-content";
    article.setAttribute("contenteditable", "true");
    host.appendChild(article);
    if (typeof attachEditorHandlers === "function") attachEditorHandlers(host);
  }
  article.setAttribute("data-gb-field", "body");
  article.setAttribute("data-gb-field-alias", "document body");
  if (!article.getAttribute("aria-label")) article.setAttribute("aria-label", (typeof window.gbT === "function" ? window.gbT("docs-article-aria-label", "document body") : "document body"));
  if (typeof docsEnsureArticleDocId === "function") {
    docsEnsureArticleDocId(article);
  } else if (article.dataset && (!article.dataset.docId || article.dataset.docId === "current")) {
    article.dataset.docId = typeof crypto !== "undefined" && crypto && crypto.randomUUID
      ? crypto.randomUUID()
      : "doc-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }
  if (!article.__gbFill) {
    article.__gbFill = function (value) {
      article.innerHTML = docsRenderBlocks(value);
      var titleEl = document.getElementById("docTitle");
      var heading = /^\s*#\s+(.+)$/m.exec(String(value || ""));
      if (titleEl && heading && /^untitled/i.test(titleEl.value || "")) {
        titleEl.value = heading[1].trim();
      }
      article.dispatchEvent(new Event("input", { bubbles: true }));
      if (typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
      if (typeof updatePageCount === "function") updatePageCount();
    };
  }
  return article;
}

window.GBDocsEnsureArticle = ensureDocArticle;
window.GBDocsRenderBlocks = docsRenderBlocks;
