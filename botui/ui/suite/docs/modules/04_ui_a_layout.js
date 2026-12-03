"use strict";
/* docs UI — styles, page break, header/footer modal */

function injectEditorStyles() {
  if (document.getElementById("docs-editor-styles")) return;
  var style = document.createElement("style");
  style.id = "docs-editor-styles";
  style.textContent = [
    // UAT DOC-01 — the article is a flex item of `.docs-content` (a fixed-height
    // column scroller). With the default `flex-shrink:1` the browser clamped it
    // to `min-height` (1056px = one A4 page) instead of its content height, so
    // everything after page 1 was painted outside the white page: dark text
    // (#1e293b) on the dark app background (#0f172a), i.e. invisible. The page
    // must grow with its content and let the scroller scroll.
    "article.docs-doc-view{flex-shrink:0;background:var(--id-surface-solid);color:var(--palette-1e293b);padding:96px;width:816px;margin:32px auto;border:1px solid var(--palette-e2e8f0);border-radius: var(--id-radius-sm);font-family:Georgia,serif;font-size: var(--id-text-base);line-height:1.7;min-height:1056px;outline:none;box-shadow:0 10px 30px color-mix(in srgb, var(--palette-000000) 25%, transparent);box-sizing:border-box;}",
    "article.docs-doc-view h1{font-size: var(--id-text-4xl);font-weight:700;margin:0.8em 0 0.4em;color:var(--palette-0f172a);}",
    "article.docs-doc-view h2{font-size: var(--id-text-3xl);font-weight:600;margin:0.7em 0 0.35em;color:var(--palette-0f172a);}",
    "article.docs-doc-view h3{font-size: var(--id-text-2xl);font-weight:600;margin:0.6em 0 0.3em;color:#334155;}",
    "article.docs-doc-view p{margin:0.5em 0;}",
    "article.docs-doc-view blockquote{border-left:3px solid var(--palette-3b82f6);padding-left:16px;color:#475569;font-style:italic;margin:0.8em 0;}",
    "article.docs-doc-view ul,article.docs-doc-view ol{margin:0.5em 0 0.5em 1.5em;}",
    "article.docs-doc-view li{margin:0.25em 0;}",
    "article.docs-doc-view a{color:var(--id-hl-function);text-decoration:underline;}",
    "article.docs-doc-view code{background:var(--palette-f1f5f9);padding:2px 6px;border-radius:3px;font-family:'Courier New',monospace;font-size:0.9em;color:var(--id-accent-text);}",
    "article.docs-doc-view pre{background:var(--palette-f1f5f9);padding:12px 16px;border-radius: var(--id-radius-sm);overflow-x:auto;color:#334155;}",
    "article.docs-doc-view:focus{outline:2px solid var(--palette-3b82f6);outline-offset:-2px;}",
    "article.docs-doc-view .docs-page-break{break-after:page;page-break-after:always;display:block;height:0;border:0;border-top:1px dashed var(--palette-cbd5e1);margin:24px 0;}",
    "article.docs-doc-view .docs-header-zone{min-height:32px;padding:6px 0;border-bottom:1px dotted var(--palette-e2e8f0);margin-bottom:18px;color:var(--palette-64748b);font-size: var(--id-text-xs);font-style:italic;}",
    "article.docs-doc-view .docs-footer-zone{min-height:32px;padding:6px 0;border-top:1px dotted var(--palette-e2e8f0);margin-top:18px;color:var(--palette-64748b);font-size: var(--id-text-xs);font-style:italic;}",
    "@media print{article.docs-doc-view{box-shadow:none;border:none;margin:0;}.docs-page-break{break-after:page;page-break-after:always;}}",
    ".docs-content{background:repeating-linear-gradient(to bottom,var(--palette-0f172a) 0px,var(--palette-0f172a) 32px,var(--palette-0b1220) 32px,var(--palette-0b1220) 48px);}",
    // Appearance pass: the header and status bar used the light default while
    // the app body is dark, so Docs looked like two apps stacked together, and
    // the save status was a flex item that wrapped one word per line.
    // #2184 — classic two-row, document-oriented toolbar (title/menus on the
    // first row, character and paragraph formatting on the second), the layout
    // people know from 90s word processors.
    ".docs-toolbar{background:#111827;border-bottom:1px solid var(--palette-1f2937);color:var(--id-gray-200);display:flex;flex-direction:column;padding:0;min-height:0;overflow:hidden;}",
    ".docs-toolbar-row{display:flex;align-items:center;gap:8px;padding:5px 10px;min-height:34px;width:100%;box-sizing:border-box;overflow-x:auto;scrollbar-width:thin;scrollbar-color:#475569 transparent;position:relative;}",
    ".docs-toolbar-row::-webkit-scrollbar{height:4px;}.docs-toolbar-row::-webkit-scrollbar-thumb{background:#475569;border-radius:2px;}",
    ".docs-toolbar-row-main{border-bottom:1px solid var(--palette-1f2937);}",
    ".docs-toolbar-row-format{background:var(--palette-0f172a);flex-wrap:wrap;row-gap:2px;overflow-x:visible;}",
    ".docs-toolbar .toolbar-left{display:flex;align-items:center;gap:8px;flex:0 0 auto;min-width:0;}",
    ".docs-toolbar .toolbar-center{display:flex;align-items:center;gap:1px;flex:1 1 auto;min-width:0;flex-wrap:nowrap;overflow-x:auto;overflow-y:hidden;scrollbar-width:thin;scrollbar-color:#475569 transparent;}",
    ".docs-toolbar .toolbar-center::-webkit-scrollbar{height:4px;}.docs-toolbar .toolbar-center::-webkit-scrollbar-thumb{background:#475569;border-radius:2px;}",
    ".docs-toolbar .toolbar-format{display:flex;align-items:center;gap:1px;flex-wrap:wrap;row-gap:2px;}",
    ".docs-toolbar .toolbar-right{display:flex;align-items:center;gap:4px;margin-left:auto;flex:0 0 auto;}",
    ".docs-toolbar .btn-icon{padding:4px;}",
    ".docs-toolbar .btn-icon svg{width:14px;height:14px;}",
    ".docs-toolbar .toolbar-left .docs-title-input{max-width:220px;}",
    "#docs-app .docs-content{overflow:auto;}",
    "#docs-app article.docs-doc-view{margin:24px auto;}",
    ".docs-toolbar .toolbar-group{display:flex;align-items:center;gap:2px;}",
    ".docs-toolbar .toolbar-divider{width:1px;height:18px;background:var(--palette-1f2937);margin:0 4px;flex:0 0 auto;}",
    ".docs-toolbar .btn-icon{color:var(--palette-cbd5e1);background:transparent;border:1px solid transparent;border-radius: var(--id-radius-sm);padding:5px;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;}",
    ".docs-toolbar .btn-icon:hover{background:var(--palette-1f2937);color:var(--palette-f8fafc);}",
    ".docs-toolbar .btn-icon[aria-pressed=\"true\"]{background:var(--palette-1d4ed8);color:var(--id-surface-solid);border-color:var(--palette-1d4ed8);}",
    ".docs-toolbar .btn-fmt{min-width:26px;height:24px;font:600 13px/1 system-ui,sans-serif;}",
    ".docs-toolbar .docs-select{background:var(--palette-0f172a);color:var(--id-gray-200);border:1px solid #334155;border-radius: var(--id-radius-sm);padding:3px 6px;font-size: var(--id-text-xs);height:26px;}",
    ".docs-toolbar .docs-select-size{width:82px;}",
    // The formatting row packs every character/paragraph control, so its
    // buttons are one step tighter than the command row (#2184).
    ".docs-toolbar-row-format .btn-icon{padding:1px;width:22px;min-width:22px;height:22px;}",
    ".docs-toolbar-row-format .btn-icon svg{width:13px;height:13px;}",
    ".docs-toolbar-row-format .toolbar-group{gap:0;}",
    ".docs-toolbar-row-format .toolbar-divider{height:16px;margin:0 2px;}",
    ".docs-toolbar-row-format .docs-color .gb-cp-trigger{height:22px;}",
    ".docs-toolbar .docs-color{display:inline-flex;align-items:center;} .docs-toolbar .docs-color .gb-cp-trigger{height:26px;padding:0 5px;border:1px solid transparent;border-radius: var(--id-radius-sm);color:var(--palette-cbd5e1);font-size: var(--id-text-xs);gap:3px;}",
    ".docs-toolbar .docs-color .gb-cp-trigger:hover{background:var(--palette-1f2937);color:var(--palette-f8fafc);}",
    ".docs-toolbar .docs-color .gb-cp-swatch{width:12px;height:12px;}",
    ".docs-title-input{background:transparent;border:1px solid transparent;color:var(--palette-f8fafc);font-size: var(--id-text-sm);font-weight:600;padding:4px 8px;border-radius: var(--id-radius-sm);min-width:120px;max-width:280px;}",
    ".docs-title-input:focus{border-color:var(--palette-3b82f6);outline:none;background:var(--palette-0f172a);}",
    ".save-status{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:0 0 auto;max-width:320px;}",
    ".docs-status-bar{background:#111827;border-top:1px solid var(--palette-1f2937);color:var(--palette-94a3b8);}",
    ".docs-pages{display:flex;flex-direction:column;align-items:center;padding:24px 0;}",
    ".dc-file-row:hover{background:var(--palette-1f2937);}",
    // The suite theme exposes light surface tokens, and a later rule painted the
    // header from --sentient-bg-secondary (rgb(252,251,248)) on top of the dark
    // app body. Re-pin the tokens inside the app so every part agrees.
    "#docs-app{--sentient-bg-secondary:#111827;--sentient-bg-primary:var(--palette-0f172a);--sentient-bg:var(--palette-0f172a);--sentient-bg-elevated:var(--palette-1e293b);--sentient-text-primary:var(--id-gray-200);--sentient-text-secondary:var(--palette-94a3b8);--sentient-border:var(--palette-1f2937);background:var(--palette-0f172a);color:var(--id-gray-200);}",
    "#docs-app .docs-toolbar{background:#111827;border-bottom:1px solid var(--palette-1f2937);color:var(--id-gray-200);}",
    "#docs-app .docs-status-bar{background:#111827;border-top:1px solid var(--palette-1f2937);color:var(--palette-94a3b8);}",
    "#docs-app .docs-sidebar{background:var(--palette-0b1220);border-right:1px solid var(--palette-1f2937);color:var(--palette-cbd5e1);}",
    "#docs-app .docs-title-input{color:var(--palette-f8fafc);}",
    ".toolbar-overflow-btn{position:sticky;right:0;margin-left:auto;flex:0 0 auto;display:none;align-items:center;justify-content:center;width:28px;min-width:28px;height:28px;border:1px solid #334155;border-radius: var(--id-radius-sm);background:var(--palette-1e293b);color:var(--palette-e2e8f0);cursor:pointer;box-shadow:-8px 0 8px -4px var(--palette-1e293b);z-index:5;}",
    ".toolbar-overflow-btn.visible{display:inline-flex;}",
    ".toolbar-overflow-btn:hover{background:#334155;color:var(--palette-f8fafc);}",
    ".toolbar-overflow-menu{position:fixed;z-index:var(--z-system);min-width:180px;max-width:min(320px,90vw);max-height:60vh;overflow:auto;padding:6px;border:1px solid #334155;border-radius: var(--id-radius-sm);background:var(--palette-1e293b);color:var(--palette-e2e8f0);box-shadow:0 8px 24px color-mix(in srgb, var(--palette-000000) 35%, transparent);display:flex;flex-direction:column;gap:4px;}",
    ".toolbar-overflow-menu[hidden]{display:none;}",
    ".toolbar-overflow-menu .tb-overflow-item{display:flex;align-items:center;gap:8px;width:100%;padding:6px 8px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:inherit;text-align:left;cursor:pointer;font:inherit;}",
    ".toolbar-overflow-menu .tb-overflow-item:hover,.toolbar-overflow-menu .tb-overflow-item:focus{background:#334155;outline:none;}",
    "@media screen{body{background:var(--palette-0f172a);}}"
  ].join("");
  document.head.appendChild(style);
}

