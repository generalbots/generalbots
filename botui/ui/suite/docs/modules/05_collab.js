"use strict";
var docsCollabReady = false;

function initCollab() {
  if (!window.GBCollab || docsCollabReady) return;
  docsCollabReady = true;

  var gb = window.GBCollab;
  var typingEl = document.getElementById("typing-indicator");
  var currentDocId = "";
  var syncScheduled = false;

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
    collaboratorsEl: document.getElementById("collaborators"),
    typingEl: typingEl,
    onConnect: function () {
      // #3710 — a reconnect may have missed whole-body changes. The next save
      // reads the revision once and merges before writing.
      if (window.DocsConflictGuard && typeof window.DocsConflictGuard.markRemote === "function") {
        window.DocsConflictGuard.markRemote(currentDocId);
      }
    },
    onDisconnect: function () {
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
    },
    onTyping: function (msg) {
      var map = (window.__gbTypingUsers = window.__gbTypingUsers || new Map());
      if (msg.msg_type === "typing_start") map.set(msg.user_id, msg);
      else map.delete(msg.user_id);
      var arr = Array.from(map.values()).filter(function (m) {
        var raw = m && m.timestamp;
        var ms = typeof raw === "number" ? raw : (typeof raw === "string" ? Date.parse(raw) : 0);
        var age = ms > 0 ? Date.now() - ms : 0;
        return age < 5000;
      });
      if (window.GBCollab && window.GBCollab.helpers) {
        window.GBCollab.helpers.renderTypingIndicator(typingEl, arr);
      }
    },
    onEdit: function (msg) {
      if (!msg) return;
      var article = document.querySelector("article[contenteditable]");
      if (!article || article.dataset.suppressRemote) return;
      var hasDelta = typeof msg.position === "number" && (typeof msg.removeLength === "number" || typeof msg.length === "number");
      article.dataset.suppressRemote = "1";
      if (hasDelta) {
        var pos = Math.max(0, msg.position | 0);
        var removeLength = typeof msg.removeLength === "number" ? msg.removeLength : (msg.length && msg.length > 0 && msg.content === "" ? msg.length : 0);
        applyDeltaEdit(article, pos, msg.content, removeLength);
      } else if (typeof msg.content === "string") {
        var offset = getCaretCharacterOffsetWithin(article);
        article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(msg.content) : "";
        setCaretPosition(article, offset);
        // #3724 — a whole-body remote replacement bypasses applyDeltaEdit, so
        // move the cached length before the next paste reads it.
        if (typeof docsNoteTextLength === "function") docsNoteTextLength(article, article.textContent.length);
      }
      article.dataset.suppressRemote = "";
      updatePageCount();
      // #3738 — a remote edit changes the revision, so an undo prepared before
      // it can never write the old HTML over the collaborator's change.
      if (window.DocsNav && typeof window.DocsNav.markEditorStale === "function") {
        window.DocsNav.markEditorStale("remote-update");
      }
    }
  };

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
