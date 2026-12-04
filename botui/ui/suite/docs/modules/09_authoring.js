"use strict";
/* docs authoring module — tables & images (split from 09_authoring, #1145).
 * References/citations/equations live in 10_references.js.
 */
"use strict";
/* docs authoring module — tables, images, citations (references).
 *
 * The docs editor is a single contenteditable <article>. This module adds the
 * three authoring primitives a professional document needs that the base
 * editor lacks:
 *
 *   insertTable(rows, cols)  — an editable table at the caret
 *   insertImage(url, alt)    — an <img> at the caret
 *   addReference(...)        — append a bibliography entry (persists in the
 *                              document itself, so it round-trips with save)
 *   insertCitation(index)    — a [n] marker that links to the reference
 *
 * Equations are intentionally out of scope here: they need a math renderer
 * (KaTeX/MathJax) which is not vendored, and the project forbids CDN assets.
 *
 * Public API (window.DocsAuthoring):
 *   insertTable, openTableModal, insertImage, openImageModal,
 *   addReference, insertCitation, openReferences, closeReferences
 */
(function (window) {
  var CSS_ID = "gb-docs-authoring-css";
  var panel = null;

  function article() {
    return document.querySelector("article[contenteditable]");
  }
  function save() {
    var a = article();
    if (!a) return;
    if (typeof scheduleSave === "function") scheduleSave(a.dataset.docId, a.innerHTML);
    if (typeof updatePageCount === "function") updatePageCount();
  }
  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "article.docs-doc-view table.docs-table{border-collapse:collapse;margin:0.8em 0;width:100%;}",
      "article.docs-doc-view table.docs-table td,article.docs-doc-view table.docs-table th{",
      "border:1px solid var(--id-line);padding:6px 10px;min-width:60px;font-size: var(--id-text-sm);vertical-align:top;}",
      "article.docs-doc-view table.docs-table th{background:var(--id-fill);font-weight:600;}",
      "article.docs-doc-view img.docs-image{max-width:100%;height:auto;border-radius: var(--id-radius-sm);margin:0.5em 0;}",
      "article.docs-doc-view sup.docs-citation{cursor:pointer;color:var(--id-hl-function);font-weight:600;",
      "padding:0 2px;white-space:nowrap;}",
      "article.docs-doc-view .docs-references{margin-top:2em;border-top:1px solid var(--id-line);padding-top:1em;",
      "font-size: var(--id-text-xs);color:var(--id-text);}",
      "article.docs-doc-view .docs-references h4{margin:0 0 0.5em;color:var(--id-ink);font-size: var(--id-text-sm);}",
      "article.docs-doc-view .docs-references ol{margin:0 0 0 1.5em;padding:0;}",
      "article.docs-doc-view .docs-references li{margin:0.3em 0;}",
      "article.docs-doc-view .docs-equation{display:inline-flex;align-items:center;padding:2px 6px;",
      "margin:0 2px;background:var(--id-surface-solid);border-radius: var(--id-radius-sm);font-family:'Cambria Math',Georgia,serif;",
      "font-size:1.05em;color:var(--id-ink);}",
      "article.docs-doc-view .eq-frac{display:inline-flex;flex-direction:column;align-items:center;",
      "vertical-align:middle;margin:0 2px;}",
      "article.docs-doc-view .eq-frac-top{border-bottom:1px solid var(--id-line);padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-frac-bot{padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-sup{font-size:0.7em;vertical-align:super;}",
      "article.docs-doc-view .eq-sub{font-size:0.7em;vertical-align:sub;}",
      "article.docs-doc-view .eq-sqrt{display:inline-flex;align-items:center;margin:0 2px;}",
      "article.docs-doc-view .eq-sqrt-rad{border-top:1px solid var(--id-line);padding:0 2px;}",
      "#gb-refs-panel{position:fixed;top:0;right:0;bottom:0;width:380px;max-width:94vw;",
      "background:var(--id-paper);border-left:1px solid var(--id-line);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:-8px 0 24px color-mix(in srgb, var(--id-overlay) 40%, transparent);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;}",
      "#gb-refs-panel.gref-open{transform:translateX(0);}",
      "#gb-refs-panel .gref-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-line);background:var(--id-surface-solid);}",
      "#gb-refs-panel .gref-title{flex:1;color:var(--id-ink);font-size: var(--id-text-sm);font-weight:600;}",
      "#gb-refs-panel .gref-close{background:none;border:none;color:var(--id-muted);font-size: var(--id-text-2xl);",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-refs-panel .gref-close:hover{color:var(--id-ink);}",
      "#gb-refs-panel .gref-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:10px;}",
      "#gb-refs-panel .gref-empty{color:var(--id-muted);font-size: var(--id-text-xs);text-align:center;padding:24px 8px;}",
      "#gb-refs-panel .gref-item{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);padding:10px 12px;}",
      "#gb-refs-panel .gref-item-top{display:flex;align-items:center;gap:8px;margin-bottom:4px;}",
      "#gb-refs-panel .gref-num{background:var(--id-accent);color:var(--id-on-accent);font-size: var(--id-text-xs);font-weight:600;",
      "min-width:20px;height:20px;border-radius: var(--id-radius-pill);display:inline-flex;align-items:center;",
      "justify-content:center;padding:0 4px;}",
      "#gb-refs-panel .gref-cite{margin-left:auto;background:var(--id-paper);border:1px solid var(--id-line);",
      "color:var(--id-accent-text);border-radius: var(--id-radius-sm);padding:3px 10px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-cite:hover{background:var(--id-fill);}",
      "#gb-refs-panel .gref-meta{color:var(--id-muted);font-size: var(--id-text-xs);line-height:1.5;}",
      "#gb-refs-panel .gref-form{display:flex;flex-direction:column;gap:8px;padding:12px 14px;",
      "border-top:1px solid var(--id-line);}",
      "#gb-refs-panel .gref-form input{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);",
      "color:var(--id-ink);padding:8px 10px;font-size: var(--id-text-xs);}",
      "#gb-refs-panel .gref-form button{background:var(--id-accent);border:none;color:var(--id-on-accent);border-radius: var(--id-radius-sm);",
      "padding:8px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-form button:hover{background:var(--id-hl-function);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  /* Insert a DOM node at the caret, then place the caret after it. */
  function insertNodeAtCaret(node) {
    var a = article();
    if (!a) return false;
    a.focus();
    var sel = window.getSelection();
    if (sel && sel.rangeCount > 0) {
      var range = sel.getRangeAt(0);
      range.collapse(false);
      range.insertNode(node);
      range.setStartAfter(node);
      range.collapse(true);
      sel.removeAllRanges();
      sel.addRange(range);
    } else {
      a.appendChild(node);
    }
    save();
    return true;
  }

  /* ---- Tables ---- */
  function buildTable(rows, cols) {
    var table = document.createElement("table");
    table.className = "docs-table";
    table.contentEditable = "false";
    table.dataset.docsTable = "1";
    var thead = document.createElement("thead");
    var htr = document.createElement("tr");
    for (var c = 0; c < cols; c++) {
      var th = document.createElement("th");
      th.contentEditable = "true";
      th.textContent = docsT("docs-table-header-numbered", "Header { $number }", { number: c + 1 });
      htr.appendChild(th);
    }
    thead.appendChild(htr);
    table.appendChild(thead);
    var tbody = document.createElement("tbody");
    for (var r = 0; r < rows; r++) {
      var tr = document.createElement("tr");
      for (var c2 = 0; c2 < cols; c2++) {
        var td = document.createElement("td");
        td.contentEditable = "true";
        td.innerHTML = "&nbsp;";
        tr.appendChild(td);
      }
      tbody.appendChild(tr);
    }
    table.appendChild(tbody);
    return table;
  }

  function insertTable(rows, cols) {
    rows = Math.max(1, Math.min(12, rows || 3));
    cols = Math.max(1, Math.min(8, cols || 3));
    insertNodeAtCaret(buildTable(rows, cols));
  }

  function openTableModal() {
    var host = document.getElementById("docs-modal-container");
    if (!host) return;
    host.innerHTML = [
      '<div class="docs-modal" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
      '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:420px;max-width:90vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;">',
      '<h3 style="margin:0;font-size: var(--id-text-base);">Insert table</h3>',
      '<div style="display:flex;gap:14px;">',
      '<label style="flex:1;font-size: var(--id-text-xs);color:var(--id-muted);">Rows<input id="tbl-rows" type="number" min="1" max="12" value="3" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<label style="flex:1;font-size: var(--id-text-xs);color:var(--id-muted);">Columns<input id="tbl-cols" type="number" min="1" max="8" value="3" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '</div>',
      '<div style="display:flex;gap:8px;justify-content:flex-end;">',
      '<button type="button" id="tbl-cancel" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">Cancel</button>',
      '<button type="button" id="tbl-apply" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">Insert</button>',
      '</div></div></div>'
    ].join("");
    document.getElementById("tbl-cancel").onclick = function () { host.innerHTML = ""; };
    document.getElementById("tbl-apply").onclick = function () {
      var r = parseInt(document.getElementById("tbl-rows").value, 10) || 3;
      var c = parseInt(document.getElementById("tbl-cols").value, 10) || 3;
      host.innerHTML = "";
      insertTable(r, c);
    };
  }

  /* ---- Images ---- */
  function insertImage(url, alt) {
    if (!url) return;
    var img = document.createElement("img");
    img.className = "docs-image";
    img.src = url;
    img.alt = alt || "";
    img.contentEditable = "false";
    insertNodeAtCaret(img);
  }

  function openImageModal() {
    var host = document.getElementById("docs-modal-container");
    if (!host) return;
    host.innerHTML = [
      '<div class="docs-modal" style="position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);">',
      '<div style="background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:460px;max-width:90vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;">',
      '<h3 style="margin:0;font-size: var(--id-text-base);">Insert image</h3>',
      '<label style="font-size: var(--id-text-xs);color:var(--id-muted);">Image URL<input id="img-url" type="text" placeholder="https://…" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<label style="font-size: var(--id-text-xs);color:var(--id-muted);">Alt text<input id="img-alt" type="text" placeholder="Describe the image" style="width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;"/></label>',
      '<div style="display:flex;gap:8px;justify-content:flex-end;">',
      '<button type="button" id="img-cancel" style="background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;">Cancel</button>',
      '<button type="button" id="img-apply" style="background:var(--id-accent);color:var(--id-on-accent);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;">Insert</button>',
      '</div></div></div>'
    ].join("");
    document.getElementById("img-cancel").onclick = function () { host.innerHTML = ""; };
    document.getElementById("img-apply").onclick = function () {
      var url = document.getElementById("img-url").value.trim();
      var alt = document.getElementById("img-alt").value.trim();
      host.innerHTML = "";
      insertImage(url, alt);
    };
  }

  /* ---- Citations / references ---- */

  ensureCss();
  function insertLink() {
    var a = article();
    if (!a) return;
    a.focus();
    var url = (window.GBModal||{prompt:prompt}).prompt("Endereço do link (URL):", "https://");
    if (!url || url === "https://") return;
    var selection = window.getSelection ? String(window.getSelection()) : "";
    if (selection.trim()) {
      gbFormat("createLink", url);
    } else {
      gbFormat("insertHTML", '<a href="' + esc(url) + '">' + esc(url) + "</a>");
    }
    save();
  }

  window.DocsAuthoringCore = { ensureCss: ensureCss, insertNodeAtCaret: insertNodeAtCaret, insertTable: insertTable, openTableModal: openTableModal, insertImage: insertImage, openImageModal: openImageModal, insertLink: insertLink };
})(window);
