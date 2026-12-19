"use strict";
(function () {
  var busy = false;

  function docId() {
    var view = document.getElementById("doc-view");
    return view ? view.getAttribute("data-id") : null;
  }

  function applyRestored(doc) {
    var article = document.querySelector("article[contenteditable]");
    if (!article || !doc || typeof doc.content !== "string") return false;
    article.innerHTML = typeof docsSanitizeHtml === "function" ? docsSanitizeHtml(doc.content) : "";
    article.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }

  function walk(action) {
    var id = docId();
    if (!id || busy) return;
    busy = true;
    fetch("/api/docs/history", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ id: id, action: action }),
    })
      .then(function (r) {
        if (r.status === 204) return null;
        if (!r.ok) throw new Error("history HTTP " + r.status);
        return r.json();
      })
      .then(function (doc) {
        if (doc && applyRestored(doc)) return;
        gbFormat(action === "undo" ? "undo" : "redo");
      })
      .catch(function (err) {
        console.debug("[gb-docs] Server history request failed:", err);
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
