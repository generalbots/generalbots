"use strict";

function injectEditorStyles() {
  if (document.getElementById("docs-editor-styles")) return;
  var style = document.createElement("style");
  style.id = "docs-editor-styles";
  style.textContent = [
    "article.docs-doc-view{flex-shrink:0;background:var(--id-surface-solid);color:var(--id-ink);padding:96px;width:794px;margin:32px auto;border:1px solid var(--id-line);border-radius: var(--id-radius-sm);font-family:Georgia,serif;font-size: var(--id-text-base);line-height:1.7;min-height:1123px;outline:none;box-shadow:0 10px 30px color-mix(in srgb, var(--id-overlay) 25%, transparent);box-sizing:border-box;}",
    "article.docs-doc-view h1{font-size: var(--id-text-4xl);font-weight:700;margin:0.8em 0 0.4em;color:var(--id-ink);}",
    "article.docs-doc-view h2{font-size: var(--id-text-3xl);font-weight:600;margin:0.7em 0 0.35em;color:var(--id-ink);}",
    "article.docs-doc-view h3{font-size: var(--id-text-2xl);font-weight:600;margin:0.6em 0 0.3em;color:var(--id-text);}",
    "article.docs-doc-view p{margin:0.5em 0;}",
    "article.docs-doc-view blockquote{border-left:3px solid var(--id-accent);padding-left:16px;color:var(--id-text);font-style:italic;margin:0.8em 0;}",
    "article.docs-doc-view ul,article.docs-doc-view ol{margin:0.5em 0 0.5em 1.5em;}",
    "article.docs-doc-view li{margin:0.25em 0;}",
    "article.docs-doc-view a{color:var(--id-hl-function);text-decoration:underline;}",
    "article.docs-doc-view code{background:var(--id-fill);padding:2px 6px;border-radius:3px;font-family:'Courier New',monospace;font-size:0.9em;color:var(--id-accent-text);}",
    "article.docs-doc-view pre{background:var(--id-fill);padding:12px 16px;border-radius: var(--id-radius-sm);overflow-x:auto;color:var(--id-text);}",
    "article.docs-doc-view:focus{outline:2px solid var(--id-accent);outline-offset:-2px;}",
    "article.docs-doc-view .docs-page-break{break-after:page;page-break-after:always;display:block;height:0;border:0;border-top:1px dashed var(--id-line);margin:24px 0;}",
    "article.docs-doc-view .docs-page-setup{display:none;}",
    "article.docs-doc-view .docs-header-zone{min-height:32px;padding:6px 0;border-bottom:1px dotted var(--id-line);margin-bottom:18px;color:var(--id-muted);font-size: var(--id-text-xs);font-style:italic;}",
    "article.docs-doc-view .docs-footer-zone{min-height:32px;padding:6px 0;border-top:1px dotted var(--id-line);margin-top:18px;color:var(--id-muted);font-size: var(--id-text-xs);font-style:italic;}",
    "@media print{article.docs-doc-view{box-shadow:none;border:none;margin:0;}.docs-page-break{break-after:page;page-break-after:always;}}",
    ".docs-content{background:repeating-linear-gradient(to bottom,var(--id-paper) 0px,var(--id-paper) 32px,var(--id-paper) 32px,var(--id-paper) 48px);}",
    ".docs-toolbar{background:var(--id-surface-solid);border-bottom:1px solid var(--id-line);color:var(--id-ink);display:flex;flex-direction:column;padding:0;min-height:0;overflow:hidden;}",
    ".docs-toolbar-row{display:flex;align-items:center;gap:8px;padding:5px 10px;min-height:34px;width:100%;box-sizing:border-box;overflow-x:auto;scrollbar-width:thin;scrollbar-color:var(--id-scrollbar-thumb) transparent;position:relative;}",
    ".docs-toolbar-row::-webkit-scrollbar{height:4px;}.docs-toolbar-row::-webkit-scrollbar-thumb{background:var(--id-scrollbar-thumb);border-radius:2px;}",
    ".docs-toolbar-row-main{border-bottom:1px solid var(--id-line);}",
    ".docs-toolbar-row-format{background:var(--id-paper);flex-wrap:wrap;row-gap:2px;overflow-x:visible;}",
    ".docs-toolbar .toolbar-left{display:flex;align-items:center;gap:8px;flex:0 0 auto;min-width:0;}",
    ".docs-toolbar .toolbar-center{display:flex;align-items:center;gap:1px;flex:1 1 auto;min-width:0;flex-wrap:nowrap;overflow-x:auto;overflow-y:hidden;scrollbar-width:thin;scrollbar-color:var(--id-scrollbar-thumb) transparent;}",
    ".docs-toolbar .toolbar-center::-webkit-scrollbar{height:4px;}.docs-toolbar .toolbar-center::-webkit-scrollbar-thumb{background:var(--id-scrollbar-thumb);border-radius:2px;}",
    ".docs-toolbar .toolbar-format{display:flex;align-items:center;gap:1px;flex-wrap:wrap;row-gap:2px;}",
    ".docs-toolbar .toolbar-right{display:flex;align-items:center;gap:4px;margin-left:auto;flex:0 0 auto;}",
    ".docs-toolbar .btn-icon{padding:4px;}",
    ".docs-toolbar .btn-icon svg{width:14px;height:14px;}",
    ".docs-toolbar .toolbar-left .docs-title-input{max-width:220px;}",
    "#docs-app .docs-content{overflow:auto;min-height:0;}",
    "#docs-app article.docs-doc-view{margin:24px auto;}",
    ".docs-toolbar .toolbar-group{display:flex;align-items:center;gap:2px;}",
    ".docs-toolbar .toolbar-divider{width:1px;height:18px;background:var(--id-fill);margin:0 4px;flex:0 0 auto;}",
    ".docs-toolbar .btn-icon{color:var(--id-muted);background:transparent;border:1px solid transparent;border-radius: var(--id-radius-sm);padding:5px;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;}",
    ".docs-toolbar .btn-icon:hover{background:var(--id-fill);color:var(--id-ink);}",
    ".docs-toolbar .btn-icon[aria-pressed=\"true\"]{background:var(--id-accent-hover);color:var(--id-on-accent);border-color:var(--id-accent-hover);}",
    ".docs-toolbar .btn-fmt{min-width:26px;height:24px;font:600 13px/1 system-ui,sans-serif;}",
    ".docs-toolbar .docs-select{background:var(--id-paper);color:var(--id-ink);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);padding:3px 6px;font-size: var(--id-text-xs);height:26px;}",
    ".docs-toolbar .docs-select-size{width:82px;}",
    ".docs-toolbar-row-format .btn-icon{padding:1px;width:22px;min-width:22px;height:22px;}",
    ".docs-toolbar-row-format .btn-icon svg{width:13px;height:13px;}",
    ".docs-toolbar-row-format .toolbar-group{gap:0;}",
    ".docs-toolbar-row-format .toolbar-divider{height:16px;margin:0 2px;}",
    ".docs-toolbar-row-format .docs-color .gb-cp-trigger{height:22px;}",
    ".docs-toolbar .docs-color{display:inline-flex;align-items:center;} .docs-toolbar .docs-color .gb-cp-trigger{height:26px;padding:0 5px;border:1px solid transparent;border-radius: var(--id-radius-sm);color:var(--id-muted);font-size: var(--id-text-xs);gap:3px;}",
    ".docs-toolbar .docs-color .gb-cp-trigger:hover{background:var(--id-fill);color:var(--id-ink);}",
    ".docs-toolbar .docs-color .gb-cp-swatch{width:12px;height:12px;}",
    ".docs-title-input{background:transparent;border:1px solid transparent;color:var(--id-ink);font-size: var(--id-text-sm);font-weight:600;padding:4px 8px;border-radius: var(--id-radius-sm);min-width:120px;max-width:280px;}",
    ".docs-title-input:focus{border-color:var(--id-accent);outline:none;background:var(--id-paper);}",
    ".save-status{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:0 0 auto;max-width:320px;min-width:0;}",
    // #4127 — a conflict is one sentence the user must be able to read whole:
    // it wraps instead of ellipsizing, takes the full status-bar width and the
    // bar (and the receipt above it) keep their height so nothing is clipped.
    ".save-status[data-conflict],.save-status[data-failure]{white-space:normal;overflow:visible;text-overflow:clip;flex:1 1 100%;max-width:100%;overflow-wrap:anywhere;word-break:break-word;line-height:1.35;}",
    ".save-status[data-failure]{display:flex;flex-wrap:wrap;align-items:center;gap:6px;}",
    ".save-status-retry{background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);cursor:pointer;font-size:var(--id-text-xs);padding:3px 8px;max-width:100%;white-space:normal;text-align:left;overflow-wrap:anywhere;}",
    ".save-status-retry:hover{border-color:var(--id-accent);}",
    ".save-status-retry:focus-visible{outline:2px solid var(--id-accent);outline-offset:1px;}",
    ".docs-status-bar{background:var(--id-surface-solid);border-top:1px solid var(--id-line);color:var(--id-muted);flex:0 0 auto;flex-wrap:wrap;row-gap:4px;align-items:flex-start;}",
    ".docs-status-bar>span{flex-wrap:wrap;row-gap:4px;min-width:0;max-width:100%;}",
    "#docs-app .gb-office-save{flex:0 0 auto;}",
    ".docs-pages{display:flex;flex-direction:column;align-items:center;padding:24px 0;}",
    ".dc-file-row:hover{background:var(--id-fill);}",
    "#docs-app{--sentient-bg-secondary:var(--id-surface-solid);--sentient-bg-primary:var(--id-paper);--sentient-bg:var(--id-paper);--sentient-bg-elevated:var(--id-surface-solid);--sentient-text-primary:var(--id-ink);--sentient-text-secondary:var(--id-muted);--sentient-border:var(--id-line);background:var(--id-paper);color:var(--id-ink);}",
    "#docs-app .docs-toolbar{background:var(--id-surface-solid);border-bottom:1px solid var(--id-line);color:var(--id-ink);}",
    "#docs-app .docs-status-bar{background:var(--id-surface-solid);border-top:1px solid var(--id-line);color:var(--id-muted);}",
    "#docs-app .docs-sidebar{background:var(--id-paper);border-right:1px solid var(--id-line);color:var(--id-muted);}",
    "#docs-app .docs-title-input{color:var(--id-ink);}",
    ".toolbar-overflow-btn{position:sticky;right:0;margin-left:auto;flex:0 0 auto;display:none;align-items:center;justify-content:center;width:28px;min-width:28px;height:28px;border:1px solid var(--id-line);border-radius: var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-ink);cursor:pointer;box-shadow:-8px 0 8px -4px var(--id-overlay);z-index:5;}",
    ".toolbar-overflow-btn.visible{display:inline-flex;}",
    ".toolbar-overflow-btn:hover{background:var(--id-fill);color:var(--id-ink);}",
    ".toolbar-overflow-menu{position:fixed;z-index:var(--z-system);min-width:180px;max-width:min(320px,90vw);max-height:60vh;overflow:auto;padding:6px;border:1px solid var(--id-line);border-radius: var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-ink);box-shadow:0 8px 24px color-mix(in srgb, var(--id-overlay) 35%, transparent);display:flex;flex-direction:column;gap:4px;}",
    ".toolbar-overflow-menu[hidden]{display:none;}",
    ".toolbar-overflow-menu .tb-overflow-item{display:flex;align-items:center;gap:8px;width:100%;padding:6px 8px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:inherit;text-align:left;cursor:pointer;font:inherit;}",
    ".toolbar-overflow-menu .tb-overflow-item:hover,.toolbar-overflow-menu .tb-overflow-item:focus{background:var(--id-fill);outline:none;}",
    // #3898 — the margin field keeps a touch target and the alert wraps instead
    // of stretching the dialog when the page-aware reason mentions a number.
    "#pl-margins{min-block-size:44px;max-inline-size:100%;}",
    ".page-layout-error{overflow-wrap:anywhere;max-inline-size:100%;}",
    "@media screen{body{background:var(--id-paper);}}"
  ].join("");
  document.head.appendChild(style);
}

