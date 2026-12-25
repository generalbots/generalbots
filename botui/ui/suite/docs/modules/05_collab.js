"use strict";
var docsCollabReady = false;

// #3867 — bold, italic and underline change markup only, so they travel as a
// mark over a plain-text range instead of a replacement of the selected text.
// The receiver builds the inline tag from the mark name and applies it
// idempotently: a second identical event must not nest another wrapper.
var DOCS_INLINE_MARK_TAGS = { bold: "strong", italic: "em", underline: "u" };

function docsInlineNodeText(node) {
  if (!node) return "";
  return node.nodeType === 3 ? String(node.nodeValue || "") : String(node.textContent || "");
}

function docsInlineTextNodes(root) {
  var out = [];
  function walk(node) {
    var children = node && node.childNodes ? node.childNodes : [];
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (child.nodeType === 3) out.push(child);
      else if (child.nodeType === 1) walk(child);
    }
  }
  walk(root);
  return out;
}

function docsInlineMarkMatches(el, mark) {
  if (!el || el.nodeType !== 1) return false;
  var tag = String(el.tagName || "").toUpperCase();
  var style = el.style || {};
  if (mark === "bold") {
    if (tag === "B" || tag === "STRONG") return true;
    var weight = String(style.fontWeight || "");
    return weight === "bold" || parseInt(weight, 10) >= 600;
  }
  if (mark === "italic") {
    return tag === "I" || tag === "EM" || String(style.fontStyle || "") === "italic";
  }
  if (mark === "underline") {
    var decoration = String(style.textDecorationLine || style.textDecoration || "");
    return tag === "U" || decoration.indexOf("underline") >= 0;
  }
  return false;
}

function docsInlineMarkAncestor(node, mark, root) {
  var el = node && node.parentNode;
  while (el && el !== root) {
    if (docsInlineMarkMatches(el, mark)) return el;
    el = el.parentNode;
  }
  return null;
}

function docsInlineSplitText(node, offset) {
  var text = docsInlineNodeText(node);
  if (offset <= 0 || offset >= text.length) return node;
  if (typeof node.splitText === "function") return node.splitText(offset);
  var doc = node.ownerDocument || document;
  var tail = doc.createTextNode(text.slice(offset));
  node.nodeValue = text.slice(0, offset);
  if (node.parentNode) node.parentNode.insertBefore(tail, node.nextSibling);
  return tail;
}

// Boundary splits keep every targeted text node fully inside the range, so a
// mark can be wrapped or unwrapped without touching neighbouring formatting.
function docsInlineSplitAt(root, offset) {
  var nodes = docsInlineTextNodes(root);
  var seen = 0;
  for (var i = 0; i < nodes.length; i += 1) {
    var length = docsInlineNodeText(nodes[i]).length;
    if (offset === seen) return nodes[i];
    if (offset > seen && offset < seen + length) {
      return docsInlineSplitText(nodes[i], offset - seen);
    }
    seen += length;
  }
  return null;
}

function docsInlineRangeNodes(root, start, end) {
  var nodes = docsInlineTextNodes(root);
  var seen = 0;
  var out = [];
  for (var i = 0; i < nodes.length; i += 1) {
    var length = docsInlineNodeText(nodes[i]).length;
    if (length > 0 && seen >= start && seen + length <= end) out.push(nodes[i]);
    seen += length;
  }
  return out;
}

function docsInlineElementCovered(el, nodes) {
  var texts = docsInlineTextNodes(el);
  var total = 0;
  var inside = 0;
  for (var i = 0; i < texts.length; i += 1) {
    var length = docsInlineNodeText(texts[i]).length;
    total += length;
    if (nodes.indexOf(texts[i]) >= 0) inside += length;
  }
  return total > 0 && inside === total;
}

function docsInlineUnwrap(el) {
  var parent = el && el.parentNode;
  if (!parent) return;
  while (el.firstChild) {
    var child = el.firstChild;
    el.removeChild(child);
    parent.insertBefore(child, el);
  }
  parent.removeChild(el);
}

