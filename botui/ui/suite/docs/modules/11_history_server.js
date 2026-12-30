"use strict";
(function () {
  var busy = false;

  function tr(key, fallback) {
    if (typeof docsT === "function") return docsT(key, fallback);
    if (window.gbT) return window.gbT(key, fallback);
    return fallback || key;
  }

  function activeArticle() {
    return document.querySelector("#window-docs article[contenteditable], #docs-app article[contenteditable], article[contenteditable]");
  }

  function docId() {
    var view = document.getElementById("doc-view");
    var id = view ? view.getAttribute("data-id") : null;
    if (!id || id === "current") {
      var article = activeArticle();
      if (article && article.dataset) id = article.dataset.docId || null;
    }
    return id && id !== "current" ? String(id) : null;
  }

  function expectedVersion() {
    var guard = window.DocsConflictGuard;
    if (guard && typeof guard.state === "function") {
      try {
        var base = guard.state(docId() || "").baseVersion;
        if (base !== null && base !== undefined && isFinite(Number(base)) && Number(base) >= 0) {
          return Number(base);
        }
      } catch (error) { console.debug("[gb-docs] History version lookup failed:", error); }
    }
    var article = activeArticle();
    if (!article || !article.dataset) return null;
    var raw = article.dataset.serverVersion;
    if (raw === undefined || raw === null || String(raw).trim() === "") return null;
    var parsed = Number(raw);
    return isFinite(parsed) && parsed >= 0 ? parsed : null;
  }

  function showRestored(action) {
    var message = tr("activity-action-restore", "restored");
    if (typeof setSaveStatus === "function") {
      setSaveStatus(message, false);
    } else {
      var el = document.getElementById("saveStatus");
      if (el) el.textContent = message;
    }
    var status = document.getElementById("saveStatus");
    if (status && status.setAttribute) {
      status.removeAttribute("data-conflict");
      status.setAttribute("data-history-state", action || "restored");
    }
  }

  function showConflict() {
    var message = tr("docs-save-conflict", "Conflict — both versions kept; review the document");
    if (typeof setSaveConflictStatus === "function") {
      setSaveConflictStatus(message);
    } else if (typeof setSaveStatus === "function") {
      setSaveStatus(message, true);
    } else {
      var el = document.getElementById("saveStatus");
      if (el) el.textContent = message;
    }
    var status = document.getElementById("saveStatus");
    if (status && status.setAttribute) {
      status.setAttribute("data-conflict", "1");
      status.setAttribute("data-history-state", "conflict");
    }
  }

  function applyRestored(doc, action) {
    var article = activeArticle();
    if (!article || !doc || typeof doc.content !== "string") return false;
    article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(doc.content) : "";
    // The restored body is a local editor change, not a saved server revision:
    // keep the article's current serverVersion/base revision untouched so the
    // next autosave uses the existing optimistic concurrency base.
    if (article.dataset) {
      article.dataset.historyState = "restored";
      if (action) article.dataset.historyAction = action;
    }
    article.dispatchEvent(new Event("input", { bubbles: true }));
    showRestored(action);
    return true;
  }

  function requestHistory(id, action, version) {
    var payload = { id: id, action: action };
    var expected = expectedVersion();
    if (expected !== null) payload.expected_version = expected;
    if (version !== undefined && version !== null) payload.version = version;
    var options = {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(payload),
    };
    // #4282 — use the session-aware request helper so the CSRF header is sent;
    // raw fetch here made Ctrl+Z answer 403 under cookie-only sessions.
    if (typeof docsWriteRequest === "function") return docsWriteRequest("/api/docs/history", options);
    if (window.GBSession && typeof window.GBSession.fetch === "function") return window.GBSession.fetch("/api/docs/history", options);
    return window.fetch("/api/docs/history", options);
  }

  function localHistory(action) {
    if (action !== "undo" && action !== "redo") return;
    if (typeof gbFormat === "function") {
      try { gbFormat(action); } catch (error) { console.debug("[gb-docs] Local undo failed:", error); }
    }
  }

  function walk(action, version) {
    var id = docId();
    if (!id || busy) return;
    busy = true;
    requestHistory(id, action, version)
      .then(function (r) {
        if (r.status === 204) return null;
        if (!r.ok) {
          var failure = new Error("history HTTP " + r.status);
          failure.status = r.status;
          if (typeof r.json !== "function") throw failure;
          return r.json().catch(function () { return null; }).then(function (body) {
            failure.body = body;
            throw failure;
          });
        }
        return r.json();
      })
      .then(function (doc) {
        if (doc && applyRestored(doc, action)) return;
        localHistory(action);
      })
      .catch(function (err) {
        // A 409 means the server moved on since this history snapshot was
        // recorded. Report the conflict honestly instead of silently undoing
        // locally and letting the next save overwrite the other revision.
        if (err && err.status === 409) {
          showConflict();
          return;
        }
        console.debug("[gb-docs] Server history request failed:", err);
        // Never leave Ctrl+Z dead because history storage is unavailable or
        // the request was refused; fall back to the editor's own undo stack.
        localHistory(action);
      })
      .finally(function () { busy = false; });
  }

  function bind() {
    var article = document.querySelector("article[contenteditable]");
    if (!article || article.dataset.gbHistBound === "1") return;
    article.dataset.gbHistBound = "1";
    article.addEventListener("keydown", function (e) {
      var mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      var key = e.key.toLowerCase();
      if (key !== "z" && key !== "y") return;
      if (!docId()) return;
      e.preventDefault();
      walk(key === "y" || e.shiftKey ? "redo" : "undo");
    });
  }

  var mo = new MutationObserver(bind);
  mo.observe(document.body, { childList: true, subtree: true });
  window.GBDocsServerHistory = { undo: function(){walk("undo");}, redo: function(){walk("redo");} };
  window.GBDocsServerHistory.restore = function (version) { walk("restore", version); };
  window.GBDocsServerHistory.requestHistory = requestHistory;
})();