function openPageLayoutModal() {
  var host = document.getElementById("docs-modal-container");
  if (!host) return;
  host.innerHTML = [
    "<div class=\"docs-modal\" style=\"position:fixed;inset:0;background:color-mix(in srgb, var(--palette-0f172a) 85%, transparent);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);\">",
    "<div style=\"background:var(--palette-1e293b);border:1px solid #334155;border-radius: var(--id-radius-control);width:420px;max-width:90vw;padding:20px;color:var(--palette-f8fafc);display:flex;flex-direction:column;gap:14px;\">",
    "<h3 style=\"margin:0;font-size: var(--id-text-base);\">Page layout</h3>",
    "<label style=\"font-size: var(--id-text-xs);\">Paper size<select id=\"pl-size\" style=\"margin-left:8px;padding:4px;\"><option value=\"a4\">A4</option><option value=\"letter\">Letter</option></select></label>",
    "<label style=\"font-size: var(--id-text-xs);\">Orientation<select id=\"pl-orient\" style=\"margin-left:8px;padding:4px;\"><option value=\"portrait\">Portrait</option><option value=\"landscape\">Landscape</option></select></label>",
    "<label style=\"font-size: var(--id-text-xs);\">Margins<input id=\"pl-margins\" type=\"number\" value=\"96\" style=\"margin-left:8px;padding:4px;width:70px;\"> px</label>",
    "<div style=\"display:flex;gap:8px;justify-content:flex-end;\"><button onclick=\"document.getElementById('docs-modal-container').innerHTML='';\" style=\"padding:6px 12px;border-radius: var(--id-radius-sm);border:1px solid #334155;background:var(--palette-0f172a);color:var(--palette-f8fafc);cursor:pointer;\">Close</button><button onclick=\"window.DocsEditor.applyPageLayout();\" style=\"padding:6px 12px;border-radius: var(--id-radius-sm);border:none;background:var(--palette-3b82f6);color:var(--id-surface-solid);cursor:pointer;\">Apply</button></div>",
    "</div></div>"
  ].join("");
}
/* Visible page separation: a continuous white sheet gives no clue where a
 * printed page ends, so dashed guides plus a page number are drawn at every
 * page height while the document grows (#2159). */
