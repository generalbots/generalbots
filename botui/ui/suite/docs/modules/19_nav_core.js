"use strict";

(function () {
  var NS = (window.DocsNav = window.DocsNav || {});

  function tr(key, fallback, params) {
    if (typeof docsT === "function") return docsT(key, fallback, params);
    if (window.gbT) return window.gbT(key, fallback, params);
    return fallback || key;
  }
  NS.tr = tr;

  function getArticle() {
    if (typeof getActiveArticle === "function") return getActiveArticle();
    return document.querySelector("article[contenteditable]");
  }
  NS.getArticle = getArticle;

  // #3738 — a replace transaction belongs to one editor instance, one document
  // and one revision. The instance is the DOM node itself: a node reused for a
  // different document keeps its identity, so docId and revision must also
  // match before an undo may write to it.
  var EDITOR_SEQ = 0;
  var ACTIVE_EDITOR = null;

  function articleDocId(article) {
    return article && article.dataset ? String(article.dataset.docId || "") : "";
  }

  function editorState(article) {
    if (!article) return null;
    var instance = article.__gbEditorInstance;
    if (!instance) {
      EDITOR_SEQ += 1;
      instance = "docs-editor-" + EDITOR_SEQ;
      article.__gbEditorInstance = instance;
    }
    if (typeof article.__gbEditorRevision !== "number") article.__gbEditorRevision = 0;
    return {
      article: article,
      editorInstance: instance,
      docId: articleDocId(article),
      revision: article.__gbEditorRevision
    };
  }

  function invalidateReplaceHistory(reason) {
    if (typeof NS.invalidateReplaceHistory === "function") {
      NS.invalidateReplaceHistory(reason || "stale");
    }
  }

  function bumpEditorRevision(article, reason) {
    var state = editorState(article);
    if (!state) return null;
    state.revision += 1;
    article.__gbEditorRevision = state.revision;
    ACTIVE_EDITOR = state;
    invalidateReplaceHistory(reason || "stale");
    return state;
  }

  function editorIdentity() {
    var state = editorState(getArticle());
    if (!state) return null;
    if (!ACTIVE_EDITOR ||
        ACTIVE_EDITOR.article !== state.article ||
        ACTIVE_EDITOR.editorInstance !== state.editorInstance ||
        ACTIVE_EDITOR.docId !== state.docId) {
      return bumpEditorRevision(state.article, "document-change");
    }
    return state;
  }
  NS.editorIdentity = editorIdentity;

  // Remote collaboration, a document swap and closing the editor all make the
  // pending replace history stale: bump the revision and drop the transactions.
  function markEditorStale(reason) {
    var article = getArticle();
    if (!article) {
      invalidateReplaceHistory(reason || "stale");
      return false;
    }
    bumpEditorRevision(article, reason || "stale");
    return true;
  }
  NS.markEditorStale = markEditorStale;

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }
  NS.escapeHtml = escapeHtml;

  function docKey(name) {
    var article = getArticle();
    var id = article && article.dataset ? article.dataset.docId || "current" : "current";
    return "docs2485:" + id + ":" + name;
  }
  NS.docKey = docKey;

  function readStore(name, fallback) {
    try {
      var raw = window.localStorage.getItem(docKey(name));
      if (raw == null) return fallback;
      var parsed = JSON.parse(raw);
      return parsed == null ? fallback : parsed;
    } catch (error) {
      return fallback;
    }
  }
  NS.readStore = readStore;

  function writeStore(name, value) {
    try {
      window.localStorage.setItem(docKey(name), JSON.stringify(value));
      return true;
    } catch (error) {
      return false;
    }
  }
  NS.writeStore = writeStore;

  var BLOCKED_TAGS = ["script", "iframe", "object", "embed", "link", "meta", "style", "form"];

  function validateHtml(html, original) {
    var source = String(html == null ? "" : html);
    var doc = null;
    if (typeof DOMParser !== "undefined") {
      try {
        doc = new DOMParser().parseFromString(source, "text/html");
      } catch (error) {
        doc = null;
      }
    }
    if (doc && doc.querySelector("parsererror")) {
      return { ok: false, error: tr("docs-find-schema-error", "Replacement would corrupt the document.") };
    }
    var scan = doc || (function () {
      var holder = document.createElement("div");
      holder.innerHTML = source;
      return holder;
    })();
    for (var i = 0; i < BLOCKED_TAGS.length; i++) {
      if (scan.querySelector(BLOCKED_TAGS[i])) {
        return { ok: false, error: tr("docs-find-schema-error", "Replacement would corrupt the document.") };
      }
    }
    var attrs = scan.querySelectorAll("*");
    for (var n = 0; n < attrs.length; n++) {
      var node = attrs[n];
      if (!node.attributes) continue;
      for (var a = 0; a < node.attributes.length; a++) {
        var name = node.attributes[a].name.toLowerCase();
        var value = String(node.attributes[a].value || "").toLowerCase();
        if (name.indexOf("on") === 0 || value.indexOf("javascript:") >= 0) {
          return { ok: false, error: tr("docs-find-schema-error", "Replacement would corrupt the document.") };
        }
      }
    }
    if (original && String(original).trim() && !source.trim()) {
      return { ok: false, error: tr("docs-find-schema-error", "Replacement would corrupt the document.") };
    }
    return { ok: true, error: "" };
  }
  NS.validateHtml = validateHtml;

  var SCOPE_SELECTORS = {
    body: "p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,td,th,figcaption",
    headers: ".docs-header-zone,[data-gb-header],header",
    footers: ".docs-footer-zone,[data-gb-footer],footer",
    footnotes: "[data-gb-footnote],.footnote,.dc-footnote,[data-footnote]",
    comments: "[data-gb-comment],.gb-comment,.dc-comment,[data-comment-id]",
    textboxes: "[data-gb-textbox],.gb-textbox,figure",
    embedded: "img[alt],svg[aria-label],[data-gb-embedded]"
  };

  function isExactTextWrapper(node, nodes) {
    // #3739 — a table cell wrapping a paragraph (or a figure wrapping its
    // caption) exposes exactly the same text as its child. Searching both
    // returns the same source range twice, which made Replace All write
    // "tigerer". Keep the inner block and drop the redundant wrapper.
    var text = String(node.textContent || "");
    if (!text.trim()) return false;
    for (var i = 0; i < nodes.length; i += 1) {
      var inner = nodes[i];
      if (inner === node) continue;
      if (typeof node.contains !== "function" || !node.contains(inner)) continue;
      if (String(inner.textContent || "") === text) return true;
    }
    return false;
  }

  function searchScopes(article) {
    if (!article) return [];
    var scopes = [];
    Object.keys(SCOPE_SELECTORS).forEach(function (name) {
      var nodes = [];
      try {
        nodes = Array.prototype.slice.call(article.querySelectorAll(SCOPE_SELECTORS[name]));
      } catch (error) {
        nodes = [];
      }
      nodes.forEach(function (node) {
        if (isExactTextWrapper(node, nodes)) return;
        var text = node.textContent || node.getAttribute("alt") || node.getAttribute("aria-label") || "";
        if (String(text).trim()) scopes.push({ scope: name, node: node, text: String(text) });
      });
    });
    if (!scopes.length) scopes.push({ scope: "body", node: article, text: article.textContent || "" });
    return scopes;
  }
  NS.searchScopes = searchScopes;

  function insideDocument(node) {
    if (!node || typeof node.closest !== "function") return false;
    return !!node.closest("[contenteditable='true']") ||
      !!node.closest("article[contenteditable]") ||
      !!node.closest("#doc-content");
  }

  function flash(node) {
    if (!node) return false;
    // #3800 — revealing a hit is a read: a highlight class written into an
    // editable block changes article.innerHTML and a save that lands during
    // the flash persists it. Animate the outline in the content area instead,
    // keeping the class as the fallback for chrome outside the document and
    // for browsers without Element.animate.
    if (typeof node.animate === "function") {
      try {
        node.animate([
          { outlineColor: "var(--id-accent)", outlineStyle: "solid",
            outlineWidth: "2px", outlineOffset: "2px" },
          { outlineColor: "transparent", outlineStyle: "solid",
            outlineWidth: "2px", outlineOffset: "2px" }
        ], { duration: 1400, easing: "ease-out" });
        return true;
      } catch (error) {
        console.debug("[docs] outline highlight unavailable:", error);
        return false;
      }
    }
    if (!node.classList || insideDocument(node)) return false;
    node.classList.add("gb-nav-flash");
    window.setTimeout(function () {
      node.classList.remove("gb-nav-flash");
    }, 1400);
    return true;
  }
  NS.flash = flash;

  function jumpTo(node) {
    if (!node) return false;
    if (typeof window.docsScrollToHeading === "function" && node.tagName && /^H[1-6]$/.test(node.tagName)) {
      window.docsScrollToHeading(node);
      return true;
    }
    if (typeof node.scrollIntoView === "function") {
      node.scrollIntoView({ behavior: "smooth", block: "center" });
    }
    flash(node);
    return true;
  }
  NS.jumpTo = jumpTo;

  // #3738 — a replacement can target an article that is not the global active
  // one (two docs windows open at once). Persist the article that was actually
  // edited, never whichever document happens to be active now.
  function save(target) {
    var article = target || getArticle();
    if (!article) return;
    if (typeof scheduleSave === "function") scheduleSave(article.dataset ? article.dataset.docId : null, article.innerHTML);
    if (typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
  }
  NS.save = save;

  function status(message) {
    var host = document.getElementById("docs-fr-status") || document.getElementById("docs-nav-status");
    if (host) host.textContent = message;
  }
  NS.status = status;

  function collectSection(heading) {
    var article = getArticle();
    if (!article || !heading) return [];
    var level = parseInt(heading.tagName.slice(1), 10) || 6;
    var nodes = [];
    var sibling = heading.nextElementSibling;
    while (sibling) {
      var tag = sibling.tagName || "";
      if (/^H[1-6]$/.test(tag) && (parseInt(tag.slice(1), 10) || 6) <= level) break;
      nodes.push(sibling);
      sibling = sibling.nextElementSibling;
    }
    return [heading].concat(nodes);
  }
  NS.collectSection = collectSection;

  function headings() {
    var article = getArticle();
    if (!article) return [];
    return Array.prototype.slice.call(article.querySelectorAll("h1,h2,h3,h4,h5,h6"));
  }
  NS.headings = headings;

  function ask(kind, message, value) {
    var host = document.getElementById("docs-modal-container");
    if (!host || typeof Promise === "undefined") return Promise.resolve(null);
    var restore = document.activeElement;
    var isPrompt = kind === "prompt";
    var okLabel = NS.escapeHtml(tr("docs-dialog-ok", "OK"));
    var cancelLabel = NS.escapeHtml(tr("docs-dialog-cancel", "Cancel"));
    host.innerHTML = [
      '<div class="docs-modal" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-modal-backdrop);">',
      '<div class="gb-qp-dialog" role="dialog" aria-modal="true" aria-labelledby="gb-ask-title" style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:480px;max-width:92vw;padding:20px;color:var(--id-ink);">',
      '<h3 id="gb-ask-title" style="margin:0 0 12px;font-size: var(--id-text-base);">' + NS.escapeHtml(message) + "</h3>",
      isPrompt
        ? '<input id="gb-ask-input" type="text" aria-label="' + NS.escapeHtml(message) +
          '" style="display:block;width:100%;margin-bottom:12px;padding:8px;box-sizing:border-box;" />'
        : "",
      '<div style="display:flex;justify-content:flex-end;gap:8px;">',
      '<button type="button" id="gb-ask-cancel" class="gb-fr-btn">' + cancelLabel + "</button>",
      '<button type="button" id="gb-ask-ok" class="gb-fr-btn gb-fr-primary">' + okLabel + "</button>",
      "</div></div></div>"
    ].join("");
    return new Promise(function (resolve) {
      var input = document.getElementById("gb-ask-input");
      var cancel = document.getElementById("gb-ask-cancel");
      var ok = document.getElementById("gb-ask-ok");
      var focusables = input ? [input, cancel, ok] : [cancel, ok];
      var done = function (result) {
        document.removeEventListener("keydown", onKey, true);
        host.innerHTML = "";
        if (restore && restore.focus) restore.focus();
        resolve(result);
      };
      var onKey = function (event) {
        if (event.key === "Escape") {
          event.preventDefault();
          done(null);
        } else if (event.key === "Tab") {
          var index = focusables.indexOf(document.activeElement);
          if (index < 0) return;
          var next = event.shiftKey
            ? (index - 1 + focusables.length) % focusables.length
            : (index + 1) % focusables.length;
          event.preventDefault();
          focusables[next].focus();
        }
      };
      document.addEventListener("keydown", onKey, true);
      cancel.addEventListener("click", function () { done(null); });
      ok.addEventListener("click", function () {
        done(isPrompt ? (input ? input.value : "") : true);
      });
      if (input) {
        input.value = value == null ? "" : String(value);
        input.focus();
        input.select();
      } else {
        cancel.focus();
      }
    });
  }
  NS.ask = ask;
  NS.dialogPrompt = function (message, value) { return ask("prompt", message, value); };
  NS.dialogConfirm = function (message) {
    return ask("confirm", message).then(function (result) { return result === true; });
  };
})();
