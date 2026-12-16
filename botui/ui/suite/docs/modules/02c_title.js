"use strict";

// #4122 — a document has one saved title. The toolbar input is the editing
// field, the article heading and the file-list row are the same name painted in
// two places, and Share must name the document that is actually stored. A
// confirmed save updates every surface from that one value, so no surface keeps
// the title the document had when it was first mounted.
function docsCurrentTitle() {
  var view = document.getElementById("doc-view");
  var saved = view && view.dataset ? view.dataset.title : "";
  if (saved && String(saved).trim()) return String(saved).trim();
  var input = document.getElementById("docTitle");
  var typed = input && typeof input.value === "string" ? input.value : "";
  return typed.trim() || "Document";
}

function docsApplyDocumentTitle(title, docId) {
  var name = String(title === null || title === undefined ? "" : title).trim();
  if (!name) return;
  var view = document.getElementById("doc-view");
  var viewId = view && view.dataset ? String(view.dataset.id || "") : "";
  // A save that finishes after the user switched documents must never repaint
  // the new document with the old document's title.
  if (docId && viewId && viewId !== String(docId)) return;
  var input = document.getElementById("docTitle");
  if (input) input.value = name;
  if (view && view.dataset) view.dataset.title = name;
  var heading = view && typeof view.querySelector === "function"
    ? view.querySelector(".dc-view-header h2")
    : null;
  if (heading) heading.textContent = name;
  var article = document.getElementById("doc-content");
  if (article && article.dataset) article.dataset.title = name;
  var rows = typeof document.querySelectorAll === "function"
    ? document.querySelectorAll("button[data-doc-id]")
    : [];
  for (var i = 0; i < rows.length; i += 1) {
    var row = rows[i];
    if (row && row.dataset && String(row.dataset.docId) === String(docId || viewId)) {
      row.textContent = name;
    }
  }
}
