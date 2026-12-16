"use strict";
/*
 * #4159 — universal field wizard / shared LLM transform bus.
 * Run: node botui/ui/suite/tests/issue_4159_offline.js
 *
 * Offline only: source checks and the shared tiny-DOM harness. No server,
 * browser, network or cargo is used; every fetch is an in-process spy.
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
var MODULES = ["js/gb-ai-field-tools.js", "js/gb-ai-transform-catalog.js", "js/gb-ai-transform.js",
  "js/gb-ai-provenance.js", "js/gb-field-edit.js", "js/gb-field-ghost.js", "js/gb-field-wizard.js", "js/gb-field-adapters.js"];

function readRepo(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }

function store() {
  var data = {};
  return {
    data: data,
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}

function boot() {
  var sandbox = makeSandbox(makeDocument());
  sandbox.context.localStorage = store();
  MODULES.forEach(function (file) { load(file, sandbox); });
  return sandbox;
}

function el(doc, tag, attrs, value) {
  var node = doc.createElement(tag);
  Object.keys(attrs || {}).forEach(function (name) { node.setAttribute(name, attrs[name]); });
  if (value != null) node.value = value;
  node.tagName = String(tag).toUpperCase();
  return node;
}

function response(body) {
  return { ok: true, json: function () { return Promise.resolve(body); } };
}

test("the bus exposes one action catalog and the shared API", function () {
  var s = boot();
  var ai = s.context.GB.ai;
  assert(ai && typeof ai.transform === "function", "GB.ai.transform");
  assert(ai.ACTIONS.length === 14, "14 actions in the catalog");
  assert(ai.ACTIONS.slice(0, 3).map(function (a) { return a.id; }).join(",") === "fix,improve,shorten", "stable default order");
  assert(typeof s.context.GBAiTools.parseSlash === "function", "shared tools loaded");
  assert(typeof s.context.GB.fieldWizard.open === "function", "wizard adapter loaded");
});

test("semantics are inferred from metadata, never from content", function () {
  var s = boot();
  var doc = s.context.document;
  function sem(attrs) { return s.context.GB.ai.semanticsOf(el(doc, "input", attrs)); }
  assert(sem({ type: "email" }) === "email", "type=email");
  assert(sem({ name: "person-name" }) === "person-name", "name hint");
  assert(sem({ name: "cpf" }) === "identifier", "tax id is identifier");
  assert(sem({ type: "password" }) === "secret", "password is secret");
  assert(sem({ "data-gb-field": "markdown" }) === "markdown", "declarative tag wins");
  var textarea = el(doc, "textarea", {});
  textarea.value = "some prose";
  assert(s.context.GB.ai.semanticsOf(textarea) === "prose", "textarea defaults to prose");
  assert(sem({ value: "someone@example.com" }) === "unknown", "value is not inspected");
});

test("semantics filter actions and never expose secret/identifier fields", function () {
  var s = boot();
  var ai = s.context.GB.ai;
  assert(ai.allowedActions("email").map(function (a) { return a.id; }).join(",") === "fix,fix-casing", "email: fix only");
  assert(ai.allowedActions("currency").map(function (a) { return a.id; }).join(",") === "format", "currency: format only");
  assert(ai.allowedActions("date").map(function (a) { return a.id; }).join(",") === "format", "date: format only");
  assert(ai.allowedActions("secret").length === 0, "secret: nothing");
  assert(ai.allowedActions("identifier").length === 0, "identifier: nothing");
  assert(ai.allowedActions("unknown").map(function (a) { return a.id; }).join(",") === "fix,fix-casing", "conservative fallback");
  assert(ai.allowedActions("prose").length === 13, "prose: full set");
});

test("chat composer, password, OTP and opt-outs are hard exclusions", function () {
  var s = boot();
  var doc = s.context.document;
  var chat = el(doc, "div", { class: "gb-composer-inner" });
  var chatInput = el(doc, "textarea", {});
  chat.appendChild(chatInput);
  assert(!s.context.GB.ai.actionsFor(chatInput).length, "chat composer has no actions");
  assert(!s.context.GB.fieldWizard.isEligible(chatInput), "wizard skips chat");
  assert(!s.context.GB.ai.actionsFor(el(doc, "input", { type: "password" })).length, "password skipped");
  assert(!s.context.GB.ai.actionsFor(el(doc, "input", { autocomplete: "one-time-code" })).length, "OTP skipped");
  assert(!s.context.GB.ai.actionsFor(el(doc, "input", { "data-gb-ai": "off" })).length, "data-gb-ai=off skipped");
  assert(!s.context.GB.ai.actionsFor(el(doc, "input", { "data-gb-secret": "1" })).length, "secret skipped");
  assert(!s.context.GB.ai.actionsFor(el(doc, "input", { type: "file" })).length, "file picker skipped");
});

test("scope resolution, counts and slash commands", function () {
  var s = boot();
  var tools = s.context.GBAiTools;
  var sc = tools.scope("abcdef", 1, 4);
  assert(sc.kind === "selection" && sc.text === "bcd", "selection text");
  assert(sc.counts.selection === 3 && sc.counts.field === 6, "both character counts");
  assert(tools.scope("abcdef", 2, 2).kind === "field", "collapsed selection means whole field");
  function parse(text, start) { return tools.parseSlash(text, { selectionStart: start || 0 }); }
  assert(parse("/fix").action === "fix", "/fix");
  assert(parse("/tone:formal").action === "formal", "/tone:formal");
  assert(parse("/tone:casual").action === "casual", "/tone:casual");
  assert(parse("/to:pt-BR").params.target === "pt-BR", "/to:pt-BR");
  assert(parse("/custom make it short").params.instruction === "make it short", "/custom instruction");
  assert(parse("/table").action === "table", "/table");
  assert(parse("/fix", 3) === null, "slash only at the selection start");
  ["/usr/bin", "/12/05", "/10/m", "/unknown", "/to:zz", "/tone:loud", "text /fix", "/fixing"].forEach(function (bad) {
    assert(parse(bad) === null, "not a command: " + bad);
  });
  assert(parse("/fix", 0) !== null, "command at offset 0");
});

test("redaction masks PII before egress and sanitize strips HTML", function () {
  var s = boot();
  var ai = s.context.GB.ai;
  var masked = ai.redact("Mail ana@example.com CPF 123.456.789-00 phone (11) 91234-5678");
  assert(masked.text.indexOf("ana@example.com") < 0, "email masked");
  assert(masked.text.indexOf("123.456.789-00") < 0, "CPF masked");
  assert(masked.text.indexOf("(11) 91234-5678") < 0, "phone masked");
  assert(masked.redactions.length >= 3, "redaction count");
  masked.redactions.forEach(function (item) { assert(item.text === undefined && item.length > 0, "kind/length only"); });
  assert(ai.sanitize("<script>alert(1)</script><b>Hello</b>") === " Hello ", "HTML removed");
});

test("policy blocks cloud before any request, local falls back in-process", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", { "data-gb-ai-scope": "local-only" }, "helo wrld");
  var calls = 0;
  function fetchSpy() { calls += 1; return Promise.resolve(response({ text: "unused" })); }
  return s.context.GB.ai.transform({ text: field.value, action: "fix", field: { element: field }, fetch: fetchSpy })
    .then(function (out) {
      assert(out.status === "ok" && out.model === "local", "local fix");
      assert(calls === 0, "no network for local-only");
      return s.context.GB.ai.transform({ text: field.value, action: "improve", field: { element: field }, fetch: fetchSpy });
    }).then(function (out) {
      assert(out.status === "blocked" && out.reason === "policy", "cloud action blocked");
      assert(calls === 0, "still no request");
    });
});

test("redacted policy sends masked text; cloud sends the original", function () {
  var s = boot();
  var doc = s.context.document;
  var seen = [];
  function fetchSpy(url, init) {
    seen.push(JSON.parse(init.body));
    return Promise.resolve(response({ text: "ok", model: "qwen", provider: "local" }));
  }
  var field = el(doc, "textarea", { "data-gb-ai-scope": "redacted" }, "mail ana@example.com now");
  return s.context.GB.ai.transform({ text: field.value, action: "improve", field: { element: field, app: "mail" }, locale: "pt-BR", fetch: fetchSpy })
    .then(function (out) {
      assert(out.status === "ok" && out.model === "qwen", "server response");
      assert(seen[0].text.indexOf("ana@example.com") < 0, "email masked before egress");
      assert(seen[0].action === "improve" && seen[0].field_kind === "prose", "action + semantic");
      assert(seen[0].app === "mail" && seen[0].locale === "pt-BR" && seen[0].policy === "redacted", "request shape");
      var cloud = el(doc, "textarea", { "data-gb-ai-scope": "cloud" }, "mail ana@example.com");
      return s.context.GB.ai.transform({ text: cloud.value, action: "improve", field: { element: cloud }, fetch: fetchSpy });
    }).then(function () {
      assert(seen[1].text.indexOf("ana@example.com") >= 0, "cloud keeps content");
      assert(seen[1].policy === "cloud", "policy field");
    });
});

test("secret fields and disallowed actions never reach fetch", function () {
  var s = boot();
  var doc = s.context.document;
  var calls = 0;
  function fetchSpy() { calls += 1; return Promise.resolve(response({ text: "x" })); }
  var secret = el(doc, "input", { type: "password" }, "hunter2");
  return s.context.GB.ai.transform({ text: secret.value, action: "improve", field: { element: secret }, fetch: fetchSpy })
    .then(function (out) {
      assert(out.status === "blocked" && out.reason === "secret", "secret blocked");
      var email = el(doc, "input", { type: "email" }, "a@b.co");
      return s.context.GB.ai.transform({ text: email.value, action: "translate", field: { element: email }, fetch: fetchSpy });
    }).then(function (out) {
      assert(out.status === "blocked" && out.reason === "semantics", "translate not allowed on email");
      assert(calls === 0, "no request");
    });
});

test("empty, too long and server failure with local fallback", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "");
  return s.context.GB.ai.transform({ text: "", action: "fix", field: { element: field } }).then(function (out) {
    assert(out.status === "blocked" && out.reason === "empty", "empty blocked");
    var long = el(doc, "textarea", {}, new Array(8002).join("x"));
    return s.context.GB.ai.transform({ text: long.value, action: "fix", field: { element: long } });
  }).then(function (out) {
    assert(out.status === "blocked" && out.reason === "too-long" && out.max === 8000, "8k cap");
    var text = el(doc, "textarea", {}, "helo wrld");
    return s.context.GB.ai.transform({
      text: text.value, action: "fix", field: { element: text },
      fetch: function () { return Promise.reject(new Error("offline")); },
    });
  }).then(function (out) {
    assert(out.status === "ok" && out.local && out.degraded, "local fallback on network error");
    assert(/^Helo wrld\.$/.test(out.text), "deterministic fix");
  });
});

test("server output is sanitized and onDelta receives the chunk", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "hello");
  var chunks = [];
  return s.context.GB.ai.transform({
    text: field.value, action: "fix", field: { element: field }, onDelta: function (t) { chunks.push(t); },
    fetch: function () { return Promise.resolve(response({ text: "<img src=x onerror=alert(1)>safe", model: "m" })); },
  }).then(function (out) {
    assert(out.status === "ok" && out.text.indexOf("<img") < 0 && out.text.indexOf("safe") >= 0, "tags stripped");
    assert(chunks.length === 1 && chunks[0].indexOf("safe") >= 0, "onDelta once");
  });
});

test("provenance stores hashes/lengths, not content by default", function () {
  var s = boot();
  var p = s.context.GB.ai.provenance;
  p.clear();
  assert(p.record({ accepted: false, before: "a", after: "b" }) === null, "pending never recorded");
  var row = p.record({
    accepted: true, fieldId: "f1", app: "docs", semantics: "prose", action: "fix",
    model: "m", provider: "p", before: "helo", after: "Hello.",
  });
  assert(row && row.beforeHash !== row.afterHash, "both hashes");
  assert(row.beforeLength === 4 && row.afterLength === 6, "lengths");
  assert(row.content === null, "content omitted");
  assert(p.diff(row).hasText === false && p.diff(row).changed === true, "diff without text");
  var logged = p.record({ accepted: true, fieldId: "f2", before: "x", after: "y", contentLogging: true });
  assert(p.revert(logged).text === "x", "revert restores logged text");
  assert(p.latest("f2").revertedAt > 0, "revert stamped");
  var audit = p.exportAudit();
  assert(audit.length === 2 && audit[0].content === undefined, "audit exports hashes only");
});

test("ranking learns three actions locally and resets to default", function () {
  var s = boot();
  var tools = s.context.GBAiTools;
  var ctx = { app: "docs", semantics: "prose", locale: "en" };
  var ids = ["fix", "improve", "shorten", "expand", "formal"];
  assert(tools.ranked(ids, ctx).join(",") === ids.join(","), "default order");
  tools.record("formal", ctx); tools.record("formal", ctx); tools.record("formal", ctx);
  assert(tools.ranked(ids, ctx)[0] === "formal", "most accepted first");
  assert(tools.ranked(ids, ctx).length === ids.length, "nothing removed");
  tools.resetRanking();
  assert(tools.ranked(ids, ctx).join(",") === ids.join(","), "reset restores default");
});

test("ghost completion is opt-in, prose-only and IME/busy aware", function () {
  var s = boot();
  var tools = s.context.GBAiTools;
  s.context.AIFeatures = { predictNext: function () { return ["world", "wide"]; } };
  assert(tools.ghost({ text: "Hello wo", semantics: "prose" }).status === "none", "disabled by default");
  assert(tools.ghost({ text: "Hello wo", semantics: "email", enabled: true }).reason === "semantics", "email never");
  assert(tools.ghost({ text: "Hello wo", semantics: "prose", enabled: true, busy: true }).reason === "busy", "no ghost while transforming");
  assert(tools.ghost({ text: "Hello wo", semantics: "prose", enabled: true, composing: true }).reason === "composing", "no ghost during IME");
  var out = tools.ghost({ text: "Hello wo", semantics: "prose", enabled: true, locale: "en" });
  assert(out.status === "local" && out.suggestion === "world", "trigram fallback");
});

test("clipboard bridge offers after paste and bypasses on Shift", function () {
  var s = boot();
  var tools = s.context.GBAiTools;
  assert(tools.classifyPaste("short", ["text/plain"]).offer === false, "short plain paste is quiet");
  assert(tools.classifyPaste("x", ["text/html"]).offer === true, "rich paste offers");
  assert(tools.classifyPaste(new Array(202).join("a"), ["text/plain"]).offer === true, "long paste offers");
  var table = "a,b\nc,d";
  assert(tools.classifyPaste(table, ["text/plain"]).tabular === true, "tabular detected");
  assert(tools.classifyPaste("one line", ["text/plain"]).tabular === false, "single line is not tabular");
  var bar = s.context.GB.fieldWizardAdapters.pasteBar(el(s.context.document, "textarea", {}, table), tools.classifyPaste(table, []));
  assert(bar.getAttribute("role") === "toolbar", "toolbar role");
  assert(bar.children.length === 5, "keep/clean/markdown/table/explain");
});

test("ghost module is opt-in, prose-only and local", function () {
  var s = boot();
  s.context.AIFeatures = { predictNext: function () { return ["world"]; } };
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "Hello wo");
  doc.body.appendChild(field);
  assert(s.context.GBFieldGhost.show(field) === null, "off by default");
  field.setAttribute("data-gb-ghost", "on");
  var node = s.context.GBFieldGhost.show(field);
  assert(node && node.textContent === "world", "local trigram ghost");
});

test("the wizard mounts one anchor and skips excluded fields", function () {
  var s = boot();
  var doc = s.context.document;
  var root = doc.createElement("div");
  var text = el(doc, "input", { type: "text" });
  var pass = el(doc, "input", { type: "password" });
  var chat = el(doc, "div", { class: "gb-composer-inner" });
  var chatInput = el(doc, "textarea", {});
  chat.appendChild(chatInput);
  var fields = [text, pass, chatInput];
  root.querySelectorAll = function () { return fields; };
  root.appendChild(text);
  root.appendChild(pass);
  root.appendChild(chat);
  doc.body.appendChild(root);
  var count = s.context.GB.fieldWizard.mount(root);
  assert(count === 1, "only the text field is decorated");
  assert(text.getAttribute("data-gb-field-wizard") === "1", "marked");
  assert(text.parentNode.classList.contains("gb-field-wizard-host"), "host class");
  assert(pass.getAttribute("data-gb-field-wizard") === null, "password untouched");
  var anchor = text.parentNode.children.filter(function (n) { return /gb-field-wizard-anchor/.test(n.className); })[0];
  assert(anchor && anchor.getAttribute("aria-haspopup") === "menu", "menu trigger");
  assert(anchor.getAttribute("aria-label") === "Open field actions", "localized fallback");
  assert(s.context.GB.fieldWizard.mount(root) === 0, "idempotent mount");
  /* #4181 — clicking the star itself must open the menu, not only mount it. */
  anchor.click();
  var opened = doc.body.querySelectorAll(".gb-field-wizard-menu");
  assert(opened.length === 1, "clicking the anchor opens one menu");
  assert(anchor.getAttribute("aria-expanded") === "true", "anchor reports expanded after click");
  assert(opened[0].getAttribute("role") === "menu", "clicked menu has role=menu");
  assert(opened[0].querySelector(".gb-field-wizard-filter"), "clicked menu has the filter");
  anchor.click();
  assert(doc.body.querySelectorAll(".gb-field-wizard-menu").length === 0, "second click closes the menu");
  assert(anchor.getAttribute("aria-expanded") === "false", "anchor collapses again");
});