function renderPageGuides(article) {
  if (!article) return;
  var host = article.parentElement;
  if (!host) return;
  var pageH = parseInt(article.dataset.pageH || "1123", 10);
  if (!pageH || pageH < 200) pageH = 1123;
  if (getComputedStyle(host).position === "static") host.style.position = "relative";
  var guide = host.querySelector(".docs-page-guide");
  if (!guide) {
    guide = document.createElement("div");
    guide.className = "docs-page-guide";
    guide.contentEditable = "false";
    guide.setAttribute("aria-hidden", "true");
    guide.style.cssText = "position:absolute;inset:0;pointer-events:none;z-index:2;";
    host.appendChild(guide);
  }
  var hostRect = host.getBoundingClientRect();
  var rect = article.getBoundingClientRect();
  var left = rect.left - hostRect.left + (host.scrollLeft || 0);
  var top = rect.top - hostRect.top + (host.scrollTop || 0);
  // #2031 — fitPageToWidth() zooms the article (e.g. 0.85). getBoundingClientRect
  // is in host (visual) pixels, but pageH/scrollHeight are in unscaled layout
  // pixels. Spacing guides by raw pageH makes them drift further on every page
  // (observed ~840px by page 6). Scale the step into host coordinates.
  var zoom = parseFloat(article.style.zoom);
  if (!isFinite(zoom) || zoom <= 0) zoom = 1;
  var guideStep = pageH * zoom;
  var pages = Math.max(1, Math.ceil((article.scrollHeight || rect.height) / pageH));
  var width = Math.round(rect.width);
  var html = "";
  for (var i = 1; i < pages; i++) {
    var y = Math.round(top + i * guideStep);
    // A dashed rule alone was easy to miss on a dark shell; the band plus the
    // zebra gap makes the boundary read as a real page edge (#2184).
    html += '<div class="docs-page-gap" style="position:absolute;left:' + Math.round(left) + 'px;width:' + width + 'px;top:' + y + 'px;height:0;border-top:2px dashed var(--palette-94a3b8);box-shadow:0 6px 12px -8px color-mix(in srgb, var(--palette-0f172a) 45%, transparent);"></div>';
    html += '<span class="docs-page-num" style="position:absolute;left:' + Math.round(left + width / 2 - 34) + 'px;top:' + (y - 9) + 'px;font:11px/1.5 system-ui,sans-serif;letter-spacing:.06em;text-transform:uppercase;color:#475569;background:var(--palette-f8fafc);padding:0 8px;border-radius: var(--id-radius-sm);border:1px solid var(--palette-cbd5e1);box-shadow:0 1px 2px color-mix(in srgb, var(--palette-0f172a) 8%, transparent);">Page ' + (i + 1) + " of " + pages + "</span>";
  }
  guide.innerHTML = html;
}
window.renderPageGuides = renderPageGuides;