// #3897 — the page-settings model (read/apply/save contract and the
// size/orientation/margin validation) lives in 04_ui_a_page_settings.js,
// loaded just before this file.
function closePageLayoutDialog() {
  window.docsPageLayoutState = null;
  var host = document.getElementById("docs-modal-container");
  if (host) host.innerHTML = "";
}
window.closePageLayoutDialog = closePageLayoutDialog;

function docsPageLayoutOption(value, label, selected) {
  return "<option value=\"" + value + "\"" + (selected ? " selected" : "") + ">" + label + "</option>";
}

function openPageLayoutModal() {
  var host = document.getElementById("docs-modal-container");
  if (!host) return;
  var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (!article) return;
  var settings = readPageSettings(article);
  // #3898 — the field ceiling follows the paper: a margin that would consume
  // the shorter side is not offered, and Apply explains the real limit.
  var marginLimit = typeof docsPageMarginLimit === "function"
    ? docsPageMarginLimit(settings)
    : DOCS_PAGE_MARGIN_MAX;
  // The dialog belongs to this editor: Apply must not write into a document
  // that replaced it while the dialog was open.
  window.docsPageLayoutState = {
    article: article,
    docId: article.dataset ? String(article.dataset.docId || "") : "",
    settings: settings
  };
  var fieldStyle = "display:flex;flex-direction:column;gap:4px;font-size: var(--id-text-xs);";
  var controlStyle = "padding:4px;width:100%;box-sizing:border-box;";
  host.innerHTML = [
    "<div class=\"docs-modal\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"pl-title\" style=\"position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);padding:8px;box-sizing:border-box;\">",
    "<div style=\"background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:420px;max-width:90vw;max-height:90vh;overflow:auto;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;box-sizing:border-box;\">",
    "<h3 id=\"pl-title\" style=\"margin:0;font-size: var(--id-text-base);\">" + docsT("docs-layout-dialog-title", "Page layout") + "</h3>",
    "<label style=\"" + fieldStyle + "\">" + docsT("docs-layout-paper", "Paper size") + "<select id=\"pl-size\" style=\"" + controlStyle + "\" aria-describedby=\"pl-error\">" +
      docsPageLayoutOption("a4", docsT("docs-layout-paper-a4", "A4"), settings.size === "a4") +
      docsPageLayoutOption("letter", docsT("docs-layout-paper-letter", "Letter"), settings.size === "letter") +
      "</select></label>",
    "<label style=\"" + fieldStyle + "\">" + docsT("docs-layout-orientation", "Orientation") + "<select id=\"pl-orient\" style=\"" + controlStyle + "\" aria-describedby=\"pl-error\">" +
      docsPageLayoutOption("portrait", docsT("docs-layout-orientation-portrait", "Portrait"), settings.orientation === "portrait") +
      docsPageLayoutOption("landscape", docsT("docs-layout-orientation-landscape", "Landscape"), settings.orientation === "landscape") +
      "</select></label>",
    "<label style=\"" + fieldStyle + "\">" + docsT("docs-layout-margins", "Margins") +
      "<span style=\"display:flex;align-items:center;gap:6px;\"><input id=\"pl-margins\" type=\"number\" min=\"" + DOCS_PAGE_MARGIN_MIN + "\" max=\"" + marginLimit + "\" step=\"1\" inputmode=\"numeric\" value=\"" + settings.marginPx + "\" aria-describedby=\"pl-error\" style=\"" + controlStyle + "\"><span aria-hidden=\"true\">px</span></span></label>",
    "<div id=\"pl-error\" class=\"page-layout-error\" role=\"alert\" aria-live=\"assertive\" hidden style=\"font-size: var(--id-text-xs);color: var(--id-danger-text);\"></div>",
    "<div style=\"display:flex;gap:8px;justify-content:flex-end;\"><button type=\"button\" onclick=\"window.closePageLayoutDialog();\" style=\"padding:6px 12px;border-radius: var(--id-radius-sm);border:1px solid var(--id-line);background:var(--id-paper);color:var(--id-ink);cursor:pointer;\">" + docsT("docs-layout-close", "Close") + "</button><button type=\"button\" onclick=\"window.DocsEditor.applyPageLayout();\" style=\"padding:6px 12px;border-radius: var(--id-radius-sm);border:none;background:var(--id-accent);color:var(--id-on-accent);cursor:pointer;\">" + docsT("docs-layout-apply", "Apply") + "</button></div>",
    "</div></div>"
  ].join("");
  // The markup already marks the selected option; assigning the values too
  // keeps the controls authoritative for apply and for harnesses that do not
  // derive a select's value from its selected option.
  var sizeField = document.getElementById("pl-size");
  if (sizeField) sizeField.value = settings.size;
  var orientField = document.getElementById("pl-orient");
  if (orientField) orientField.value = settings.orientation;
  var marginField = document.getElementById("pl-margins");
  if (marginField) marginField.value = String(settings.marginPx);
}
function renderPageGuides(article, measuredHeight) {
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
  var zoom = parseFloat(article.style.zoom);
  if (!isFinite(zoom) || zoom <= 0) zoom = 1;
  var guideStep = pageH * zoom;
  // #3725 — the shared tick passes the single scrollHeight read it made after
  // the zoom was applied; direct callers still measure for themselves.
  var height = typeof measuredHeight === "number" && isFinite(measuredHeight)
    ? measuredHeight
    : article.scrollHeight;
  var pages = Math.max(1, Math.ceil((height || rect.height) / pageH));
  var width = Math.round(rect.width);
  var html = "";
  for (var i = 1; i < pages; i++) {
    var y = Math.round(top + i * guideStep);
    html += '<div class="docs-page-gap" style="position:absolute;left:' + Math.round(left) + 'px;width:' + width + 'px;top:' + y + 'px;height:0;border-top:2px dashed var(--id-line);box-shadow:0 6px 12px -8px color-mix(in srgb, var(--id-overlay) 45%, transparent);"></div>';
    html += '<span class="docs-page-num" style="position:absolute;left:' + Math.round(left + width / 2 - 34) + 'px;top:' + (y - 9) + 'px;font:11px/1.5 system-ui,sans-serif;letter-spacing:.06em;text-transform:uppercase;color:var(--id-text);background:var(--id-surface-solid);padding:0 8px;border-radius: var(--id-radius-sm);border:1px solid var(--id-line);box-shadow:0 1px 2px color-mix(in srgb, var(--id-overlay) 8%, transparent);">Page ' + (i + 1) + " of " + pages + "</span>";
  }
  guide.innerHTML = html;
}
window.renderPageGuides = renderPageGuides;

