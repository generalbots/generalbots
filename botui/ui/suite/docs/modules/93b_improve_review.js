"use strict";
/*
 * #3941 — a suggested Chat prompt carries the Docs selection back to a
 * reviewable replacement. The title-bar Chat button captures the document
 * instance, revision, exact character range and operation before Chat owns
 * focus. A complete proposal exposes "Review change"; it shows original and
 * proposed side by side. Apply replaces exactly that captured range, never
 * the first match, and refuses a range that changed meanwhile.
 */
(function (window, document) {
  var PANEL_ID = "docs-improve-review";
  var HINT_ID = "docs-improve-review-hint";
  var HIGHLIGHT = "gb-docs-improvement";
  var state = { anchor: null, proposal: "", panel: null, hint: null,
    used: Object.create(null), sequence: 0, awaiting: false };
  function t(key, fallback, params) {
    var text = fallback;
    try { if (typeof window.gbT === "function") text = window.gbT(key, fallback, params); } catch (error) { text = fallback; }
    if (!text || text === key) text = fallback;
    if (!params) return String(text);
    return String(text).replace(/\{\s*\$?(\w+)\s*\}/g, function (match, name) {
      return params[name] === undefined || params[name] === null ? "" : String(params[name]);
    });
  }
  function article() {
    if (typeof getActiveArticle === "function") return getActiveArticle();
    return document.querySelector ? document.querySelector("article[contenteditable]") : null;
  }
  function editable(root) {
    if (typeof docsIsReadOnly === "function") return !docsIsReadOnly();
    return !root || (root.getAttribute("contenteditable") !== "false" && !root.hasAttribute("readonly"));
  }
  function blockFor(node) {
    var root = article();
    var el = node && node.nodeType === 1 ? node : (node ? node.parentNode : null);
    while (el && el !== root) {
      if (/^(P|H1|H2|H3|H4|H5|H6|BLOCKQUOTE|PRE|LI|DIV)$/.test(el.tagName || "")) return el;
      el = el.parentNode;
    }
    return null;
  }
  function liveRange(root) {
    var selection = null;
    try { selection = window.getSelection ? window.getSelection() : null; } catch (error) { selection = null; }
    if (!selection || !selection.rangeCount) return null;
    var range = selection.getRangeAt(0);
    return range && root && root.contains(range.commonAncestorContainer) ? range : null;
  }
  function textNodes(root) {
    var out = [];
    (function walk(node) {
      var children = node && node.childNodes ? node.childNodes : [];
      for (var i = 0; i < children.length; i += 1) {
        if (children[i].nodeType === 3) out.push(children[i]);
        else walk(children[i]);
      }
    })(root);
    return out;
  }
  function nodeAt(root, offset) {
    var nodes = textNodes(root), position = 0;
    for (var i = 0; i < nodes.length; i += 1) {
      var length = String(nodes[i].nodeValue || "").length;
      if (offset <= position + length) return nodes[i];
      position += length;
    }
    return nodes.length ? nodes[nodes.length - 1] : null;
  }
  function nodeStart(root, node, offset) {
    var nodes = textNodes(root), position = 0;
    for (var i = 0; i < nodes.length; i += 1) {
      if (nodes[i] === node) return position + offset;
      position += String(nodes[i].nodeValue || "").length;
    }
    return -1;
  }
  function selectionOffsets(root, range) {
    try {
      var read = typeof window.getSelectionCharacterOffsets === "function"
        ? window.getSelectionCharacterOffsets
        : (typeof getSelectionCharacterOffsets === "function" ? getSelectionCharacterOffsets : null);
      if (read) {
        var found = read(root, range);
        if (found && typeof found.start === "number" && typeof found.end === "number") {
          return { start: Math.min(found.start, found.end), end: Math.max(found.start, found.end) };
        }
      }
    } catch (error) { /* use the DOM walk below */ }
    var doc = root.ownerDocument || document;
    if (doc && typeof doc.createRange === "function") {
      var pre = doc.createRange();
      pre.selectNodeContents(root);
      pre.setEnd(range.startContainer, range.startOffset);
      var start = pre.toString().length;
      pre.setEnd(range.endContainer, range.endOffset);
      return { start: Math.min(start, pre.toString().length), end: Math.max(start, pre.toString().length) };
    }
    var global = nodeStart(root, range.startContainer, range.startOffset || 0);
    if (global < 0) return null;
    return { start: global, end: global + String(range.toString ? range.toString() : "").length };
  }
  function locate(root, start, end) {
    var nodes = textNodes(root), position = 0;
    var found = { nodes: nodes, startNode: null, startOffset: 0, endNode: null, endOffset: 0 };
    for (var i = 0; i < nodes.length; i += 1) {
      var length = String(nodes[i].nodeValue || "").length;
      if (!found.startNode && start <= position + length) { found.startNode = nodes[i]; found.startOffset = start - position; }
      if (end <= position + length) { found.endNode = nodes[i]; found.endOffset = end - position; break; }
      position += length;
    }
    return found;
  }
  function rangeFor(root, start, end) {
    var doc = root.ownerDocument || document;
    if (!doc || typeof doc.createRange !== "function") return null;
    var found = locate(root, start, end);
    if (!found.startNode || !found.endNode) return null;
    var range = doc.createRange();
    range.setStart(found.startNode, found.startOffset); range.setEnd(found.endNode, found.endOffset);
    return range;
  }
  function clearHighlight() {
    var block = state.highlightBlock;
    if (block && block.classList) block.classList.remove("docs-improve-target");
    state.highlightBlock = null;
    try { if (window.CSS && window.CSS.highlights) window.CSS.highlights.delete(HIGHLIGHT); } catch (error) { /* no API */ }
  }
  function highlight(root, block, start, end) {
    clearHighlight();
    if (block && block.classList) { block.classList.add("docs-improve-target"); state.highlightBlock = block; }
    try {
      var range = rangeFor(root, start, end);
      if (range && window.CSS && window.CSS.highlights && typeof window.Highlight === "function") window.CSS.highlights.set(HIGHLIGHT, new window.Highlight(range));
    } catch (error) { /* the class fallback keeps the target visible */ }
  }
  function operationFor(value) {
    var text = String(value || "").toLowerCase();
    if (/expand|expanda|ampli|desenvol|elabor|développ|erweiter|расшир|拡張|확장|展开/.test(text)) return "expand";
    if (/simplif|resum|summar|encurt|shorten|упрощ|сокращ|要約|간단|概括|简化/.test(text)) return "simplify";
    if (/rewrite|reescrev|revis|improve|melhor|amélior|verbesser|улучш|改善|개선|改进/.test(text)) return "improve";
    return "discuss";
  }
  function capture(options) {
    var root = article(), opts = options || {};
    if (!root || !editable(root)) return null;
    var range = liveRange(root);
    if (!range || range.collapsed === true) return null;
    var startBlock = blockFor(range.startContainer), endBlock = blockFor(range.endContainer);
    if (!startBlock || !endBlock || startBlock !== endBlock) return null;
    var offsets = selectionOffsets(root, range);
    if (!offsets) return null;
    var selected = String(range.toString ? range.toString() : "");
    if (!selected.trim() || String(root.textContent || "").slice(offsets.start, offsets.end) !== selected) return null;
    state.sequence += 1;
    state.anchor = {
      id: "docs-improve-" + state.sequence,
      article: root,
      docId: String(root.dataset.docId || ""),
      revision: String(root.dataset.revision || root.dataset.version || ""),
      start: offsets.start,
      end: offsets.end,
      text: selected,
      operation: opts.operation || operationFor(opts.question)
    };
    state.proposal = "";
    state.awaiting = opts.awaiting === true;
    removeHint();
    removePanel();
    highlight(root, startBlock, offsets.start, offsets.end);
    return state.anchor;
  }
  function validate(anchor) {
    if (!anchor) return { ok: false, reason: "missing" };
    if (state.used[anchor.id]) return { ok: false, reason: "used" };
    var root = article();
    if (!root || root !== anchor.article || root.isConnected === false) return { ok: false, reason: "document" };
    if (String(root.dataset.docId || "") !== anchor.docId) return { ok: false, reason: "document" };
    if (!editable(root)) return { ok: false, reason: "readonly" };
    var revision = String(root.dataset.revision || root.dataset.version || "");
    if (revision !== anchor.revision || String(root.textContent || "").slice(anchor.start, anchor.end) !== anchor.text) return { ok: false, reason: "stale" };
    return { ok: true };
  }
  function replaceAt(root, start, end, replacement) {
    var found = locate(root, start, end), startNode = found.startNode, endNode = found.endNode;
    if (!startNode || !endNode) return false;
    if (startNode === endNode) {
      var value = String(startNode.nodeValue || "");
      startNode.nodeValue = value.slice(0, found.startOffset) + replacement + value.slice(found.endOffset);
      return true;
    }
    startNode.nodeValue = String(startNode.nodeValue || "").slice(0, found.startOffset) + replacement;
    var between = false;
    for (var i = 0; i < found.nodes.length; i += 1) {
      if (found.nodes[i] === startNode) between = true;
      else if (found.nodes[i] === endNode) break;
      else if (between) found.nodes[i].nodeValue = "";
    }
    endNode.nodeValue = String(endNode.nodeValue || "").slice(found.endOffset);
    return true;
  }
  function applyRange(anchor, replacement) {
    var range = rangeFor(anchor.article, anchor.start, anchor.end);
    var doc = anchor.article.ownerDocument || document;
    if (range && doc && typeof doc.execCommand === "function") {
      var selection = window.getSelection ? window.getSelection() : null;
      if (selection && selection.removeAllRanges && selection.addRange) {
        try {
          selection.removeAllRanges();
          selection.addRange(range);
          if (doc.execCommand("insertText", false, replacement)) return true;
        } catch (error) { /* fall back to the exact text splice */ }
      }
    }
    return replaceAt(anchor.article, anchor.start, anchor.end, replacement);
  }
  function afterChange(anchor) {
    try { if (typeof docsNoteTextLength === "function") docsNoteTextLength(anchor.article, anchor.article.textContent.length); } catch (error) { /* ignore */ }
    try { if (typeof scheduleSave === "function") scheduleSave(anchor.docId, anchor.article.innerHTML); } catch (error) { /* the editor retries */ }
    if (!window.CustomEvent) return;
    try { window.dispatchEvent(new window.CustomEvent("gb:docs-improve-applied", { detail: { anchorId: anchor.id, operation: anchor.operation } })); } catch (error) { /* no listener */ }
  }
  function localize(scope) {
    var nodes = scope.querySelectorAll("[data-i18n]");
    for (var i = 0; i < nodes.length; i += 1) {
      nodes[i].textContent = t(nodes[i].getAttribute("data-i18n"), nodes[i].textContent);
    }
  }
  function setStatus(message, error) {
    var status = state.panel && state.panel.querySelector(".docs-improve-review-status");
    if (!status) return;
    status.textContent = message || "";
    status.classList.toggle("is-error", !!error);
  }
  function reasonText(reason) {
    if (reason === "used") return t("docs-improve-review-used", "This suggestion was already applied.");
    if (reason === "readonly") return t("docs-improve-review-readonly", "This document is read-only. The suggestion was kept.");
    if (reason === "missing" || reason === "document") return t("docs-improve-review-missing", "No selection is linked to this suggestion. Select the passage again.");
    return t("docs-improve-review-stale", "The selected passage changed. The suggestion was kept; select the target again.");
  }
  function removePanel() {
    if (state.panel && state.panel.parentNode) state.panel.parentNode.removeChild(state.panel);
    state.panel = null;
  }
  function removeHint() {
    if (state.hint && state.hint.parentNode) state.hint.parentNode.removeChild(state.hint);
    state.hint = null;
    var stale = document.getElementById ? document.getElementById(HINT_ID) : null;
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
  }
  function refusePanel(reason) {
    if (!state.panel) return;
    state.panel.classList.add("is-stale");
    var replace = state.panel.querySelector('[data-action="replace"]'), insert = state.panel.querySelector('[data-action="insert"]');
    if (replace) replace.disabled = true;
    if (insert) insert.disabled = true;
    setStatus(reasonText(reason), true);
  }
  function renderPanel(anchor, proposal) {
    removePanel();
    var panel = document.createElement("div");
    panel.id = PANEL_ID; panel.className = "docs-improve-review";
    panel.setAttribute("role", "dialog"); panel.setAttribute("aria-modal", "false");
    panel.setAttribute("aria-label", t("docs-improve-review-title", "Review proposed change")); panel.setAttribute("data-view", "original");
    panel.innerHTML =
      '<div class="docs-improve-review-head"><h3 class="docs-improve-review-title" data-i18n="docs-improve-review-title">Review proposed change</h3>' +
      '<button type="button" class="docs-improve-review-close" data-action="discard" aria-label="Close">\u00d7</button></div>' +
      '<div class="docs-improve-review-tabs" role="group"><button type="button" class="docs-improve-review-tab" data-action="view-original" aria-pressed="true">Original</button>' +
      '<button type="button" class="docs-improve-review-tab" data-action="view-proposed" aria-pressed="false">Proposed</button></div>' +
      '<div class="docs-improve-review-grid"><section class="docs-improve-review-side" data-side="original"><h4 class="docs-improve-review-side-title" data-i18n="docs-improve-review-original">Original</h4><div class="docs-improve-review-text" data-improve-text="original"></div></section>' +
      '<section class="docs-improve-review-side" data-side="proposed"><h4 class="docs-improve-review-side-title" data-i18n="docs-improve-review-proposed">Proposed</h4><div class="docs-improve-review-text" data-improve-text="proposed"></div></section></div>' +
      '<div class="docs-improve-review-actions"><button type="button" class="btn-primary" data-action="replace" data-i18n="docs-improve-review-replace">Replace selection</button>' +
      '<button type="button" class="btn-secondary" data-action="insert" data-i18n="docs-improve-review-insert-below">Insert below</button>' +
      '<button type="button" class="btn-secondary" data-action="copy" data-i18n="docs-improve-review-copy">Copy</button>' +
      '<button type="button" class="btn-secondary" data-action="discard" data-i18n="docs-improve-review-discard">Discard</button></div>' +
      '<p class="docs-improve-review-status" role="status" aria-live="polite"></p>';
    localize(panel);
    var close = panel.querySelector(".docs-improve-review-close");
    if (close) close.setAttribute("aria-label", t("action-close", "Close"));
    var original = panel.querySelector('[data-improve-text="original"]');
    var proposed = panel.querySelector('[data-improve-text="proposed"]');
    if (original) original.textContent = anchor.text;
    if (proposed) proposed.textContent = proposal;
    var host = document.getElementById("docs-content");
    if (host && host.parentElement) host.parentElement.insertBefore(panel, host);
    else document.body.appendChild(panel);
    state.panel = panel;
    panel.addEventListener("click", function (event) {
      var target = event.target && event.target.closest ? event.target.closest("[data-action]") : null;
      if (!target) return;
      var action = target.getAttribute("data-action");
      if (action === "replace") apply();
      else if (action === "insert") insertBelow();
      else if (action === "copy") copyProposal();
      else if (action === "discard") discard();
      else if (action === "view-original" || action === "view-proposed") {
        panel.setAttribute("data-view", action === "view-original" ? "original" : "proposed");
        var views = panel.querySelectorAll('[data-action^="view-"]');
        for (var i = 0; i < views.length; i += 1) {
          views[i].setAttribute("aria-pressed", views[i] === target ? "true" : "false");
        }
      }
    });
    var check = validate(anchor);
    if (!check.ok) refusePanel(check.reason);
    return panel;
  }
  function showHint() {
    removeHint();
    var form = document.querySelector("#window-body-chat #chatForm") || document.getElementById("chatForm");
    var host = form && form.parentNode ? form.parentNode
      : (document.querySelector("#window-body-chat") || document.getElementById("chat-app"));
    if (!host) {
      var content = document.getElementById("docs-content");
      host = content && content.parentElement ? content.parentElement : document.body;
    }
    var hint = document.createElement("button");
    hint.type = "button";
    hint.id = HINT_ID;
    hint.className = "docs-improve-hint";
    hint.setAttribute("data-i18n", "docs-improve-review-hint");
    hint.textContent = t("docs-improve-review-hint", "Review change");
    hint.addEventListener("click", function () { preview(); });
    host.appendChild(hint);
    state.hint = hint;
    return hint;
  }
  function completeProposal(value) {
    var text = String(value == null ? "" : value).trim();
    return Boolean(text) && text.length <= 8000 && !/```|^error\b|^failed\b/i.test(text);
  }
  function offer(proposal, options) {
    var opts = options || {};
    var text = String(proposal == null ? "" : proposal).trim();
    if (opts.complete === false || !text || !state.anchor) return false;
    if (opts.anchorId && state.anchor.id !== opts.anchorId) return false;
    state.proposal = text;
    state.awaiting = false;
    if (state.panel && state.panel.isConnected !== false) renderPanel(state.anchor, text);
    else showHint();
    return state.hint || state.panel;
  }
  function preview(options) {
    var opts = options || {};
    if (!state.anchor) return { ok: false, reason: "missing" };
    var text = opts.proposal === undefined ? state.proposal : String(opts.proposal || "");
    if (!text.trim()) return { ok: false, reason: "empty" };
    state.proposal = text;
    renderPanel(state.anchor, text);
    removeHint();
    return { ok: true, anchor: state.anchor, panel: state.panel, check: validate(state.anchor) };
  }
  function apply() {
    var anchor = state.anchor;
    var check = validate(anchor);
    if (!check.ok) {
      refusePanel(check.reason);
      return { ok: false, reason: check.reason, kept: true };
    }
    if (!state.proposal) return { ok: false, reason: "empty", kept: true };
    if (!applyRange(anchor, state.proposal)) {
      setStatus(t("docs-improve-review-failed", "The replacement could not be applied. The suggestion was kept."), true);
      return { ok: false, reason: "failed", kept: true };
    }
    state.used[anchor.id] = true;
    afterChange(anchor);
    removeHint();
    clearHighlight();
    removePanel();
    return { ok: true, anchorId: anchor.id, text: state.proposal };
  }
  function insertBelow() {
    var anchor = state.anchor;
    var check = validate(anchor);
    if (!check.ok) {
      refusePanel(check.reason);
      return { ok: false, reason: check.reason, kept: true };
    }
    if (!state.proposal) return { ok: false, reason: "empty", kept: true };
    var block = blockFor(nodeAt(anchor.article, anchor.start)) || anchor.article.lastChild;
    if (!block || !block.parentNode) return { ok: false, reason: "document", kept: true };
    var paragraph = document.createElement("p");
    paragraph.textContent = state.proposal;
    block.parentNode.insertBefore(paragraph, block.nextSibling || null);
    state.used[anchor.id] = true;
    afterChange(anchor);
    removeHint();
    clearHighlight();
    removePanel();
    return { ok: true, anchorId: anchor.id, inserted: true };
  }
  function copyProposal() {
    var text = state.proposal;
    if (!text) return false;
    var clip = window.navigator && window.navigator.clipboard;
    if (clip && typeof clip.writeText === "function") {
      clip.writeText(text).then(function () { setStatus(t("docs-improve-review-copied", "Copied."), false); })
        .catch(function () { setStatus(t("docs-improve-review-copy-failed", "The proposal could not be copied."), true); });
      return true;
    }
    setStatus(t("docs-improve-review-copy-failed", "The proposal could not be copied."), true);
    return false;
  }
  function discard() {
    state.anchor = null;
    state.proposal = "";
    state.awaiting = false;
    removeHint();
    removePanel();
    clearHighlight();
    return true;
  }
  function chooseSuggestion(value) {
    var operation = operationFor(value);
    if (!state.anchor) capture({ operation: operation, question: value, awaiting: operation !== "discuss" });
    else state.anchor.operation = operation;
    state.awaiting = operation !== "discuss";
    return state.anchor ? state.anchor.id : "";
  }
  if (window.addEventListener) {
    window.addEventListener("gb:docs-improve-proposal", function (event) {
      var detail = event && event.detail || {};
      offer(detail.text || detail.proposal, detail);
    });
    window.addEventListener("gb-chat-bot-complete", function (event) {
      if (!state.awaiting || !state.anchor) return;
      var input = document.querySelector("#window-body-chat #messageInput") || document.getElementById("messageInput");
      if (!input || String(input.dataset && input.dataset.docsImproveAnchor || "") !== state.anchor.id) return;
      var detail = event && event.detail || {};
      if (!completeProposal(detail.content)) return;
      offer(detail.content, { complete: true, anchorId: state.anchor.id });
    });
  }
  window.GBDocsImproveReview = {
    capture: capture,
    chooseSuggestion: chooseSuggestion,
    operationFor: operationFor,
    offer: offer,
    preview: preview,
    apply: apply,
    insertBelow: insertBelow,
    copy: copyProposal,
    discard: discard,
    validate: function () { return validate(state.anchor); },
    state: state
  };
})(window, document);