test("the menu exposes scope, a filter and the shared action catalog", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "hello world");
  field.selectionStart = 0; field.selectionEnd = 5;
  var menu = s.context.GB.fieldWizard.open(field);
  assert(menu && menu.getAttribute("role") === "menu", "role=menu");
  assert(menu.querySelector(".gb-field-wizard-filter"), "filter input");
  var scopes = menu.children.filter(function (n) { return /gb-field-wizard-scope/.test(n.className); });
  assert(scopes.length === 1, "scope row when a selection exists");
  assert(scopes[0].children.length === 2, "selection + whole field");
  assert(scopes[0].children[0].getAttribute("aria-pressed") === "true", "selection is active");
  var grid = menu.querySelector(".gb-field-wizard-grid");
  assert(grid && grid.children.length >= 12, "actions rendered");
  assert(menu.querySelector(".gb-field-wizard-footer"), "privacy footer");
});

test("run previews, accept applies one edit and records provenance", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", { "data-gb-app": "docs" }, "helo wrld");
  doc.body.appendChild(field);
  s.context.GB.ai.provenance.clear();
  s.context.GB.fieldWizard.setField(field);
  var fake = function () { return Promise.resolve({ status: "ok", text: "Hello world.", model: "qwen", provider: "local" }); };
  return s.context.GB.fieldWizard.run("fix", { transform: fake }).then(function (result) {
    assert(result.status === "ok", "transform ok");
    var ghost = field.parentNode.children.filter(function (n) { return /gb-field-wizard-ghost/.test(n.className); })[0];
    assert(ghost && ghost.textContent.indexOf("Hello world.") === 0, "ghost preview");
    assert(field.value === "helo wrld", "preview does not touch the field");
    assert(s.context.GB.ai.provenance.list({ fieldId: field.id || "field-1" }).length === 0, "no provenance before accept");
    var accepted = s.context.GB.fieldWizard.acceptPreview();
    assert(accepted.ok && field.value === "Hello world.", "accepted edit applied");
    assert(field.getAttribute("data-gb-ai-applied") === "qwen", "applied marker");
    assert(accepted.provenance && accepted.provenance.action === "fix", "provenance row");
    assert(!field.parentNode.children.some(function (n) { return /gb-field-wizard-ghost/.test(n.className); }), "ghost cleared");
  });
});

