"use strict";
// #3504 — preview a paragraph style above the page, commit it as one undo
// step, and navigate headings without throwing the reader to another page.
(function () {
  var PREVIEW_BAR = "docs-style-preview-bar";
  var PREVIEW_CLASS = "docs-style-preview";
  var NAV_ID = "docs-heading-nav";
  var state = { tag: null, originalTag: null, block: null, style: null, range: null, opener: null };

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    return Object.keys(params || {}).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function article() {
    return typeof getActiveArticle === "function" ? getActiveArticle() : document.querySelector("article[contenteditable]");
  }

  function editable() {
    return typeof docsIsReadOnly === "function" ? !docsIsReadOnly() : true;
  }

  function blockFor(node) {
    var root = article();
    var el = node && node.nodeType === 1 ? node : (node ? node.parentElement : null);
    while (el && el !== root) {
      if (/^(P|H1|H2|H3|H4|H5|H6|BLOCKQUOTE|PRE|LI|DIV)$/.test(el.tagName || "")) return el;
      el = el.parentElement;
    }
    return null;
  }

  function selectionRange() {
    var sel = window.getSelection ? window.getSelection() : null;
    if (!sel || !sel.rangeCount) return null;
    var range = sel.getRangeAt(0);
    var root = article();
    if (!root || !root.contains(range.commonAncestorContainer)) return null;
    return range;
  }

  function selectRange(range) {
    if (!range) return;
    var sel = window.getSelection ? window.getSelection() : null;
    if (!sel) return;
    try {
      sel.removeAllRanges();
      sel.addRange(range);
    } catch (error) { /* the node was replaced by a commit */ }
  }

  function ensureBar() {
    var bar = document.getElementById(PREVIEW_BAR);
    if (bar) return bar;
    var root = document.getElementById("docs-content");
    if (!root || !root.parentElement) return null;
    bar = document.createElement("div");
    bar.id = PREVIEW_BAR;
    bar.className = "docs-style-preview-bar";
    bar.setAttribute("role", "status");
    bar.setAttribute("aria-live", "polite");
    bar.hidden = true;
    bar.innerHTML =
      '<span class="docs-style-preview-label"></span>' +
      '<span class="docs-style-preview-actions">' +
      '<button type="button" class="btn-primary" id="docs-style-preview-apply"></button>' +
      '<button type="button" class="btn-secondary" id="docs-style-preview-cancel"></button>' +
      "</span>";
    root.parentElement.insertBefore(bar, root);
    bar.querySelector("#docs-style-preview-apply").addEventListener("click", commit);
    bar.querySelector("#docs-style-preview-cancel").addEventListener("click", revert);
    return bar;
  }

  function label(tag) {
    return t("docs-style-preview-" + tag, tag === "p" ? "Normal" : tag.toUpperCase());
  }

  function showBar() {
    var bar = ensureBar();
    if (!bar) return;
    bar.querySelector(".docs-style-preview-label").textContent = t(
      "docs-style-preview-label",
      "Preview: {style}. Enter applies, Escape reverts.",
      { style: label(state.tag) },
    );
    bar.querySelector("#docs-style-preview-apply").textContent = t("action-apply", "Apply");
    bar.querySelector("#docs-style-preview-cancel").textContent = t("action-cancel", "Cancel");
    bar.hidden = false;
  }

  function hideBar() {
    var bar = document.getElementById(PREVIEW_BAR);
    if (bar) bar.hidden = true;
  }

  function guidance(key, fallback) {
    var bar = ensureBar();
    if (!bar) return;
    bar.querySelector(".docs-style-preview-label").textContent = t(key, fallback);
    bar.querySelector(".docs-style-preview-actions").hidden = true;
    bar.hidden = false;
    window.clearTimeout(guidance.timer);
    guidance.timer = window.setTimeout(function () {
      var current = document.getElementById(PREVIEW_BAR);
      if (current && !state.tag) current.hidden = true;
      var actions = current && current.querySelector(".docs-style-preview-actions");
      if (actions) actions.hidden = false;
    }, 2800);
  }

  var styles = {
    p: { fontSize: "", fontWeight: "", fontStyle: "", marginLeft: "", borderLeft: "", fontFamily: "", background: "" },
    h1: { fontSize: "2em", fontWeight: "700", fontStyle: "", marginLeft: "", borderLeft: "", fontFamily: "", background: "" },
    h2: { fontSize: "1.5em", fontWeight: "700", fontStyle: "", marginLeft: "", borderLeft: "", fontFamily: "", background: "" },
    h3: { fontSize: "1.25em", fontWeight: "700", fontStyle: "", marginLeft: "", borderLeft: "", fontFamily: "", background: "" },
    blockquote: { fontSize: "", fontWeight: "", fontStyle: "italic", marginLeft: "0.75em", borderLeft: "3px solid var(--id-line)", fontFamily: "", background: "" },
    pre: { fontSize: "", fontWeight: "", fontStyle: "", marginLeft: "", borderLeft: "", fontFamily: "monospace", background: "var(--id-fill)" },
  };

  function paint(block, tag) {
    var spec = styles[tag] || styles.p;
    Object.keys(spec).forEach(function (prop) { block.style[prop] = spec[prop]; });
  }

  function restoreBlock() {
    if (!state.block) return;
    if (state.style === null) state.block.removeAttribute("style");
    else state.block.setAttribute("style", state.style);
    state.block.classList.remove(PREVIEW_CLASS);
    state.block = null;
    state.style = null;
    state.tag = null;
    state.range = null;
  }

  function preview(tag) {
    if (!tag) return false;
    if (!editable()) {
      guidance("docs-style-readonly", "This document is read-only.");
      return false;
    }
    restoreBlock();
    var range = selectionRange();
    var block = range ? blockFor(range.startContainer) : null;
    if (!range || !block) {
      guidance("docs-style-select", "Place the caret in a paragraph before previewing a style.");
      return false;
    }
    state.tag = tag;
    state.originalTag = String(block.tagName || "").toLowerCase();
    state.block = block;
    state.style = block.getAttribute("style");
    state.range = range.cloneRange();
    state.opener = document.activeElement;
    block.classList.add(PREVIEW_CLASS);
    paint(block, tag);
    selectRange(state.range);
    showBar();
    return true;
  }

  function revert(focus) {
    if (!state.tag) {
      hideBar();
      return;
    }
    var range = state.range;
    restoreBlock();
    selectRange(range);
    hideBar();
    if (focus !== false && state.opener && document.contains(state.opener)) {
      try { state.opener.focus(); } catch (error) { /* detached toolbar */ }
    }
    state.opener = null;
    syncSelect(state.originalTag || "p");
    state.originalTag = null;
  }

  function commit() {
    if (!state.tag) return;
    var tag = state.tag;
    var block = state.block;
    var range = state.range;
    if (!block || !article() || !article().contains(block) || !editable()) {
      guidance("docs-style-lost", "The paragraph changed before the style was applied. Preview again.");
      revert(false);
      return;
    }
    restoreBlock();
    selectRange(range);
    // One formatBlock command keeps the whole style change in a single native
    // undo step; the preview above the page never touched the saved revision.
    if (typeof docsApplyBlockStyle === "function") docsApplyBlockStyle(tag);
    hideBar();
    syncSelect(tag);
    if (typeof scheduleSave === "function" && article()) scheduleSave(article().dataset.docId, article().innerHTML);
  }

  function syncSelect(tag) {
    var select = document.getElementById("docStyleSelect");
    if (select && tag) select.value = tag;
  }

  function headings() {
    var root = article();
    if (!root) return [];
    return Array.prototype.slice.call(root.querySelectorAll("h1,h2,h3,h4,h5,h6"));
  }

  function closeNav(restore) {
    var nav = document.getElementById(NAV_ID);
    if (nav && nav.parentNode) nav.parentNode.removeChild(nav);
    if (restore !== false && state.navOpener && document.contains(state.navOpener)) {
      try { state.navOpener.focus(); } catch (error) { /* detached toolbar */ }
    }
    state.navOpener = null;
  }

  function focusHeading(heading) {
    if (!heading) return false;
    var range = document.createRange();
    range.selectNodeContents(heading);
    range.collapse(true);
    selectRange(range);
    var root = article();
    if (root && typeof root.focus === "function") root.focus({ preventScroll: true });
    var rect = heading.getBoundingClientRect();
    var viewTop = 0;
    var viewBottom = window.innerHeight || document.documentElement.clientHeight;
    // Only scroll when the heading is outside the viewport: restoring the caret
    // in a visible heading must not move the page at all.
    if (rect.bottom < viewTop + 8 || rect.top > viewBottom - 8) {
      heading.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    closeNav(true);
    return true;
  }

  function openNav(opener) {
    if (document.getElementById(NAV_ID)) {
      closeNav(true);
      return;
    }
    var list = headings();
    var nav = document.createElement("div");
    nav.id = NAV_ID;
    nav.className = "docs-heading-nav";
    nav.setAttribute("role", "dialog");
    nav.setAttribute("aria-label", t("docs-heading-nav", "Heading navigator"));
    var title = document.createElement("p");
    title.className = "docs-heading-nav-title";
    title.textContent = t("docs-heading-nav", "Heading navigator");
    nav.appendChild(title);
    if (!list.length) {
      var empty = document.createElement("p");
      empty.className = "docs-heading-nav-empty";
      empty.textContent = t("docs-toc-empty", "No headings found.");
      nav.appendChild(empty);
    } else {
      list.forEach(function (heading, index) {
        var item = document.createElement("button");
        item.type = "button";
        item.className = "docs-heading-nav-item";
        item.textContent = (index + 1) + ". " + (heading.textContent || "").trim();
        item.addEventListener("click", function () { focusHeading(heading); });
        nav.appendChild(item);
      });
    }
    var host = document.getElementById("docs-content");
    if (!host || !host.parentElement) return;
    state.navOpener = opener || document.activeElement;
    host.parentElement.insertBefore(nav, host);
    var first = nav.querySelector(".docs-heading-nav-item");
    if (first) first.focus();
  }

  function onKey(event) {
    var nav = document.getElementById(NAV_ID);
    if (nav && nav.contains(event.target)) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeNav(true);
        return;
      }
      var items = Array.prototype.slice.call(nav.querySelectorAll(".docs-heading-nav-item"));
      var at = items.indexOf(document.activeElement);
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        var next = at + (event.key === "ArrowDown" ? 1 : -1);
        if (next < 0) next = items.length - 1;
        if (next >= items.length) next = 0;
        if (items[next]) items[next].focus();
      }
    }
    if (event.key === "Escape" && state.tag) {
      event.preventDefault();
      revert(true);
      return;
    }
    if (event.key === "Enter" && state.tag && !event.target.isContentEditable) {
      event.preventDefault();
      commit();
      return;
    }
    if (event.key === "Escape" && document.getElementById(NAV_ID) && !nav.contains(event.target)) {
      closeNav(true);
    }
  }

  function init() {
    var select = document.getElementById("docStyleSelect");
    if (select && !select.__docsPreviewBound) {
      select.__docsPreviewBound = true;
      select.addEventListener("change", function (event) {
        event.preventDefault();
        event.stopImmediatePropagation();
        preview(select.value);
      }, true);
    }
    var btn = document.getElementById("docsHeadingNavBtn");
    if (btn && !btn.__docsNavBound) {
      btn.__docsNavBound = true;
      btn.addEventListener("click", function (event) {
        event.preventDefault();
        openNav(btn);
      });
    }
    var chat = document.getElementById("docsImproveBtn");
    if (chat && !chat.__docsChatBound) {
      chat.__docsChatBound = true;
      chat.addEventListener("click", openImprove);
    }
  }

  function revision() {
    var root = article();
    return (root && (root.dataset.revision || root.dataset.version)) || "draft";
  }

  function excerptOf(text) {
    if (text.length <= 160) return text;
    var cut = text.slice(0, 160);
    if (/[\uD800-\uDBFF]$/.test(cut)) cut = cut.slice(0, -1);
    return cut + "…";
  }

  function improveContext(docId, text) {
    return t("docs-improve-context", "Document {id} · revision {rev} · {chars} characters: {excerpt}", {
      id: String(docId).slice(0, 8),
      rev: revision(),
      chars: text.length,
      excerpt: excerptOf(text),
    });
  }

  function openImprove() {
    if (!editable()) {
      guidance("docs-style-readonly", "This document is read-only.");
      return;
    }
    var range = selectionRange();
    var text = range ? String(range.toString() || "").trim() : "";
    if (!range || range.collapsed === true || !text) {
      guidance("docs-improve-select", "Select a passage you want to improve first.");
      return;
    }
    // Chat reviews one passage: a range that starts in one block and ends in
    // another would silently join two paragraphs into a single draft. Reject
    // it here, before any window opens, with a reason the person can act on.
    var startBlock = blockFor(range.startContainer);
    var endBlock = blockFor(range.endContainer);
    if (!startBlock || !endBlock || startBlock !== endBlock) {
      guidance("docs-improve-single-paragraph",
        "Select text inside one paragraph to improve it, then try again.");
      return;
    }
    var root = article();
    var docId = (root && root.dataset.docId) || "document";
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      guidance("entity-chat-unavailable", "The assistant panel is unavailable.");
      return;
    }
    // #3941 — keep the exact captured range for the reviewed replacement; the
    // direct Improve command still opens the same Chat draft as before.
    var captured = window.GBDocsImproveReview &&
      typeof window.GBDocsImproveReview.capture === "function"
      ? window.GBDocsImproveReview.capture({ operation: "improve", awaiting: true })
      : null;
    // Open hands the reviewed prompt to the real Chat composer. A selection
    // can span inline formatting, so its text — not just a paragraph caret —
    // travels as scoped context. Nothing is sent: Chat only stages the draft.
    var started = window.GBEntityChat.open({
      type: "app",
      id: "docs",
      name: t("docs-improve-title", "Improve this paragraph"),
      noMention: true,
      context: improveContext(docId, text),
      question: t("docs-improve-question",
        "Improve the selected passage. Keep its meaning and preserve the surrounding formatting."),
      docsImproveAnchor: captured && captured.id ? captured.id : ""
    });
    if (started === false) {
      guidance("entity-chat-unavailable", "The assistant panel is unavailable.");
    }
  }

  document.addEventListener("keydown", onKey, true);
  document.addEventListener("selectionchange", function () {
    if (!state.tag) return;
    var select = document.getElementById("docStyleSelect");
    var sel = window.getSelection ? window.getSelection() : null;
    if (select && sel) {
      var block = blockFor(sel.anchorNode);
      if (block && block !== state.block) revert(false);
    }
  });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.DocsStylePreview = { preview: preview, commit: commit, revert: revert, openNav: openNav };
})();
