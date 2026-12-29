"use strict";
(function () {
  var busy = false;

  function docId() {
    var view = document.getElementById("doc-view");
    return view ? view.getAttribute("data-id") : null;
  }

  function applyRestored(doc) {
    var article = document.querySelector("#window-docs article[contenteditable], #docs-app article[contenteditable], article[contenteditable]");
    if (!article || !doc || typeof doc.content !== "string") return false;
    article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(doc.content) : "";
    article.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }

  function requestHistory(id, action) {
    var options = {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ id: id, action: action }),
    };
    // #4282 — use the session-aware request helper so the CSRF header is sent;
    // raw fetch here made Ctrl+Z answer 403 under cookie-only sessions.
    if (typeof docsWriteRequest === "function") return docsWriteRequest("/api/docs/history", options);
    if (window.GBSession && typeof window.GBSession.fetch === "function") return window.GBSession.fetch("/api/docs/history", options);
    return window.fetch("/api/docs/history", options);
  }

  function localHistory(action) {
    if (typeof gbFormat === "function") {
      try { gbFormat(action === "undo" ? "undo" : "redo"); } catch (error) { console.debug("[gb-docs] Local undo failed:", error); }
    }
  }

  function walk(action) {
    var id = docId();
    if (!id || busy) return;
    busy = true;
    requestHistory(id, action)
      .then(function (r) {
        if (r.status === 204) return null;
        if (!r.ok) {
          var failure = new Error("history HTTP " + r.status);
          failure.status = r.status;
          throw failure;
        }
        return r.json();
      })
      .then(function (doc) {
        if (doc && applyRestored(doc)) return;
        localHistory(action);
      })
      .catch(function (err) {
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
})();