// #3725 — apply the page-width zoom without measuring height. The shared tick
// calls this first, then reads scrollHeight once and hands the same number to
// the page counter and to renderPageGuides.
function docsPrepareMeasurement(article) {
  if (!article) return;
  var host = article.parentElement;
  if (!host || !article.style) return;
  article.style.zoom = "1";
  var available = host.clientWidth - 48;
  var natural = article.offsetWidth;
  if (!natural || available <= 0) return;
  var scale = Math.min(1, available / natural);
  if (scale < 0.999) {
    article.style.zoom = String(Math.round(scale * 1000) / 1000);
  }
}
window.docsPrepareMeasurement = docsPrepareMeasurement;

function fitPageToWidth(article, measuredHeight) {
  if (!article) return;
  docsPrepareMeasurement(article);
  renderPageGuides(article, measuredHeight);
}
window.fitPageToWidth = fitPageToWidth;

// #3725 — the shared measurement tick (03_editor.js) owns the deferral and the
// single scrollHeight read, so page guides and the page counter measure once per
// burst, not once per keystroke. A direct call with no height still fits and
// measures itself.
window.docsMeasurePageLayout = function (article, measuredHeight) {
  if (!article) return;
  if (typeof measuredHeight === "number" && isFinite(measuredHeight)) {
    renderPageGuides(article, measuredHeight);
    return;
  }
  if (typeof fitPageToWidth === "function") fitPageToWidth(article);
  else if (typeof renderPageGuides === "function") renderPageGuides(article);
};

