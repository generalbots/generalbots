"use strict";

var h = require("./00_harness");
var test = h.test;
var assert = h.assert;
var readFile = h.readFile;
var loadForms = h.loadForms;
var makeArticle = h.makeArticle;

function makeFileReader() {
  function FileReader() { this.result = ""; }
  FileReader.prototype.readAsText = function (file) {
    if (file && file.fail) {
      if (this.onerror) this.onerror({ target: this });
      return;
    }
    this.result = file && file.text != null ? String(file.text) : "";
    if (this.onload) this.onload({ target: this });
  };
  return FileReader;
}

function openMerge() {
  var f = loadForms({ window: { FileReader: makeFileReader() } });
  makeArticle(f, "doc-3778");
  f.NS.state.controls = [
    f.NS.controls.create("text", { id: "f-name", label: "Name" }),
    f.NS.controls.create("text", { id: "f-note", label: "Note" })
  ];
  f.NS.dialogs.openMerge();
  return f;
}

function findButton(f, label) {
  return f.doc.body.querySelectorAll("button").filter(function (node) {
    return node.textContent === label;
  })[0];
}

function fire(node, type, event) {
  var handlers = (node._handlers && node._handlers[type]) || [];
  assert(handlers.length > 0, "missing " + type + " listener");
  handlers.slice().forEach(function (handler) {
    handler(event || {
      target: node,
      preventDefault: function () {},
      stopPropagation: function () {}
    });
  });
}

function click(node) {
  fire(node, "click", {
    target: node,
    preventDefault: function () {},
    stopPropagation: function () {}
  });
}

function parts(f) {
  return {
    source: f.doc.body.querySelector("textarea"),
    upload: f.doc.body.querySelector('input[type="file"]'),
    load: findButton(f, "Load data source"),
    prev: findButton(f, "Previous"),
    next: findButton(f, "Next"),
    run: findButton(f, "Merge all records"),
    status: f.doc.getElementById("docs-forms-dialog-status"),
    bar: f.doc.body.querySelector(".gb-forms-merge-record-bar"),
    record: f.doc.body.querySelector(".gb-forms-merge-record"),
    result: f.doc.body.querySelector(".gb-forms-merge-result")
  };
}

test("RUNTIME #3778: paste + Load data source previews, maps and navigates", function () {
  var f = openMerge();
  var ui = parts(f);
  assert(ui.upload && ui.upload.getAttribute("type") === "file", "real file input mounted");
  assert(ui.upload.getAttribute("accept").indexOf("csv") >= 0, "file input accepts CSV");
  assert(ui.source && ui.load, "paste area and load button mounted");

  ui.source.value = "Name\nAna\nJo\u00e3o\n";
  click(ui.load);

  assert(ui.status.textContent === "2 records loaded", "visible row count after paste");
  assert(ui.bar.textContent === "Record 1 of 2", "first record previewed");
  assert(ui.record.textContent === "Name: Ana\nNote: ", "first record values shown");
  var maps = f.doc.body.querySelectorAll("select");
  assert(maps.length === 1, "one mapping row rendered");
  assert(maps[0].getAttribute("data-form-map-column") === "Name", "header rendered");
  assert(maps[0].value === "f-name", "Name automatically maps to the Name field");

  click(ui.next);
  assert(ui.bar.textContent === "Record 2 of 2", "Next moves to the second record");
  assert(ui.record.textContent === "Name: Jo\u00e3o\nNote: ", "second record values shown");
  click(ui.prev);
  assert(ui.record.textContent === "Name: Ana\nNote: ", "Previous returns to the first record");

  click(ui.run);
  assert(ui.result.textContent === "Name: Ana\nNote: \n\nName: Jo\u00e3o\nNote: ",
    "merge emits both records once, in source order");
  assert(ui.status.textContent === "Combined document preview", "merge status is visible");
});

test("RUNTIME #3778: upload parses UTF-8 quoted CSV and resets a second load", function () {
  var csv = "\uFEFFName,Note\r\nAna,\"hello, world\"\r\nJo\u00e3o,\"line 1\nline 2\"\r\n";
  var f = openMerge();
  var ui = parts(f);

  ui.upload.files = [{ name: "contacts.csv", text: csv }];
  fire(ui.upload, "change");

  assert(ui.source.value === csv, "file text copied into the paste area");
  assert(ui.status.textContent === "2 records loaded", "uploaded rows counted");
  assert(ui.bar.textContent === "Record 1 of 2", "upload preview starts at record one");
  assert(ui.record.textContent === "Name: Ana\nNote: hello, world",
    "quoted comma kept intact and BOM ignored");

  click(ui.next);
  assert(ui.record.textContent === "Name: Jo\u00e3o\nNote: line 1\nline 2",
    "quoted newline kept inside one cell");
  click(ui.run);
  var first = ui.result.textContent.indexOf("Name: Ana");
  var second = ui.result.textContent.indexOf("Name: Jo\u00e3o");
  assert(first >= 0 && second > first, "merge keeps both records in source order");

  ui.upload.files = [{ name: "single.csv", text: "Name\nMia\n" }];
  fire(ui.upload, "change");
  assert(f.NS.state.recordIndex === 0, "second load resets navigation to the first record");
  assert(ui.bar.textContent === "Record 1 of 1", "second preview starts at record one");
  assert(ui.record.textContent.indexOf("Name: Mia") === 0, "second file preview rendered");
  assert(ui.result.textContent === "" && f.NS.state.merged === "",
    "obsolete merge output cleared on reload");
  assert(ui.status.textContent === "1 records loaded", "second file row count shown");
});

