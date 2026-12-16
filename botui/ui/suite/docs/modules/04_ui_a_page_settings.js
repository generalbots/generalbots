"use strict";

// #3897 — the page settings belong to the document, not to the dialog. The
// dialog used to be built from the A4/portrait/96 literals, so reopening it and
// pressing Apply manufactured a different setup and wrote it over the one the
// document already had. One model now reads the settings from the article
// (dataset first, then the page geometry), applies them to the article and
// carries them through save/load as a hidden marker.
var DOCS_PAGE_SIZES = { a4: { w: 794, h: 1123 }, letter: { w: 816, h: 1056 } };
var DOCS_PAGE_DEFAULT = { size: "a4", orientation: "portrait", marginPx: 96 };
var DOCS_PAGE_MARGIN_MIN = 0;
// Stored/file-format ceiling. The page-aware ceiling is docsPageMarginLimit():
// a margin twice as wide as the shorter side leaves no room for the text.
var DOCS_PAGE_MARGIN_MAX = 500;
var DOCS_PAGE_SETUP_CLASS = "docs-page-setup";

function docsNormalizePageSize(value) {
  var size = String(value == null ? "" : value).trim().toLowerCase();
  return Object.prototype.hasOwnProperty.call(DOCS_PAGE_SIZES, size) ? size : "";
}
function docsNormalizePageOrientation(value) {
  var orientation = String(value == null ? "" : value).trim().toLowerCase();
  return orientation === "portrait" || orientation === "landscape" ? orientation : "";
}
// Returns the margin in px or null when the value is not a whole number inside
// the accepted range. Apply refuses null instead of silently substituting 96.
function docsNormalizePageMargin(value) {
  var raw = String(value == null ? "" : value).trim();
  if (!/^\d{1,4}$/.test(raw)) return null;
  var marginPx = parseInt(raw, 10);
  if (!isFinite(marginPx) || marginPx < DOCS_PAGE_MARGIN_MIN || marginPx > DOCS_PAGE_MARGIN_MAX) return null;
  return marginPx;
}
function docsPagePx(value) {
  var match = /^\s*(\d+(?:\.\d+)?)px\s*$/i.exec(String(value == null ? "" : value));
  return match ? Math.round(parseFloat(match[1])) : null;
}
// A frame is ambiguous by width alone (A4 landscape and Letter portrait both are
// 1056 wide), so size and orientation are matched together.
function docsPageFromFrame(width, height) {
  var names = ["a4", "letter"];
  for (var i = 0; i < names.length; i++) {
    var frame = DOCS_PAGE_SIZES[names[i]];
    if (width === frame.w && height === frame.h) return { size: names[i], orientation: "portrait" };
    if (width === frame.h && height === frame.w) return { size: names[i], orientation: "landscape" };
  }
  return null;
}
// The four page heights are unique, so the legacy dataset.pageH alone still
// identifies the setup of a document saved before this contract existed.
function docsPageFromHeight(height) {
  if (height === 1123) return { size: "a4", orientation: "portrait" };
  if (height === 1056) return { size: "letter", orientation: "portrait" };
  if (height === 794) return { size: "a4", orientation: "landscape" };
  if (height === 816) return { size: "letter", orientation: "landscape" };
  return null;
}
function docsPageMarginFromPadding(padding) {
  var parts = String(padding == null ? "" : padding).trim().split(/\s+/);
  if (!parts.length || parts.length > 4) return null;
  var first = docsNormalizePageMargin(String(parts[0]).replace(/px$/i, ""));
  if (first === null) return null;
  for (var i = 1; i < parts.length; i++) {
    if (docsNormalizePageMargin(String(parts[i]).replace(/px$/i, "")) !== first) return null;
  }
  return first;
}
function readPageSettings(article) {
  var settings = {
    size: DOCS_PAGE_DEFAULT.size,
    orientation: DOCS_PAGE_DEFAULT.orientation,
    marginPx: DOCS_PAGE_DEFAULT.marginPx
  };
  if (!article) return settings;
  var data = article.dataset || {};
  var style = article.style || {};
  var size = docsNormalizePageSize(data.pageSize);
  var orientation = docsNormalizePageOrientation(data.pageOrient);
  if (!size || !orientation) {
    var frame = docsPageFromHeight(docsPagePx(data.pageH)) ||
      docsPageFromFrame(docsPagePx(style.width), docsPagePx(style.minHeight));
    if (frame) {
      if (!size) size = frame.size;
      if (!orientation) orientation = frame.orientation;
    }
  }
  if (size) settings.size = size;
  if (orientation) settings.orientation = orientation;
  var marginPx = docsNormalizePageMargin(data.pageMarginPx);
  if (marginPx === null) marginPx = docsPageMarginFromPadding(style.padding);
  if (marginPx !== null) settings.marginPx = marginPx;
  return settings;
}
function docsPageFrame(settings) {
  var size = DOCS_PAGE_SIZES[settings.size] || DOCS_PAGE_SIZES[DOCS_PAGE_DEFAULT.size];
  var width = size.w;
  var height = size.h;
  if (settings.orientation === "landscape") {
    width = size.h;
    height = size.w;
  }
  return { width: width, height: height };
}
// #3898 — the widest margin that still leaves a text area. Twice the margin
// must stay below the shorter side, so 2*m == min(w,h) is already refused.
function docsPageMarginLimit(settings) {
  var frame = docsPageFrame(settings);
  return Math.min(DOCS_PAGE_MARGIN_MAX, Math.floor((Math.min(frame.width, frame.height) - 1) / 2));
}
window.docsPageMarginLimit = docsPageMarginLimit;
// Applies a validated setup to the article only: no save, no dialog. The
// settings are kept in the dataset so a reopened dialog reads them back, and
// the hidden marker stays in the body so every save path carries it.
function applyPageSettings(article, settings) {
  if (!article || !settings) return;
  var frame = docsPageFrame(settings);
  if (article.style) {
    article.style.width = frame.width + "px";
    article.style.minHeight = frame.height + "px";
    article.style.padding = settings.marginPx + "px";
  }
  if (article.dataset) {
    article.dataset.pageSize = settings.size;
    article.dataset.pageOrient = settings.orientation;
    article.dataset.pageMarginPx = String(settings.marginPx);
    article.dataset.pageH = String(frame.height);
  }
  docsSyncPageSetupMarker(article, settings);
  if (typeof renderPageGuides === "function") renderPageGuides(article);
  if (typeof updatePageCount === "function") updatePageCount();
}
window.applyPageSettings = applyPageSettings;