test("a moved range refuses the apply and stores no provenance", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "first");
  doc.body.appendChild(field);
  s.context.GB.ai.provenance.clear();
  s.context.GB.fieldWizard.setField(field);
  return s.context.GB.fieldWizard.run("fix", {
    transform: function () { return Promise.resolve({ status: "ok", text: "Second.", model: "m" }); },
  }).then(function () {
    field.value = "changed underneath";
    var out = s.context.GB.fieldWizard.acceptPreview();
    assert(out.ok === false && out.reason === "stale", "stale range refused");
    assert(s.context.GB.ai.provenance.list({}).length === 0, "no provenance");
    assert(field.value === "changed underneath", "field unchanged");
  });
});

test("cancelling a preview reverts without provenance", function () {
  var s = boot();
  var doc = s.context.document;
  var field = el(doc, "textarea", {}, "original");
  doc.body.appendChild(field);
  s.context.GB.ai.provenance.clear();
  s.context.GB.fieldWizard.setField(field);
  return s.context.GB.fieldWizard.run("fix", {
    transform: function () { return Promise.resolve({ status: "ok", text: "Changed.", model: "m" }); },
  }).then(function () {
    assert(s.context.GB.fieldWizard.cancelPreview(), "preview cancelled");
    assert(field.value === "original", "value untouched");
    assert(s.context.GB.ai.provenance.list({}).length === 0, "no provenance on cancel");
  });
});