// The wrapper also covers text outside the range. Rebuild it so only the
// targeted nodes lose the mark; the rest keeps the same inline tag.
function docsInlineUnwrapPartial(root, ancestor, nodes, mark, tag) {
  var texts = docsInlineTextNodes(ancestor);
  var outside = [];
  for (var i = 0; i < texts.length; i += 1) {
    if (nodes.indexOf(texts[i]) < 0 && docsInlineNodeText(texts[i]).length > 0) outside.push(texts[i]);
  }
  docsInlineUnwrap(ancestor);
  var doc = ancestor.ownerDocument || document;
  for (var j = 0; j < outside.length; j += 1) {
    var text = outside[j];
    if (docsInlineMarkAncestor(text, mark, root)) continue;
    var wrapper = doc.createElement(tag);
    text.parentNode.insertBefore(wrapper, text);
    wrapper.appendChild(text);
  }
}

function docsInlineMarkState(root, start, end, mark) {
  if (!root || !DOCS_INLINE_MARK_TAGS[mark]) return false;
  var nodes = docsInlineRangeNodes(root, Math.max(0, start | 0), Math.max(0, end | 0));
  if (!nodes.length) return false;
  for (var i = 0; i < nodes.length; i += 1) {
    if (!docsInlineMarkAncestor(nodes[i], mark, root)) return false;
  }
  return true;
}

function docsApplyInlineMark(root, position, length, mark, active) {
  var tag = DOCS_INLINE_MARK_TAGS[mark];
  if (!root || !tag) return false;
  var start = Math.max(0, position | 0);
  var end = start + Math.max(0, length | 0);
  if (end <= start) return false;
  docsInlineSplitAt(root, start);
  docsInlineSplitAt(root, end);
  var nodes = docsInlineRangeNodes(root, start, end);
  if (!nodes.length) return false;
  var changed = false;
  for (var i = 0; i < nodes.length; i += 1) {
    var node = nodes[i];
    var ancestor = docsInlineMarkAncestor(node, mark, root);
    if (active) {
      if (ancestor) continue;
      var wrapper = (root.ownerDocument || document).createElement(tag);
      node.parentNode.insertBefore(wrapper, node);
      wrapper.appendChild(node);
      changed = true;
    } else if (ancestor) {
      if (docsInlineElementCovered(ancestor, nodes)) docsInlineUnwrap(ancestor);
      else docsInlineUnwrapPartial(root, ancestor, nodes, mark, tag);
      changed = true;
    }
  }
  return changed;
}
window.docsApplyInlineMark = docsApplyInlineMark;
window.docsInlineMarkState = docsInlineMarkState;

// #3855 — one received event, applied as the sender intended. Kept as a pure
// article/message function so the two-editor regression can replay the real
// receive path without a socket.
function docsApplyCollabEdit(article, msg) {
  if (!article || !msg) return false;
  var hasDelta = typeof msg.position === "number" &&
    (typeof msg.removeLength === "number" || typeof msg.length === "number");
  if (msg.format === "html" && typeof msg.content === "string") {
    // #3855 — a translation is one complete formatted body between a known
    // pre-image and its result. Swapping the body keeps every changed block
    // and every inline mark, so the replay equals the sender's autosave.
    var htmlOffset = getCaretCharacterOffsetWithin(article);
    article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(msg.content) : "";
    try {
      setCaretPosition(article, Math.min(htmlOffset, (article.textContent || "").length));
    } catch (error) {
      window.gbLogError ? gbLogError(error, "docsApplyCollabEdit") : console.error("docsApplyCollabEdit", error);
    }
    if (typeof docsNoteTextLength === "function") docsNoteTextLength(article, article.textContent.length);
    return true;
  }
  if (msg.format === "paragraph" || msg.format === "lineBreak") {
    // #3865 — Enter/Shift+Enter carry the block(s) they produced so the peer
    // receives the paragraph or line break even when the text length is equal.
    return typeof docsApplyStructureEdit === "function"
      ? docsApplyStructureEdit(article, msg)
      : false;
  }
  if (msg.format && typeof msg.format === "string" && typeof docsApplyInlineMark === "function") {
    // #3867 — a mark event never replaces the text; it only wraps or unwraps
    // the same range, so applying it twice is a no-op.
    docsApplyInlineMark(article, msg.position, msg.length, msg.format, msg.active !== false);
    return true;
  }
  if (hasDelta) {
    var pos = Math.max(0, msg.position | 0);
    var removeLength = typeof msg.removeLength === "number"
      ? msg.removeLength
      : (msg.length && msg.length > 0 && msg.content === "" ? msg.length : 0);
    applyDeltaEdit(article, pos, msg.content, removeLength);
    return true;
  }
  if (typeof msg.content === "string") {
    var offset = getCaretCharacterOffsetWithin(article);
    article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(msg.content) : "";
    setCaretPosition(article, offset);
    // #3724 — a whole-body remote replacement bypasses applyDeltaEdit, so
    // move the cached length before the next paste reads it.
    if (typeof docsNoteTextLength === "function") docsNoteTextLength(article, article.textContent.length);
    return true;
  }
  return false;
}
window.docsApplyCollabEdit = docsApplyCollabEdit;