function watchPageGuides() {
  if (window.__docsPageGuideBound) return;
  window.__docsPageGuideBound = true;
  var timer = null;
  var schedule = function () {
    if (typeof scheduleDocsMeasure === "function") {
      scheduleDocsMeasure();
      return;
    }
    clearTimeout(timer);
    timer = setTimeout(function () {
      var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
      if (!article) return;
      if (typeof fitPageToWidth === "function") fitPageToWidth(article);
      else if (typeof renderPageGuides === "function") renderPageGuides(article);
    }, 150);
  };
  document.addEventListener("input", schedule, true);
  window.addEventListener("resize", schedule);
}

function docsAfterContentLoad(article) {
  if (!article) return;
  // #3897 — a body saved with a page setup restores it here, before the guides
  // are measured. The marker never stays in the editable content. The harnesses
  // that load this file alone simply keep the defaults.
  var storedSetup = typeof docsTakePageSetup === "function" ? docsTakePageSetup(article) : null;
  if (storedSetup) applyPageSettings(article, storedSetup);
  else if (!article.dataset.pageH) article.dataset.pageH = "1123";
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
  var virtual = window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.Editor;
  if (virtual && virtual.afterLoad) {
    virtual.afterLoad(article);
    if (typeof updatePageCount === "function") updatePageCount();
  }
  // #4828 — derived TOC anchors are assigned after the virtual model is built
  // from the stored body, so opening the document changes no saved block.
  if (typeof docsAssignHeadingIds === "function") docsAssignHeadingIds(article);
}
window.docsAfterContentLoad = docsAfterContentLoad;