/* The page keeps its real A4 width, so a narrow window used to clip it and the
 * reader had to scroll sideways. Scale the whole page down (never up) until it
 * fits the content area, the way a word processor's "fit to width" does. */
function fitPageToWidth(article) {
  if (!article) return;
  var host = article.parentElement;
  if (!host) return;
  article.style.zoom = "1";
  var available = host.clientWidth - 48;
  var natural = article.offsetWidth;
  if (!natural || available <= 0) return;
  var scale = Math.min(1, available / natural);
  if (scale < 0.999) {
    article.style.zoom = String(Math.round(scale * 1000) / 1000);
  }
  renderPageGuides(article);
}
window.fitPageToWidth = fitPageToWidth;

function watchPageGuides() {
  if (window.__docsPageGuideBound) return;
  window.__docsPageGuideBound = true;
  var timer = null;
  var schedule = function () {
    clearTimeout(timer);
    timer = setTimeout(function () {
      var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
      if (article) {
        fitPageToWidth(article);
        renderPageGuides(article);
      }
    }, 150);
  };
  document.addEventListener("input", schedule, true);
  window.addEventListener("resize", schedule);
}

/* #2184 — content loaded programmatically (VM file, Drive file, ui-hint fill)
   never fires `input`, so the page separators were never drawn: an opened
   .docx looked like a single endless sheet. Re-fit the sheet and repaint the
   guides after every load, and again when its lazy images finish loading
   (their height changes the page count). */