function docsPageSetupMarkup(settings) {
  return "<div class=\"" + DOCS_PAGE_SETUP_CLASS + "\" contenteditable=\"false\" aria-hidden=\"true\"" +
    " data-page-size=\"" + settings.size + "\"" +
    " data-page-orient=\"" + settings.orientation + "\"" +
    " data-page-margin=\"" + settings.marginPx + "\"" +
    " style=\"display:none\"></div>";
}
function docsRemovePageSetupMarkers(article) {
  if (!article || typeof article.querySelectorAll !== "function") return;
  var found = article.querySelectorAll("." + DOCS_PAGE_SETUP_CLASS);
  for (var i = 0; i < found.length; i++) {
    if (found[i].parentNode) found[i].parentNode.removeChild(found[i]);
  }
}
function docsSyncPageSetupMarker(article, settings) {
  if (!article || !settings) return;
  docsRemovePageSetupMarkers(article);
  var doc = article.ownerDocument;
  if (!doc || typeof doc.createElement !== "function" || !article.insertBefore) return;
  var node = doc.createElement("div");
  node.className = DOCS_PAGE_SETUP_CLASS;
  node.setAttribute("contenteditable", "false");
  node.setAttribute("aria-hidden", "true");
  node.setAttribute("data-page-size", settings.size);
  node.setAttribute("data-page-orient", settings.orientation);
  node.setAttribute("data-page-margin", String(settings.marginPx));
  if (node.style) node.style.display = "none";
  article.insertBefore(node, article.firstChild || null);
}
function docsPageSettingsFromMarker(node) {
  if (!node || typeof node.getAttribute !== "function") return null;
  var size = docsNormalizePageSize(node.getAttribute("data-page-size"));
  var orientation = docsNormalizePageOrientation(node.getAttribute("data-page-orient"));
  var marginPx = docsNormalizePageMargin(node.getAttribute("data-page-margin"));
  if (!size || !orientation || marginPx === null) return null;
  return { size: size, orientation: orientation, marginPx: marginPx };
}
// Reads the setup carried by a loaded body and drops the marker; the caller
// re-applies it (which restores one normalized marker in the body).
function docsTakePageSetup(article) {
  if (!article || typeof article.querySelectorAll !== "function") return null;
  var found = article.querySelectorAll("." + DOCS_PAGE_SETUP_CLASS);
  var settings = null;
  for (var i = 0; i < found.length; i++) {
    var node = found[i];
    var parsed = docsPageSettingsFromMarker(node);
    if (parsed && !settings) settings = parsed;
    if (node.parentNode) node.parentNode.removeChild(node);
  }
  return settings;
}
// Save contract: every serialization carries exactly one marker holding the
// article's current setup, so a reload restores it instead of the defaults.
function docsPageLayoutContent(article, html) {
  var body = String(html == null ? "" : html).replace(
    /<div[^>]*\bclass=["'][^"']*\bdocs-page-setup\b[^"']*["'][^>]*>\s*<\/div>/gi,
    ""
  );
  return docsPageSetupMarkup(readPageSettings(article)) + body;
}
window.docsPageLayoutContent = docsPageLayoutContent;