function docsPageLayoutFields() {
  var size = document.getElementById("pl-size");
  var orientation = document.getElementById("pl-orient");
  var margins = document.getElementById("pl-margins");
  return {
    size: docsNormalizePageSize(size ? size.value : ""),
    orientation: docsNormalizePageOrientation(orientation ? orientation.value : ""),
    marginPx: docsNormalizePageMargin(margins ? margins.value : "")
  };
}
function docsShowPageLayoutError(text, fieldId) {
  var el = document.getElementById("pl-error");
  if (el) {
    el.textContent = text;
    el.hidden = false;
  }
  // #3898 — the message is linked to the field that caused it, so the reason
  // is announced with the control instead of only at the end of the dialog.
  ["pl-size", "pl-orient", "pl-margins"].forEach(function (id) {
    var field = document.getElementById(id);
    if (field && typeof field.setAttribute === "function") {
      field.setAttribute("aria-invalid", id === fieldId ? "true" : "false");
    }
  });
}
function docsSamePageSettings(a, b) {
  return !!a && !!b &&
    a.size === b.size &&
    a.orientation === b.orientation &&
    a.marginPx === b.marginPx;
}

function applyPageLayout() {
  var state = window.docsPageLayoutState;
  var article = state ? state.article : null;
  var fields = docsPageLayoutFields();
  if (!fields.size) {
    docsShowPageLayoutError(docsT("docs-layout-invalid-size", "Choose A4 or Letter paper."), "pl-size");
    return;
  }
  if (!fields.orientation) {
    docsShowPageLayoutError(docsT("docs-layout-invalid-orientation", "Choose portrait or landscape orientation."), "pl-orient");
    return;
  }
  if (fields.marginPx === null) {
    docsShowPageLayoutError(docsT(
      "docs-layout-invalid-margin",
      "Margins must be a whole number of pixels between 0 and 500.",
    ), "pl-margins");
    return;
  }
  // #3898 — zero stays zero (it is a value, not a missing one), but a margin
  // that reaches half of the shorter side is refused before any style changes.
  var marginLimit = docsPageMarginLimit(fields);
  if (fields.marginPx > marginLimit) {
    docsShowPageLayoutError(docsT(
      "docs-layout-margin-too-wide",
      "Margins must leave room for the text: at most " + marginLimit + " px on this page.",
      { max: String(marginLimit) },
    ), "pl-margins");
    return;
  }
  // A document switch or a remount while the dialog was open must not write
  // these values into another article.
  if (!article || article.isConnected === false ||
      (state.docId && article.dataset && article.dataset.docId &&
       String(article.dataset.docId) !== state.docId)) {
    closePageLayoutDialog();
    return;
  }
  // Unchanged Apply is not an edit: close and leave the document exactly as the
  // user found it.
  if (docsSamePageSettings(state.settings, fields)) {
    closePageLayoutDialog();
    return;
  }
  applyPageSettings(article, fields);
  closePageLayoutDialog();
  if (typeof scheduleSave === "function") {
    var body = typeof docsPageLayoutContent === "function"
      ? docsPageLayoutContent(article, article.innerHTML)
      : article.innerHTML;
    scheduleSave(article.dataset ? article.dataset.docId : "", body);
  }
}
window.applyPageLayout = applyPageLayout;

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
  var remaining = pageH - (caretOffsetInArticle(article, range) % pageH);
  br.style.cssText =
    "display:block;height:" + Math.max(32, Math.round(remaining)) + "px;" +
    "border-top:1px dashed var(--id-line);margin:0 0 8px;";
  var next = document.createElement("p");
  next.innerHTML = "<br>";
  var breakHtml = '<div class="docs-page-break" contenteditable="false" style="' +
    br.getAttribute("style") + '"></div><p><br></p>';
  var insert = function () {
    if (range) {
      range.collapse(false);
      sel.removeAllRanges();
      sel.addRange(range);
    }
    // insertHTML is a single native editing transaction. In a virtualized
    // document, record the same edit in the virtual editor's transaction stack.
    if (typeof document.execCommand === "function" &&
        document.execCommand("insertHTML", false, breakHtml)) return true;
    // Older engines may reject insertHTML; retain a local fallback.
    if (range) {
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
    return true;
  };
  var virtual = article.__docsVirtualCtrl;
  if (virtual && typeof virtual.formatTransaction === "function") virtual.formatTransaction(insert);
  else insert();
  scheduleSave(article.dataset.docId, article.innerHTML);
  updatePageCount();
  if (typeof docsAfterContentLoad === "function") docsAfterContentLoad(article);
}
window.insertPageBreak = insertPageBreak;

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