function docsAfterContentLoad(article) {
  if (!article) return;
  // #2252 — every heading needs a stable id before the TOC (and the PDF
  // export destinations) can point at it.
  if (typeof docsAssignHeadingIds === "function") docsAssignHeadingIds(article);
  if (!article.dataset.pageH) article.dataset.pageH = "1123";
  var refresh = function () {
    if (typeof fitPageToWidth === "function") fitPageToWidth(article);
    if (typeof renderPageGuides === "function") renderPageGuides(article);
    if (typeof updatePageCount === "function") updatePageCount();
  };
  refresh();
  var images = article.querySelectorAll("img");
  for (var i = 0; i < images.length; i++) {
    if (images[i].complete) continue;
    images[i].addEventListener("load", refresh);
    images[i].addEventListener("error", refresh);
  }
  setTimeout(refresh, 400);
}
window.docsAfterContentLoad = docsAfterContentLoad;

function applyPageLayout() {
  var size = document.getElementById("pl-size");
  var orient = document.getElementById("pl-orient");
  var margins = document.getElementById("pl-margins");
  var article = getActiveArticle();
  if (!article) return;
  // A4 is 210x297mm = 794x1123 px at 96dpi; Letter is 8.5x11in = 816x1056 px.
  // Both used to resolve to 816x1056, so "A4" drew a Letter page.
  var w = 794, h = 1123;
  if (size && size.value === "letter") { w = 816; h = 1056; }
  if (orient && orient.value === "landscape") { var t = w; w = h; h = t; }
  var m = margins ? parseInt(margins.value, 10) || 96 : 96;
  article.style.width = w + "px";
  article.style.minHeight = h + "px";
  article.style.padding = m + "px";
  // Inline styles survive the innerHTML save, so size/orientation/margins are
  // persisted with the document; the page height drives the visible guides.
  article.dataset.pageH = String(h);
  renderPageGuides(article);
  var host = document.getElementById("docs-modal-container");
  if (host) host.innerHTML = "";
  scheduleSave(article.dataset.docId, article.innerHTML);
}
window.applyPageLayout = applyPageLayout;
/* Caret position measured from the top of the article. Both rects are
   viewport-relative, so the difference is unaffected by the scroll pane or
   the window position. */