function initCollab() {
  if (!window.GBCollab || docsCollabReady) return;
  docsCollabReady = true;

  var gb = window.GBCollab;
  var typingEl = document.getElementById("typing-indicator");
  var currentDocId = "";
  var syncScheduled = false;
  var typingTimer = null;
  function typingMap() { return (window.__gbTypingUsers = window.__gbTypingUsers || new Map()); }
  function renderTyping() {
    var map = typingMap();
    var now = Date.now();
    var arr = [];
    var next = Infinity;
    map.forEach(function (m, id) {
      var raw = m && m.timestamp;
      var ms = typeof raw === "number" ? raw : (typeof raw === "string" ? Date.parse(raw) : 0);
      var age = ms > 0 ? now - ms : 0;
      if (age >= 5000) { map.delete(id); return; }
      if (ms > 0) next = Math.min(next, 5000 - age);
      arr.push(m);
    });
    if (typingTimer) { clearTimeout(typingTimer); typingTimer = null; }
    if (arr.length && isFinite(next)) typingTimer = setTimeout(renderTyping, Math.max(100, next));
    if (window.GBCollab && window.GBCollab.helpers) {
      window.GBCollab.helpers.renderTypingIndicator(typingEl, arr);
    }
  }
  function pruneTyping(users) {
    var active = new Set((users || []).map(function (u) { return u && u.user_id; }));
    typingMap().forEach(function (_, id) { if (!active.has(id)) typingMap().delete(id); });
    renderTyping();
  }

  function renderedDocId() {
    var article = document.querySelector("article[contenteditable]");
    var id = article && article.dataset ? article.dataset.docId : "";
    if (id && typeof docsIsBlankDocUnsaved === "function" && docsIsBlankDocUnsaved(article)) return "";
    if (!id || id === "current" || !/^[A-Za-z0-9_.-]+$/.test(id)) return "";
    return id;
  }

  function collabUrl(id) {
    var loc = window.location;
    var proto = loc.protocol === "https:" ? "wss:" : "ws:";
    return proto + "//" + loc.host + "/ws/docs/" + encodeURIComponent(id);
  }

  var opts = {
    app: "docs",
    // #4128 — the collaboration retry notice belongs to this editor's own
    // window body, so it leaves the desktop when the Docs window closes.
    host: function () {
      var article = document.querySelector("article[contenteditable]");
      return article && article.closest ? article.closest(".window-body-glass, .window-body") : null;
    },
    collaboratorsEl: document.getElementById("collaborators"),
    typingEl: typingEl,
    onConnect: function () {
      // #3710 — a reconnect may have missed whole-body changes. The next save
      // reads the revision once and merges before writing.
      if (window.DocsConflictGuard && typeof window.DocsConflictGuard.markRemote === "function") {
        window.DocsConflictGuard.markRemote(currentDocId);
      }
      if (typeof window.docsCollabCatchUp === "function") window.docsCollabCatchUp(currentDocId);
    },
    onDisconnect: function () {
      typingMap().clear();
      renderTyping();
      if (window.DocsPresence) window.DocsPresence.clearAll();
    },
    onMessage: function (msg) {
      if (!msg || !window.DocsPresence) return;
      if (msg.msg_type === "cursor") window.DocsPresence.cursor(msg);
    },
    onSelection: function (msg) {
      if (window.DocsPresence) window.DocsPresence.selection(msg);
    },
    onPresence: function (users) {
      if (window.DocsPresence) window.DocsPresence.sync(users);
      pruneTyping(users);
    },
    onResync: function (info) {
      window.__gbLastResync = info || { reason: "lagged", skipped: 0 };
      if (window.DocsConflictGuard && typeof window.DocsConflictGuard.markRemote === "function") {
        window.DocsConflictGuard.markRemote(currentDocId);
      }
      if (window.DocsNav && typeof window.DocsNav.markEditorStale === "function") {
        window.DocsNav.markEditorStale("remote-resync");
      }
      if (window.GBCollabA11y && typeof window.GBCollabA11y.announce === "function") {
        var text = window.gbT ? window.gbT("collab-resync", "Syncing missed changes…") : "Syncing missed changes…";
        window.GBCollabA11y.announce(text);
      }
      if (typeof window.docsCollabCatchUp === "function") window.docsCollabCatchUp(currentDocId);
    },
    onTyping: function (msg) {
      var map = typingMap();
      if (!msg) return;
      if (msg.msg_type === "typing_start") map.set(msg.user_id, msg);
      else map.delete(msg.user_id);
      renderTyping();
    },
    onEdit: function (msg) {
      if (!msg) return;
      var article = document.querySelector("article[contenteditable]");
      if (!article || article.dataset.suppressRemote) return;
      article.dataset.suppressRemote = "1";
      docsApplyCollabEdit(article, msg);
      article.dataset.suppressRemote = "";
      updatePageCount();
      // #3738 — a remote edit changes the revision, so an undo prepared before
      // it can never write the old HTML over the collaborator's change.
      if (window.DocsNav && typeof window.DocsNav.markEditorStale === "function") {
        window.DocsNav.markEditorStale("remote-update");
      }
    }
  };

  // #4128 — closing this Docs window retires its notice and its pending
  // retry; a stale copy is never appended over Files. Reopening reconnects
  // through the existing MutationObserver with a fresh document id.
  if (document.addEventListener) {
    document.addEventListener("gb-window-close", function (event) {
      var id = event && event.detail && event.detail.id;
      if (!id || (id !== "docs" && id.indexOf("docs-") !== 0)) return;
      currentDocId = "";
      if (!gb.opts || gb.opts.app !== "docs") return;
      if (typeof gb.dispose === "function") gb.dispose();
      else gb.disconnect();
    });
  }

  function sync() {
    var id = renderedDocId();
    if (!id || id === currentDocId) return;
    var hadConnection = !!currentDocId;
    currentDocId = id;
    // #3209 — the model and review state are server-persisted per document;
    // follow the same document switch as the collaboration socket.
    if (window.DocsModel && typeof window.DocsModel.syncFromServer === "function") {
      window.DocsModel.syncFromServer(id);
    }
    if (window.DocsReview && typeof window.DocsReview.syncFromServer === "function") {
      window.DocsReview.syncFromServer(id);
    }
    if (typeof bindDocsBadge === "function") {
      try { bindDocsBadge(); } catch (e) {
        window.gbLogError ? gbLogError(e, "bindDocsBadge") : console.error("bindDocsBadge", e);
      }
    }
    if (!hadConnection) {
      opts.docId = id;
      gb.connect(opts);
      return;
    }
    if (gb.opts) gb.opts.docId = id;
    gb.docId = id;
    gb.url = collabUrl(id);
    gb.disconnect();
    gb._scheduleReconnect();
  }

  function scheduleSync() {
    if (syncScheduled) return;
    syncScheduled = true;
    setTimeout(function () { syncScheduled = false; sync(); }, 0);
  }

  function onMutations(records) {
    for (var i = 0; i < records.length; i++) {
      var record = records[i];
      if (record.type === "attributes") { scheduleSync(); return; }
      var nodes = record.addedNodes.length ? record.addedNodes : record.removedNodes;
      for (var j = 0; j < nodes.length; j++) {
        var node = nodes[j];
        if (node.nodeType === 1 &&
            (node.tagName === "ARTICLE" ||
             (node.querySelector && node.querySelector("article[contenteditable]")))) {
          scheduleSync();
          return;
        }
      }
    }
  }

  sync();

  if (typeof MutationObserver === "function") {
    new MutationObserver(onMutations).observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["data-doc-id"]
    });
  }

  window.docsSyncCollab = sync;
}
