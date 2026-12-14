"use strict";
/*
 * #3480 — Message Templates: edit variables with a live preview inside the
 * Campaigns Templates tab.
 * Run: node botui/ui/suite/tests/issue_3480_offline.js
 *
 * Offline only: the pure preview module runs in the shared tiny-DOM harness;
 * the editor wiring, page load order, CSS tokens and catalogs are source
 * checks. No server, browser, network or cargo is used.
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var VARIABLES = ["contact.name", "contact.email", "company", "date", "bot.name", "user.name"];

function readRepo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function previewApi() {
  var sandbox = makeSandbox(makeDocument());
  load("templates/templates-editor-preview.js", sandbox);
  return sandbox.context.GBTemplatesPreview;
}

function count(needle, haystack) {
  return String(haystack).split(needle).length - 1;
}

test("the preview module is pure and exposes the documented API", function () {
  var api = previewApi();
  assert(typeof api.render === "function", "render exported");
  assert(typeof api.tokens === "function", "tokens exported");
  assert(typeof api.sample === "function", "sample exported");
  assert(typeof api.escape === "function", "escape exported");
  assert(api.render("", VARIABLES).html === "", "empty body renders empty");
  assert(api.render("", VARIABLES).missing.length === 0, "empty body has no unresolved fields");
});

test("every offered variable resolves to its synthetic sample", function () {
  var api = previewApi();
  VARIABLES.forEach(function (name) {
    var out = api.render("Value: {{" + name + "}}", VARIABLES);
    assert(out.missing.length === 0, name + " resolves");
    assert(out.html.indexOf("tpl-missing") < 0, name + " is not marked unresolved");
    assert(out.html.indexOf("{{") < 0, name + " token was substituted");
  });
});

test("tokens may carry spaces without breaking substitution", function () {
  var api = previewApi();
  var out = api.render("Hello {{ company }}", VARIABLES);
  assert(out.html.indexOf("Acme Corp") >= 0, "spaced token resolved");
  assert(out.missing.length === 0, "spaced token is not unresolved");
});

test("an unknown token is marked once and counted once", function () {
  var api = previewApi();
  var out = api.render("{{contact.nam}} / {{contact.nam}}", VARIABLES);
  assert(out.missing.length === 1, "repeated unknown counted once");
  assert(out.missing[0] === "contact.nam", "unknown name reported");
  assert(out.html.indexOf('<mark class="tpl-missing" data-token="contact.nam">') >= 0,
    "unknown token keeps its braces in a marked span");
  assert(count('<mark class="tpl-missing"', out.html) === 2, "each occurrence is highlighted");
});

test("the available-variable catalog is an allowlist when supplied", function () {
  var api = previewApi();
  var gated = api.render("{{company}}", ["contact.name"]);
  assert(gated.missing[0] === "company", "token outside the catalog is unresolved");
  assert(gated.html.indexOf("Acme Corp") < 0, "sample is not used outside the catalog");
  var bare = api.render("{{company}}");
  assert(bare.missing.length === 0, "without a catalog a shared sample resolves");
  assert(bare.html.indexOf("Acme Corp") >= 0, "bare render still substitutes");
});

test("preview HTML escapes markup and keeps line breaks", function () {
  var api = previewApi();
  var out = api.render("<img src=x onerror=alert(1)>\n{{contact.name}}", VARIABLES);
  assert(out.html.indexOf("<img") < 0, "markup from the body is escaped");
  assert(out.html.indexOf("&lt;img") >= 0, "escaped markup stays visible");
  assert(out.html.indexOf("&lt;img src=x onerror=alert(1)&gt;<br>John Doe") === 0,
    "newlines become breaks and the variable resolves");
});

test("tokens() lists distinct names in source order", function () {
  var api = previewApi();
  assert(JSON.stringify(api.tokens("{{contact.name}} {{company}} {{contact.name}}")) ===
    JSON.stringify(["contact.name", "company"]), "distinct names in order");
  assert(api.tokens("no variables").length === 0, "plain text has no tokens");
  assert(api.tokens(null).length === 0, "null is safe");
});

test("Campaigns loads the live preview assets in dependency order", function () {
  var html = src("campaigns/campaigns.html");
  var css = html.indexOf("/suite/templates/templates-editor-live.css");
  var preview = html.indexOf("/suite/templates/templates-editor-preview.js");
  var full = html.indexOf("/suite/templates/templates-editor-fullpreview.js");
  var editor = html.indexOf("/suite/templates/templates-editor.js");
  assert(css >= 0, "live-preview stylesheet loaded");
  assert(preview >= 0, "preview module loaded");
  assert(full >= 0, "full preview module loaded");
  assert(editor >= 0, "editor loaded");
  assert(preview < editor, "preview module loads before the editor");
  assert(full < editor, "full preview module loads before the editor");
  assert(/id="campaigns-templates-host"/.test(html), "editor still mounts in the Templates tab host");
});

test("the editor inserts a variable at the caret of the focused field", function () {
  var js = src("templates/templates-editor.js");
  assert(js.indexOf("var insertTarget = null") >= 0, "insertion target tracked");
  assert(js.indexOf("var target = insertTarget || field(\"body\")") >= 0, "body is the default target");
  assert(js.indexOf("target.selectionStart") >= 0 && js.indexOf("target.selectionEnd") >= 0,
    "insertion honours the caret and selection");
  assert(js.indexOf("target.selectionStart = target.selectionEnd") >= 0, "caret moves after the token");
  assert(js.indexOf("input.addEventListener(\"focus\"") >= 0, "focus chooses the target field");
  assert(js.indexOf("[body, subject].forEach") >= 0, "body and subject both accept insertion");
});

test("drag and drop inserts into the field that received the drop", function () {
  var js = src("templates/templates-editor.js");
  assert(js.indexOf("function bindDrop(input)") >= 0, "drop binding is shared");
  assert(js.indexOf("bindDrop(input);") >= 0, "both inputs are bound");
  assert(js.indexOf("insertTarget = input;") >= 0, "the drop field becomes the target");
  assert(js.indexOf("getData(\"text/plain\")") >= 0, "drag payload read");
  assert(js.indexOf('.replace(/[{}]/g, "")') >= 0, "braces stripped from the dragged token");
});

test("typing in subject or body refreshes the live preview", function () {
  var js = src("templates/templates-editor.js");
  assert(js.indexOf("input.addEventListener(\"input\", renderLivePreview)") >= 0,
    "input events refresh the preview");
  assert(js.indexOf("api.render(field(\"body\").value, deps.variables)") >= 0,
    "body preview uses the catalog");
  assert(js.indexOf("api.render(field(\"subject\").value, deps.variables)") >= 0,
    "subject preview uses the catalog");
  assert(js.indexOf("subjectNode.hidden = !email") >= 0, "subject preview only shows for email");
  assert(js.indexOf("templates-unresolved") >= 0, "unresolved fields are announced");
  assert(js.indexOf("aria-live=\"polite\"") >= 0, "preview region is live");
});

test("the full preview resolves variables and repeats the unresolved list", function () {
  var js = src("templates/templates-editor-fullpreview.js");
  assert(js.indexOf('data-role="full-subject"') >= 0, "full preview shows the subject");
  assert(js.indexOf('data-role="full-unresolved"') >= 0, "full preview reports unresolved fields");
  assert(js.indexOf('modal.querySelector(".tpl-full-preview")') >= 0, "full body target");
  assert(js.indexOf("api.render(row.subject || \"\", variables)") >= 0, "subject uses the catalog");
  assert(js.indexOf("api.render(row.body || \"\", variables)") >= 0, "body uses the catalog");
  assert(src("templates/templates-editor.js").indexOf("fullPreview.open(row)") >= 0,
    "editor preview delegates to the module");
});

test("the live preview stays inside the design system", function () {
  var css = readRepo("botui/ui/suite/templates/templates-editor-live.css")
    .replace(/\/\*[\s\S]*?\*\//g, "");
  assert(!/#[0-9a-fA-F]{3,8}\b/.test(css), "no literal colours in the live-preview CSS");
  var tokens = readRepo("botui/ui/suite/identity/tokens.css");
  (css.match(/var\((--id-[a-z0-9-]+)/g) || []).forEach(function (usage) {
    var name = usage.slice(4);
    assert(tokens.indexOf(name + ":") >= 0, name + " is an identity token");
  });
});

test("templates editor files stay under the 450-line limit", function () {
  ["templates/templates-editor.js", "templates/templates-editor-preview.js",
    "templates/templates-editor-fullpreview.js",
    "templates/templates-editor-live.css"].forEach(function (rel) {
    var lines = src(rel).split(/\r?\n/).length;
    assert(lines <= 450, rel + " is " + lines + " lines");
  });
});

test("#3480 labels exist in every locale", function () {
  var keys = [
    "templates-live-preview",
    "templates-sample-values",
    "templates-insert-at-caret",
    "templates-unresolved",
    "templates-missing-count",
    "templates-dirty",
    "templates-revision",
    "templates-preview-empty",
  ];
  LOCALES.forEach(function (locale) {
    var text = readRepo("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    keys.forEach(function (key) {
      assert(new RegExp("^" + key + " =", "m").test(text), locale + " defines " + key);
    });
  });
});

h.finish();