function caretOffsetInArticle(article, range) {
  if (!range) return article.scrollHeight;
  try {
    var caret = range.getBoundingClientRect();
    var box = article.getBoundingClientRect();
    var offset = caret.top - box.top;
    if (caret.height === 0 && caret.top === 0) return article.scrollHeight;
    return offset > 0 ? offset : 0;
  } catch (e) {
    return article.scrollHeight;
  }
}

function insertPageBreak() {
  var article = getActiveArticle();
  if (!article) return;
  article.focus();
  var pageH = parseInt(article.dataset.pageH, 10) || 1123;
  var sel = window.getSelection();
  var range = sel && sel.rangeCount > 0 ? sel.getRangeAt(0) : null;
  var br = document.createElement("div");
  br.className = "docs-page-break";
  br.contentEditable = "false";
  // Inline styles survive the innerHTML save, and the spacer height pushes the
  // following content onto the next page guide instead of leaving an invisible
  // zero-height div (the button appeared to do nothing). #2184
  var remaining = pageH - (caretOffsetInArticle(article, range) % pageH);
  br.style.cssText =
    "display:block;height:" + Math.max(32, Math.round(remaining)) + "px;" +
    "border-top:1px dashed var(--palette-94a3b8);margin:0 0 8px;";
  // Typing after a break needs an editable line: a non-editable spacer alone
  // leaves the caret with nowhere to go.
  var next = document.createElement("p");
  next.innerHTML = "<br>";
  if (range) {
    range.collapse(false);
    range.insertNode(next);
    next.parentNode.insertBefore(br, next);
    var after = document.createRange();
    after.setStart(next, 0);
    after.collapse(true);
    sel.removeAllRanges();
    sel.addRange(after);
  } else {
    article.appendChild(br);
    article.appendChild(next);
  }
  scheduleSave(article.dataset.docId, article.innerHTML);
  updatePageCount();
  if (typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
}
window.insertPageBreak = insertPageBreak;

/* #2184 — Ctrl+Enter (Cmd+Enter on macOS) starts a new page at the caret.
   Scoped to the Docs window so the chat composer keeps its own Enter keys. */
function bindPageBreakShortcut(host) {
  var scope = host || document;
  if (scope.__gbPageBreakBound) return;
  scope.__gbPageBreakBound = true;
  scope.addEventListener(
    "keydown",
    function (e) {
      if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter") return;
      var target = e.target || {};
      var inDocs = target.isContentEditable === true ||
        (target.closest && target.closest("#docs-content, .docs-app"));
      if (!inDocs) return;
      e.preventDefault();
      e.stopPropagation();
      insertPageBreak();
    },
    true,
  );
}
window.bindPageBreakShortcut = bindPageBreakShortcut;

/* #2184 — classic two-row toolbar. Every button in the formatting row carries
   `data-cmd` and drives the editor through execCommand, so the controls act on
   the document exactly like a 90s word processor's toolbar. */
