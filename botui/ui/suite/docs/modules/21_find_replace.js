"use strict";

(function () {
  var NS = window.DocsNav;
  if (!NS) return;
  var tr = NS.tr;
  var undoStack = [];
  var staleReason = "";
  var FALLBACK_SEQ = 0;
  var lastFocus = null;
  var keyHandler = null;

  // #3738 — the undo stack is scoped to an editor/document transaction. A
  // document change, a remote update or closing the editor invalidates it.
  function invalidateReplaceHistory(reason) {
    undoStack.length = 0;
    staleReason = reason || "stale";
  }
  NS.invalidateReplaceHistory = invalidateReplaceHistory;

  function fallbackIdentity(article) {
    if (!article) return null;
    if (!article.__gbFindReplaceInstance) {
      FALLBACK_SEQ += 1;
      article.__gbFindReplaceInstance = "find-replace-" + FALLBACK_SEQ;
    }
    if (typeof article.__gbFindReplaceRevision !== "number") article.__gbFindReplaceRevision = 0;
    return { article: article, editorInstance: article.__gbFindReplaceInstance,
      docId: article.dataset ? String(article.dataset.docId || "") : "",
      revision: article.__gbFindReplaceRevision };
  }

  function identityFor(article) {
    if (typeof NS.editorIdentity === "function") return NS.editorIdentity();
    return fallbackIdentity(article);
  }

  function sameTransaction(transaction, identity) {
    if (!transaction || !identity || !identity.article) return false;
    if (transaction.article !== identity.article ||
        transaction.editorInstance !== identity.editorInstance ||
        transaction.docId !== identity.docId ||
        transaction.revision !== identity.revision) return false;
    return typeof transaction.appliedHtml !== "string" ||
      identity.article.innerHTML === transaction.appliedHtml;
  }

  function undoUnavailable() {
    var message = tr("docs-find-undo-unavailable", "Undo unavailable: the document changed since the replacement");
    NS.status(message);
    if (window.GBSuite && typeof window.GBSuite.toast === "function") window.GBSuite.toast(message, "warn");
    return false;
  }

  function optionsFrom(dialog) {
    function checked(id) {
      var el = dialog && dialog.querySelector("#" + id);
      return !!(el && el.checked);
    }
    function value(id) {
      var el = dialog && dialog.querySelector("#" + id);
      return el ? el.value : "";
    }
    return {
      regex: checked("fr-regex"),
      wholeWord: checked("fr-word"),
      matchCase: checked("fr-case"),
      style: value("fr-style") || "any",
      scope: value("fr-scope") || "all"
    };
  }

  function matcher(query, options) {
    try {
      if (options.regex) return new RegExp(query, options.matchCase ? "g" : "gi");
      var escaped = String(query).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      if (options.wholeWord) escaped = "\\b" + escaped + "\\b";
      return new RegExp(escaped, options.matchCase ? "g" : "gi");
    } catch (error) {
      return null;
    }
  }

  function styleAllows(node, filter) {
    if (!filter || filter === "any") return true;
    var el = node && node.parentElement;
    if (!el) return false;
    if (filter === "bold") return el.tagName === "B" || el.tagName === "STRONG" || parseInt(el.style.fontWeight, 10) >= 700;
    if (filter === "italic") return el.tagName === "I" || el.tagName === "EM" || el.style.fontStyle === "italic";
    if (filter === "heading") return /^H[1-6]$/.test(el.tagName || "");
    return true;
  }

  function textNodeOrder(root) {
    var order = [];
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, null);
    while (walker.nextNode()) order.push(walker.currentNode);
    return order;
  }

  function textNodeKeys(root) {
    var order = textNodeOrder(root);
    var extra = [];
    function key(node) {
      var index = order.indexOf(node);
      if (index >= 0) return String(index);
      index = extra.indexOf(node);
      if (index < 0) index = extra.push(node) - 1;
      return "x" + index;
    }
    return { order: order, key: key };
  }

  function blockText(scope, style) {
    var segments = [];
    var text = "";
    var walker = document.createTreeWalker(scope.node, NodeFilter.SHOW_TEXT, null);
    while (walker.nextNode()) {
      var node = walker.currentNode;
      if (!styleAllows(node, style)) continue;
      var value = node.textContent || "";
      if (!value) continue;
      segments.push({ node: node, start: text.length, end: text.length + value.length });
      text += value;
    }
    return { text: text, segments: segments };
  }

  function rangeSegments(segments, start, end) {
    var result = [];
    for (var index = 0; index < segments.length; index += 1) {
      var segment = segments[index];
      if (start === end) {
        if (start >= segment.start && start <= segment.end) {
          result.push({ node: segment.node, start: start - segment.start, end: start - segment.start });
          return result;
        }
        continue;
      }
      if (segment.end <= start || segment.start >= end) continue;
      result.push({
        node: segment.node,
        start: Math.max(start, segment.start) - segment.start,
        end: Math.min(end, segment.end) - segment.start
      });
    }
    return result;
  }

  function matchesIn(article, query, options) {
    var result = [];
    if (!query || !article) return result;
    var opts = options || {};
    var pattern = matcher(query, opts);
    if (!pattern) return result;
    var scopes = NS.searchScopes(article);
    var headings = [];
    try {
      headings = Array.prototype.slice.call(article.querySelectorAll("h1,h2,h3,h4,h5,h6"));
    } catch (error) {
      headings = [];
    }
    var keys = textNodeKeys(article);
    var seen = Object.create(null);
    scopes.forEach(function (scope) {
      if (opts.scope && opts.scope !== "all" && scope.scope !== opts.scope) return;
      // #3739 — search the concatenated text of the block so a word split by
      // inline formatting (c<strong>at</strong>) is found; each match keeps the
      // per-text-node ranges it covers.
      var block = blockText(scope, opts.style);
      if (!block.text) return;
      pattern.lastIndex = 0;
      var match;
      while ((match = pattern.exec(block.text)) !== null) {
        var segments = rangeSegments(block.segments, match.index, match.index + match[0].length);
        if (match[0].length === 0) pattern.lastIndex++;
        if (!segments.length) continue;
        // Overlapping scopes (a td and the p inside it) expose the same source
        // node; the same document range must be replaced exactly once.
        var key = segments.map(function (segment) {
          return keys.key(segment.node) + ":" + segment.start + ":" + segment.end;
        }).join("|");
        if (seen[key]) continue;
        seen[key] = true;
        result.push({
          node: segments[0].node,
          start: segments[0].start,
          end: segments[0].end,
          text: match[0],
          scope: scope.scope,
          block: scope.node,
          headingIndex: headings.indexOf(scope.node),
          segments: segments
        });
      }
    });
    return result;
  }

  NS.findMatches = function (query, options) {
    return matchesIn(NS.getArticle(), query, options);
  };

  function applyToClone(clone, query, options, replacement) {
    var matches = matchesIn(clone, query, options);
    if (!matches.length) return 0;
    var keys = textNodeKeys(clone);
    var order = keys.order;
    var edits = [];
    var seen = Object.create(null);
    matches.forEach(function (match) {
      match.segments.forEach(function (segment, index) {
        var key = keys.key(segment.node) + ":" + segment.start + ":" + segment.end;
        if (seen[key]) return;
        seen[key] = true;
        edits.push({
          node: segment.node,
          start: segment.start,
          end: segment.end,
          text: index === 0 ? replacement : ""
        });
      });
    });
    // Apply in reverse document order: later ranges first, so offsets in the
    // same text node stay valid while the replacement text changes length.
    edits.sort(function (a, b) {
      var byNode = order.indexOf(b.node) - order.indexOf(a.node);
      return byNode !== 0 ? byNode : b.start - a.start;
    });
    edits.forEach(function (edit) {
      var text = edit.node.data != null ? edit.node.data : (edit.node.textContent || "");
      edit.node.data = text.slice(0, edit.start) + edit.text + text.slice(edit.end);
    });
    return matches.length;
  }

  function replaceAll(dialog) {
    var article = NS.getArticle();
    if (!article) return;
    var query = dialog.querySelector("#fr-find").value || "";
    if (!query) {
      NS.status(tr("docs-find-enter-term", "Enter text to find"));
      return;
    }
    var options = optionsFrom(dialog);
    if (options.regex && !matcher(query, options)) {
      NS.status(tr("docs-find-invalid-regex", "Invalid regular expression"));
      return;
    }
    var replacement = dialog.querySelector("#fr-replace").value || "";
    var clone = article.cloneNode(true);
    var count = applyToClone(clone, query, options, replacement);
    if (!count) {
      NS.status(tr("docs-nav-no-results", "No matches"));
      return;
    }
    var validation = NS.validateHtml(clone.innerHTML, article.innerHTML);
    if (!validation.ok) {
      NS.status(validation.error);
      return;
    }
    var identity = identityFor(article);
    var transaction = { article: article,
      editorInstance: identity ? identity.editorInstance : "",
      docId: identity ? identity.docId : (article.dataset ? String(article.dataset.docId || "") : ""),
      revision: identity ? identity.revision : 0,
      html: article.innerHTML };
    undoStack.push(transaction);
    staleReason = "";
    article.innerHTML = clone.innerHTML;
    transaction.appliedHtml = article.innerHTML;
    NS.save();
    NS.status(tr("docs-find-replaced", "Replaced {$n} occurrences", { n: count }));
    if (NS.refreshPane) NS.refreshPane();
    renderPreview(dialog, []);
  }

  NS.undoReplace = function () {
    // Capture the pending transaction before asking for the identity: detecting
    // a document change may already have invalidated the history.
    var pending = undoStack.length ? undoStack[undoStack.length - 1] : null;
    var article = NS.getArticle();
    var identity = identityFor(article);
    if (!pending) {
      if (staleReason) {
        staleReason = "";
        return undoUnavailable();
      }
      NS.status(tr("docs-find-nothing-to-undo", "Nothing to undo"));
      return false;
    }
    if (!article || !sameTransaction(pending, identity)) {
      // Stale or unrelated: leave the active editor and storage untouched.
      invalidateReplaceHistory("stale");
      staleReason = "";
      return undoUnavailable();
    }
    undoStack.pop();
    staleReason = "";
    article.innerHTML = pending.html;
    NS.save();
    NS.status(tr("docs-find-undo-done", "Replacement undone"));
    if (NS.refreshPane) NS.refreshPane();
    return true;
  };

  function renderPreview(dialog, matches) {
    var host = dialog.querySelector("#fr-result");
    if (!host) return;
    if (!matches.length) {
      host.innerHTML = '<div class="gb-nav-empty">' + NS.escapeHtml(tr("docs-find-no-preview", "No matches to preview")) + "</div>";
      return;
    }
    var html = [];
    matches.slice(0, 30).forEach(function (match) {
      html.push('<div class="gb-fr-preview-row"><span class="gb-fr-scope">' + NS.escapeHtml(match.scope) +
        "</span> " + NS.escapeHtml(match.block.textContent.slice(0, 120)) + "</div>");
    });
    host.innerHTML = html.join("");
  }

  function preview(dialog) {
    var query = dialog.querySelector("#fr-find").value || "";
    var options = optionsFrom(dialog);
    if (!query) {
      renderPreview(dialog, []);
      NS.status("");
      return;
    }
    if (options.regex && !matcher(query, options)) {
      NS.status(tr("docs-find-invalid-regex", "Invalid regular expression"));
      return;
    }
    var matches = NS.findMatches(query, options);
    renderPreview(dialog, matches);
    NS.status(tr("docs-find-matches", "{$n} matches", { n: matches.length }));
    if (NS.navSetQuery) NS.navSetQuery(query);
    else NS.currentQuery = query;
  }

  function close() {
    var host = document.getElementById("docs-modal-container");
    if (host) host.innerHTML = "";
    if (keyHandler) {
      document.removeEventListener("keydown", keyHandler, true);
      keyHandler = null;
    }
    if (lastFocus && typeof lastFocus.focus === "function") lastFocus.focus();
    lastFocus = null;
  }

  function trapFocus(dialog, event) {
    var focusables = Array.prototype.slice.call(dialog.querySelectorAll(
      'button,input,select,textarea,[href],[tabindex]:not([tabindex="-1"])'
    )).filter(function (node) { return !node.disabled && node.offsetParent !== null; });
    if (!focusables.length) return;
    var first = focusables[0];
    var last = focusables[focusables.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  NS.openFindReplace = function () {
    var host = document.getElementById("docs-modal-container");
    if (!host) return;
    lastFocus = document.activeElement;
    var scopes = [
      ["all", "docs-find-scope-all", "All"],
      ["body", "docs-find-scope-body", "Body"],
      ["headers", "docs-find-scope-headers", "Headers"],
      ["footers", "docs-find-scope-footers", "Footers"],
      ["footnotes", "docs-find-scope-footnotes", "Footnotes"],
      ["comments", "docs-find-scope-comments", "Comments"],
      ["textboxes", "docs-find-scope-textboxes", "Text boxes"]
    ];
    var html = [
      '<div class="docs-modal gb-fr-backdrop" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-modal-backdrop);">',
      '<div class="gb-fr-dialog" role="dialog" aria-modal="true" aria-labelledby="gb-fr-title" style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:620px;max-width:92vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:12px;">',
      '<h3 id="gb-fr-title" style="margin:0;font-size: var(--id-text-base);">' + NS.escapeHtml(tr("docs-find-title", "Find and replace")) + "</h3>",
      '<div class="gb-fr-grid">',
      '<label class="gb-fr-field">' + NS.escapeHtml(tr("docs-find", "Find")) + '<input id="fr-find" type="text" /></label>',
      '<label class="gb-fr-field">' + NS.escapeHtml(tr("docs-replace", "Replace")) + '<input id="fr-replace" type="text" /></label>',
      "</div>",
      '<div class="gb-fr-options">'
    ];
    [["fr-regex", "docs-find-regex", "Regular expression"],
     ["fr-word", "docs-find-whole-word", "Whole word"],
     ["fr-case", "docs-find-match-case", "Match case"]].forEach(function (opt) {
      html.push('<label class="gb-fr-check"><input id="' + opt[0] + '" type="checkbox" /> ' +
        NS.escapeHtml(tr(opt[1], opt[2])) + "</label>");
    });
    html.push("</div>");
    html.push('<div class="gb-fr-filters"><label class="gb-fr-field">' + NS.escapeHtml(tr("docs-find-style", "Style / format")) +
      '<select id="fr-style">' +
      [["any", "docs-find-style-any", "Any style"], ["bold", "docs-find-style-bold", "Bold"],
       ["italic", "docs-find-style-italic", "Italic"], ["heading", "docs-find-style-heading", "Heading"]]
        .map(function (o) { return '<option value="' + o[0] + '">' + NS.escapeHtml(tr(o[1], o[2])) + "</option>"; }).join("") +
      '</select></label><label class="gb-fr-field">' + NS.escapeHtml(tr("docs-find-scope", "Scope")) +
      '<select id="fr-scope">' +
      scopes.map(function (o) { return '<option value="' + o[0] + '">' + NS.escapeHtml(tr(o[1], o[2])) + "</option>"; }).join("") +
      "</select></label></div>");
    html.push('<div class="gb-fr-actions">' +
      '<button type="button" id="fr-preview-btn" class="gb-fr-btn">' + NS.escapeHtml(tr("docs-find-preview", "Preview")) + "</button>" +
      '<button type="button" id="fr-replace-all" class="gb-fr-btn gb-fr-primary">' + NS.escapeHtml(tr("docs-find-replace-all", "Replace all")) + "</button>" +
      '<button type="button" id="fr-undo" class="gb-fr-btn">' + NS.escapeHtml(tr("docs-find-undo", "Undo replace")) + "</button>" +
      '<button type="button" id="fr-close" class="gb-fr-btn">' + NS.escapeHtml(tr("docs-find-close", "Close")) + "</button></div>");
    html.push('<div class="gb-fr-preview" id="fr-result"></div>');
    html.push('<div class="gb-nav-status" id="docs-fr-status" role="status" aria-live="polite"></div>');
    html.push("</div></div>");
    host.innerHTML = html.join("");
    var dialog = host.querySelector(".gb-fr-dialog");
    dialog.querySelector("#fr-close").addEventListener("click", close);
    dialog.querySelector("#fr-preview-btn").addEventListener("click", function () { preview(dialog); });
    dialog.querySelector("#fr-replace-all").addEventListener("click", function () { replaceAll(dialog); });
    dialog.querySelector("#fr-undo").addEventListener("click", function () { NS.undoReplace(); });
    dialog.addEventListener("click", function (event) {
      if (event.target === dialog.parentNode) close();
    });
    keyHandler = function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      } else if (event.key === "Tab") {
        trapFocus(dialog, event);
      }
    };
    document.addEventListener("keydown", keyHandler, true);
    var input = dialog.querySelector("#fr-find");
    if (input) input.focus();
  };

  NS.replaceAll = replaceAll;
  NS.closeFindReplace = close;
})();