test("context menu and brush share the same action vocabulary", function () {
  var s = boot();
  var doc = s.context.document;
  var text = el(doc, "textarea", {});
  var chat = el(doc, "div", { class: "gb-composer-inner" });
  var chatInput = el(doc, "textarea", {});
  chat.appendChild(chatInput);
  var items = s.context.GB.fieldWizardAdapters.contextItems(text);
  assert(items.length === 2 && items[0].id === "improve" && items[1].id === "send", "context items");
  assert(s.context.GB.fieldWizardAdapters.contextItems(chatInput).length === 0, "no context menu in chat");
  assert(s.context.GB.fieldWizardAdapters.brushActions().length === 6, "brush actions");
});

test("every keyboard/UI string exists in all 10 locale catalogs", function () {
  var keys = {};
  MODULES.forEach(function (file) {
    var text = src(file);
    (text.match(/"field-wizard-[a-z0-9-]+"/g) || []).forEach(function (key) { key = key.slice(1, -1); if (key !== "field-wizard-brush-") keys[key] = true; });
  });
  ["copy", "email", "explain", "issue", "summarize", "task"].forEach(function (name) {
    keys["field-wizard-brush-" + name] = true;
  });
  var names = Object.keys(keys).sort();
  assert(names.length === 54, "54 shared keys, found " + names.length);
  LOCALES.forEach(function (locale) {
    var text = readRepo("botlib/locales/" + locale + "/field-wizard.ftl");
    var defined = {};
    (text.match(/^field-wizard-[a-z0-9-]+/gm) || []).forEach(function (key) { defined[key] = true; });
    assert(Object.keys(defined).length === names.length, locale + " has " + names.length + " keys");
    names.forEach(function (key) { assert(defined[key], locale + " defines " + key); });
    assert(text.indexOf("auto-") < 0, locale + " has no auto-* keys");
  });
});

test("the chat composer keeps zero wizard affordances (source guard)", function () {
  var wizard = src("js/gb-field-wizard.js");
  assert(wizard.indexOf("gb-composer-inner") < 0, "wizard delegates chat exclusion to the catalog");
  var catalog = src("js/gb-ai-transform-catalog.js");
  assert(catalog.indexOf("gb-composer-inner") >= 0, "catalog hard-excludes the composer");
  var css = readRepo("botui/ui/suite/css/gb-field-wizard.css");
  assert(css.indexOf("--id-paper") >= 0 && css.indexOf("--id-shadow-float") >= 0, "design tokens");
  assert(css.indexOf("z-index: var(--z-popover") >= 0, "popup layer sits above app windows (400)");
  var desktop = readRepo("botui/ui/suite/desktop.html");
  assert(desktop.indexOf("gb-ai-transform.js") >= 0 && desktop.indexOf("gb-field-wizard.js") >= 0, "shell loads the bus and wizard");
});

h.finish();