test("RUNTIME #3778: invalid and header-only CSV fails visibly without stale output", function () {
  var f = openMerge();
  var ui = parts(f);

  ui.source.value = "Name\nAna\n";
  click(ui.load);
  click(ui.run);
  assert(ui.result.textContent.indexOf("Name: Ana") >= 0, "valid load before the failure");

  ["", "Name,\nAna,Jo\u00e3o\n", "Name,name\nAna,Jo\u00e3o\n"].forEach(function (bad) {
    ui.source.value = bad;
    click(ui.load);
    assert(ui.status.textContent === "Could not read this CSV. Check the header row.",
      "invalid headers fail with a visible error");
    assert(ui.bar.textContent === "" && ui.record.textContent === "" && ui.result.textContent === "",
      "failed load clears the old preview and merge output");
    assert(f.doc.body.querySelectorAll("select").length === 0,
      "failed load clears the old column mapping");
  });

  ui.source.value = "Name\n";
  click(ui.load);
  assert(ui.status.textContent === "0 records loaded", "header-only file loads with a zero count");
  assert(ui.bar.textContent === "No data rows to merge", "header-only file explains there is no data");
  click(ui.run);
  assert(ui.status.textContent === "No data rows to merge", "merge reports the empty data set");
});

test("RUNTIME #3778: file-read failure is announced through the status region", function () {
  var f = openMerge();
  var ui = parts(f);

  ui.source.value = "Name\nAna\n";
  click(ui.load);
  assert(ui.status.textContent === "1 records loaded", "baseline load succeeded");

  ui.upload.files = [{ name: "broken.csv", fail: true }];
  fire(ui.upload, "change");
  assert(ui.status.textContent === "Could not read the file. Paste the CSV text instead.",
    "read failure uses the localized status region");
  assert(ui.bar.textContent === "" && ui.record.textContent === "" && ui.result.textContent === "",
    "read failure clears the previous preview");
  assert(ui.source.value === "Name\nAna\n", "typed CSV is preserved for a retry");
});

test("RUNTIME #3778: close and reopen keeps one load listener and one merge result", function () {
  var f = loadForms({ window: { FileReader: makeFileReader() } });
  makeArticle(f, "doc-3778");
  f.NS.state.controls = [
    f.NS.controls.create("text", { id: "f-name", label: "Name" }),
    f.NS.controls.create("text", { id: "f-note", label: "Note" })
  ];
  var close = f.NS.dialogs.openMerge();
  var first = parts(f);
  assert((first.load._handlers.click || []).length === 1, "first open has one click listener");

  first.source.value = "Name\nAna\n";
  click(first.load);
  assert(first.status.textContent === "1 records loaded", "first open loads pasted CSV");

  close();
  assert(f.doc.querySelectorAll(".gb-forms-backdrop").length === 0, "closing removes the backdrop");
  var keydownAfterClose = (f.doc._listeners.keydown || []).length;

  f.NS.dialogs.openMerge();
  var second = parts(f);
  assert(second.load !== first.load, "reopen builds a fresh load button");
  assert(f.doc.querySelectorAll(".gb-forms-backdrop").length === 1, "reopen mounts a single dialog");
  assert((f.doc._listeners.keydown || []).length === keydownAfterClose + 1,
    "reopen installs one focus-trap listener, not a stacked pair");

  second.source.value = "Name\nJo\u00e3o\n";
  click(second.load);
  click(second.load);
  assert((second.load._handlers.click || []).length === 1, "repeated clicks never add a listener");
  assert(second.status.textContent === "1 records loaded", "reopened button loads the CSV once");
  assert(second.bar.textContent === "Record 1 of 1", "reopened dialog previews the first record");

  click(second.run);
  click(second.run);
  assert(second.result.textContent === "Name: Jo\u00e3o\nNote: ", "merge output is emitted once");
  assert((second.result.textContent.match(/Name:/g) || []).length === 1,
    "reopen never doubles the generated merge data");
});

test("STATIC #3778: the load button never replaces the loadSource handler", function () {
  var src = readFile("docs/modules/64_forms_dialog_merge.js");
  assert(src.indexOf("var loadButton = D.button") >= 0, "button has its own binding");
  assert(src.indexOf('loadButton.addEventListener("click", loadSource)') >= 0,
    "button is wired to the function");
  assert(src.indexOf("var load = D.button") === -1, "button no longer shadows the load function");
  assert(src.indexOf("function loadSource()") >= 0 && src.indexOf("loadSource()") >= 0,
    "the uploaded file invokes the same loader");
});

test("STATIC #3778: merge status messages exist in all ten locale catalogs", function () {
  var root = h.path.resolve(h.SUITE_DIR, "..", "..", "..");
  var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var keys = [
    "docs-forms-merge-load",
    "docs-forms-merge-count",
    "docs-forms-merge-invalid",
    "docs-forms-merge-read-error",
    "docs-forms-merge-no-data",
    "docs-forms-merge-record"
  ];
  locales.forEach(function (locale) {
    var file = h.path.join(root, "botlib", "locales", locale, "docs-forms.ftl");
    assert(h.fs.existsSync(file), locale + " catalog exists");
    var catalog = h.fs.readFileSync(file, "utf8");
    keys.forEach(function (key) {
      assert(new RegExp("^" + key + " = ", "m").test(catalog),
        locale + " catalog must define " + key);
    });
  });
});
