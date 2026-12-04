"use strict";

var h = require("./00_harness");

function contains(relPath, needle, msg) {
  var src = h.readRepo(relPath);
  h.assert(src.indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + "> in " + relPath);
}

var PPTX_EXPORT = "botserver/crates/botslides/src/pptx/export.rs";
var PPTX_TABLE = "botserver/crates/botslides/src/pptx/table.rs";
var PPTX_CHART = "botserver/crates/botslides/src/pptx/chart.rs";
var DOCS_TRANSLATE = "botui/ui/suite/docs/modules/17_translate.js";
var DOCS_NAV = "botui/ui/suite/docs/modules/20_nav_pane.js";
var LOCALES = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var I18N_KEY = "docs-nav-no-results";
var I18N_FILE = "docs-nav.ftl";

h.staticTest("PPTX export writes native table/chart XML, not a flattened image [pptx:tables] [pptx:charts]", function () {
  contains(PPTX_EXPORT, "table::table_shape_xml(element, id)", "native table writer dispatch");
  contains(PPTX_EXPORT, "chart::chart_frame_xml(element, id, charts)", "native chart writer dispatch");
  contains(PPTX_TABLE, "<a:tbl>", "native a:tbl table body");
  contains(PPTX_TABLE, "<p:graphicFrame>", "table graphicFrame wrapper");
  contains(PPTX_CHART, "<c:chartSpace", "native chart part");
  contains(PPTX_CHART, "<c:ser>", "cached chart series");
  contains(PPTX_EXPORT, "ppt/charts/", "chart part written into the package");
});

h.staticTest("Docs translate surfaces LLM failure instead of faking success", function () {
  contains(DOCS_TRANSLATE, 'j.result === "unavailable" || j.error', "backend failure detected");
  contains(DOCS_TRANSLATE, 'j.result === "success"', "only genuine success accepted");
  contains(DOCS_TRANSLATE, "setSaveStatus(\"Translation unavailable\", true)", "failure surfaced in status");
  var src = h.readRepo(DOCS_TRANSLATE);
  var failure = src.indexOf("setSaveStatus(\"Translation unavailable\", true)");
  var success = src.indexOf("setSaveStatus(\"Translated to \" + lang, false)");
  h.assert(failure !== -1 && success !== -1 && failure < success,
    "failure status must be set before any success status");
});

h.staticTest("Docs nav renders real search snippets and click-to-navigation", function () {
  contains(DOCS_NAV, "function renderResults(section)", "search results renderer");
  contains(DOCS_NAV, "blockText.slice(0, 120)", "context snippet from matched block text");
  contains(DOCS_NAV, "data-nav-match", "match-index row attribute");
  contains(DOCS_NAV, "searchMatches = []", "stale matches cleared on render");
  contains(DOCS_NAV, 'event.target.closest("[data-nav-jump]")', "jump-row click target");
  contains(DOCS_NAV, "NS.jumpTo(resolveJump(jump))", "jump handler invoked");
  contains(DOCS_NAV, "searchMatches[matchIndex]", "match index resolved to a target node");
});

h.staticTest("i18n: representative docs-nav key exists in all 8 locale catalogs", function () {
  contains(DOCS_NAV, '"' + I18N_KEY + '"', "key used by shipped JS");
  LOCALES.forEach(function (loc) {
    contains("botlib/locales/" + loc + "/" + I18N_FILE, I18N_KEY + " =", loc + " catalog");
  });
});

h.staticTest("No CDN links in the changed suite JS modules", function () {
  var forbidden = [/\bhttps?:\/\//i, /\b(?:cdn|unpkg|jsdelivr|cdnjs)\b/i];
  [DOCS_TRANSLATE, DOCS_NAV].forEach(function (relPath) {
    var src = h.readRepo(relPath);
    forbidden.forEach(function (re) {
      h.assert(!re.test(src), relPath + " must not reference an external CDN :: " + re);
    });
  });
});
