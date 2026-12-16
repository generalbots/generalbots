#!/usr/bin/env node
"use strict";

/*
 * #3780 — switching workbooks while an export is in flight saved A's bytes
 * under B's filename. The request already sent A's id, but the completion
 * called currentName() after the network and Blob waits, so the anchor and the
 * save notice inherited whatever workbook/name was open at that moment.
 *
 * This runs the shipped export module in a tiny DOM/VM with deferred
 * /api/sheet/export responses:
 *   1. start A, switch to B, resolve A -> the download is named Budget_A and
 *      carries A's marker; B never receives A's bytes or A's save notice;
 *   2. normal case: resolve while A is still the live workbook -> named and
 *      saved for A, notice names A;
 *   3. all seven public formats keep their own extension and marker;
 *   4. a rename during the request follows the click-time naming rule;
 *   5. A and B resolved in reverse order each keep their own filename/bytes;
 *   6. a stale failure and an empty package create no download and leave B's
 *      save notice untouched — including an A failure after B's own notice;
 *   7. a reply is bound to the binding generation (A -> B -> A) and to its
 *      window, so a second window never receives the first one's reply.
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3780_sheet_export_identity_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var SHEET_A = {
  id: "a-id",
  name: "Budget_A",
  worksheets: [{ name: "Sheet1", data: { A1: { v: "A-only" } } }],
};

var SHEET_B = {
  id: "b-id",
  name: "Budget_B",
  worksheets: [{ name: "Sheet1", data: { A1: { v: "B-only" } } }],
};

var FORMATS = [
  { method: "csv", format: "csv", ext: "csv" },
  { method: "xlsx", format: "xlsx", ext: "xlsx" },
  { method: "markdown", format: "markdown", ext: "md" },
  { method: "ods", format: "ods", ext: "ods" },
  { method: "pdf", format: "pdf", ext: "pdf" },
  { method: "html", format: "html", ext: "html" },
  { method: "json", format: "json", ext: "json" },
];

function deferred() {
  var resolve;
  var promise = new Promise(function (done) { resolve = done; });
  return { promise: promise, resolve: resolve };
}

function okResponse(marker) {
  return {
    ok: true,
    status: 200,
    headers: {
      get: function (name) {
        if (String(name).toLowerCase() === "x-gb-xlsx-fidelity") return "preserved";
        return null;
      },
    },
    blob: function () {
      return Promise.resolve({ size: 16, marker: marker });
    },
  };
}

function emptyResponse() {
  return {
    ok: true,
    status: 200,
    headers: { get: function () { return null; } },
    blob: function () { return Promise.resolve({ size: 0, marker: "" }); },
  };
}

function failureResponse() {
  return {
    ok: false,
    status: 500,
    headers: { get: function () { return "application/json"; } },
    json: function () { return Promise.resolve({ error: "A could not be exported" }); },
  };
}

function boot() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  // Use the shipped binding/generation helpers, not a test stub.
  load("sheet/js/constants/01_constants.js", sandbox);

  var body = doc.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  body.isConnected = true;
  doc.body.appendChild(body);
  doc.activeElement = body;

  var name = doc.createElement("input");
  name.id = "sheetName";
  name.value = "Budget_A";
  body.appendChild(name);
  body._map["#sheetName"] = name;

  var host = doc.createElement("div");
  host.id = "sheet-content";
  body.appendChild(host);

  var inst = {
    windowId: "sheet-1",
    body: body,
    sheetId: SHEET_A.id,
    loadedSheet: SHEET_A,
    worksheetIndex: 0,
    grid: null,
  };
  ctx.__SHEET_INSTANCES__["sheet-1"] = inst;
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";

  var D = ctx.SheetDefaults;
  D.bindSheet(inst, SHEET_A.id, SHEET_A);

  var requests = [];
  var notices = [];
  var shown = [];
  var perf = [];
  var markers = [];

  ctx.URL = {
    createObjectURL: function (blob) {
      markers.push(blob && blob.marker);
      return "blob:" + (blob && blob.marker);
    },
    revokeObjectURL: function () {},
  };
  ctx.fetch = function (url, options) {
    var wait = deferred();
    var body = {};
    try { body = JSON.parse(options && options.body ? options.body : "{}"); } catch (error) { body = {}; }
    requests.push({ url: String(url), id: body.id, format: body.format, wait: wait, settled: false });
    return wait.promise;
  };
  ctx.gbPerfSignal = function (app, stage, format) { perf.push([app, stage, format]); };
  ctx.GBOfficeSaveNotice = {
    fromHeaders: function (headers, options) {
      notices.push({ filename: options && options.filename, app: options && options.app, headers: headers });
    },
    show: function (input, options) { shown.push({ input: input, options: options }); },
  };

  load("sheet/js/modules-sheet-advanced/12_export.js", sandbox);
  assert(ctx.SheetExport, "the shipped export module registered SheetExport");

  function anchors() {
    return doc.body.children.filter(function (child) {
      return String(child.tagName) === "A";
    });
  }

  return {
    ctx: ctx,
    inst: inst,
    name: name,
    notices: notices,
    shown: shown,
    perf: perf,
    start: function (method) {
      return { method: method, promise: ctx.SheetExport[method]() };
    },
    resolve: function (response, id) {
      var match = null;
      requests.forEach(function (request) {
        if (match || request.settled) return;
        if (id === undefined || request.id === id) match = request;
      });
      assert(match, "no pending export request" + (id ? " for " + id : ""));
      match.settled = true;
      match.wait.resolve(response);
    },
    downloads: function () {
      return anchors().map(function (anchor) { return String(anchor.download || ""); });
    },
    markers: function () { return markers.slice(); },
    lastRequest: function () {
      assert(requests.length > 0, "no export request issued");
      return requests[requests.length - 1];
    },
    toast: function () {
      var toast = doc.getElementById("ss-export-toast");
      return toast ? String(toast.textContent || "") : "";
    },
    switchToB: function () {
      name.value = "Budget_B";
      D.bindSheet(inst, SHEET_B.id, SHEET_B);
      assert(String(ctx.__LOADED_SHEET.id) === SHEET_B.id, "B is the live workbook");
    },
    windowFor: function (winId, sheet) {
      var otherBody = doc.createElement("div");
      otherBody.id = "window-body-" + winId;
      otherBody.dataset.windowId = winId;
      otherBody.isConnected = true;
      doc.body.appendChild(otherBody);
      var otherName = doc.createElement("input");
      otherName.id = "sheetName";
      otherName.value = sheet.name;
      otherBody.appendChild(otherName);
      otherBody._map["#sheetName"] = otherName;
      var other = { windowId: winId, body: otherBody, sheetId: sheet.id, loadedSheet: sheet, worksheetIndex: 0, grid: null };
      ctx.__SHEET_INSTANCES__[winId] = other;
      D.bindSheet(other, sheet.id, sheet);
      return other;
    },
    activate: function (winId) {
      D.setActiveSheetInstance(winId);
      assert(ctx.__SHEET_ACTIVE_WINDOW_ID__ === winId, winId + " is the active window");
    },
  };
}

function labelsFor(app, ext) {
  return app.downloads().filter(function (name) {
    return name === "Budget_A." + ext || name === "Budget_B." + ext;
  });
}

test("start A, switch to B, resolve A: the download is A's, B never receives those bytes", function () {
  var app = boot();
  var job = app.start("xlsx");
  assert(app.lastRequest().id === SHEET_A.id, "the request is bound to A; got " + app.lastRequest().id);

  app.switchToB();
  app.resolve(okResponse("marker-A"));
  return job.promise.then(function () {
    assert(app.downloads().length === 1, "exactly one download; got " + JSON.stringify(app.downloads()));
    assert(app.downloads()[0] === "Budget_A.xlsx", "A's bytes keep A's name; got " + app.downloads()[0]);
    assert(app.downloads().indexOf("Budget_B.xlsx") === -1, "B never receives A's bytes");
    assert(JSON.stringify(app.markers()) === JSON.stringify(["marker-A"]), "the saved bytes are A's; got " + JSON.stringify(app.markers()));
    assert(app.notices.length === 0, "A's outcome is not written into B's save state");
    assert(app.shown.length === 0, "no failure/notice is published over B");
    assert(app.toast().indexOf("Budget_A.xlsx") >= 0, "the visible toast names A, not B; got " + app.toast());
    assert(app.toast().indexOf("Budget_B") === -1, "the toast never claims B");
    assert(app.inst.loadedSheet.id === SHEET_B.id, "B remains the live workbook");
    assert(app.ctx.__SHEET_INITIAL_ID === SHEET_B.id, "B remains the save target");
  });
});

test("normal case: resolve while A is live -> download and notice name A", function () {
  var app = boot();
  var job = app.start("xlsx");
  app.resolve(okResponse("marker-A"));
  return job.promise.then(function () {
    assert(app.downloads()[0] === "Budget_A.xlsx", "download names A; got " + app.downloads()[0]);
    assert(app.notices.length === 1, "the fidelity notice is shown");
    assert(app.notices[0].filename === "Budget_A.xlsx", "notice names A; got " + app.notices[0].filename);
    assert(app.notices[0].app === "sheet", "notice keeps the sheet app label");
    assert(app.perf.length === 1 && app.perf[0][2] === "xlsx", "the export perf signal is retained");
  });
});

test("all seven public formats keep their own extension and click-time name", function () {
  var app = boot();
  var chain = Promise.resolve();
  FORMATS.forEach(function (entry) {
    chain = chain.then(function () {
      var job = app.start(entry.method);
      var request = app.lastRequest();
      assert(request.id === SHEET_A.id, entry.method + " requests A; got " + request.id);
      assert(request.format === entry.format, entry.method + " requests its own format; got " + request.format);
      app.resolve(okResponse("marker-" + entry.format));
      return job.promise.then(function () {
        var expected = "Budget_A." + entry.ext;
        var matches = labelsFor(app, entry.ext);
        assert(matches.length === 1 && matches[0] === expected, entry.method + " downloads " + expected + "; got " + JSON.stringify(matches));
        var notice = app.notices[app.notices.length - 1];
        assert(notice && notice.filename === expected, entry.method + " notice names " + expected + "; got " + (notice && notice.filename));
        var marker = app.markers()[app.markers().length - 1];
        assert(marker === "marker-" + entry.format, entry.method + " saved its own bytes; got " + marker);
      });
    });
  });
  return chain.then(function () {
    assert(app.downloads().length === FORMATS.length, "one download per format; got " + app.downloads().length);
    assert(app.downloads().indexOf("Budget_B." + FORMATS[0].ext) === -1, "no format ever claims B");
  });
});

test("a rename during the request follows the click-time naming rule", function () {
  var app = boot();
  var job = app.start("csv");
  app.name.value = "Budget_A_renamed";
  assert(app.inst.loadedSheet.id === SHEET_A.id, "the workbook binding did not change");
  app.resolve(okResponse("marker-A"));
  return job.promise.then(function () {
    assert(app.downloads()[0] === "Budget_A.csv", "the click-time name wins; got " + app.downloads()[0]);
    assert(app.notices[0].filename === "Budget_A.csv", "the notice also keeps the click-time name; got " + app.notices[0].filename);
  });
});

test("A and B resolved in reverse order: each filename belongs to its own bytes", function () {
  var app = boot();
  var jobA = app.start("xlsx");
  app.switchToB();
  var jobB = app.start("csv");
  assert(app.lastRequest().id === SHEET_B.id, "B's request is bound to B; got " + app.lastRequest().id);

  // B resolves first: it is the live workbook.
  app.resolve(okResponse("marker-B"), SHEET_B.id);
  return jobB.promise.then(function () {
    assert(app.downloads()[0] === "Budget_B.csv", "B's download names B; got " + app.downloads()[0]);
    assert(app.notices[0].filename === "Budget_B.csv", "B's notice names B; got " + app.notices[0].filename);
    // A resolves later: it is stale for the live (B) editor.
    app.resolve(okResponse("marker-A"), SHEET_A.id);
    return jobA.promise;
  }).then(function () {
    assert(app.downloads().length === 2, "both packages downloaded; got " + JSON.stringify(app.downloads()));
    assert(app.downloads()[0] === "Budget_B.csv", "B's file keeps B's name");
    assert(app.downloads()[1] === "Budget_A.xlsx", "A's file keeps A's name, not B's");
    assert(JSON.stringify(app.markers()) === JSON.stringify(["marker-B", "marker-A"]), "each file carries its own bytes; got " + JSON.stringify(app.markers()));
    assert(app.notices.length === 1 && app.notices[0].filename === "Budget_B.csv", "A's late reply does not overwrite B's notice");
    assert(app.toast().indexOf("Budget_A.xlsx") >= 0, "the late A outcome is labelled A; got " + app.toast());
  });
});

test("a delayed failure from A is discarded: no download, B's save state intact", function () {
  var app = boot();
  var job = app.start("xlsx");
  app.switchToB();
  app.resolve(failureResponse());
  return job.promise.then(function () {
    assert(app.downloads().length === 0, "a failure creates no download");
    assert(app.notices.length === 0, "A's failure is not written into B's save state");
    assert(app.shown.length === 0, "no failure notice is published over B");
    assert(app.toast() === "", "no error toast is raised over B; got " + app.toast());
    assert(app.inst.loadedSheet.id === SHEET_B.id, "B remains the live workbook");
  });
});

test("a live failure is still reported to its own workbook", function () {
  var app = boot();
  var job = app.start("pdf");
  app.resolve(failureResponse());
  return job.promise.then(function () {
    assert(app.downloads().length === 0, "a failure creates no download");
    assert(app.toast().indexOf("A could not be exported") >= 0, "the live failure is visible; got " + app.toast());
    assert(app.shown.length === 1, "the live failure reaches the save notice");
    assert(app.shown[0].input.success === false, "the notice reports a failure");
  });
});

test("an empty package creates no download", function () {
  var app = boot();
  var job = app.start("xlsx");
  app.resolve(emptyResponse());
  return job.promise.then(function () {
    assert(app.downloads().length === 0, "an empty package is not saved");
    assert(app.toast().indexOf("empty") >= 0, "the empty export is reported; got " + app.toast());
  });
});

test("A -> B switch mid-flight keeps A's name and bytes for each of the seven formats", function () {
  var chain = Promise.resolve();
  FORMATS.forEach(function (entry) {
    chain = chain.then(function () {
      var app = boot();
      var job = app.start(entry.method);
      var request = app.lastRequest();
      assert(request.id === SHEET_A.id, entry.method + " binds the request to A; got " + request.id);
      assert(request.format === entry.format, entry.method + " requests its own format; got " + request.format);
      app.switchToB();
      app.resolve(okResponse("marker-" + entry.format));
      return job.promise.then(function () {
        var expected = "Budget_A." + entry.ext;
        assert(app.downloads().length === 1, entry.method + " downloads exactly once; got " + JSON.stringify(app.downloads()));
        assert(app.downloads()[0] === expected, entry.method + " keeps A's name; got " + app.downloads()[0]);
        assert(app.markers()[0] === "marker-" + entry.format, entry.method + " saves A's bytes; got " + app.markers()[0]);
        assert(app.notices.length === 0, entry.method + " does not overwrite B's save notice");
        assert(app.toast().indexOf(expected) >= 0, entry.method + " notice names " + expected + "; got " + app.toast());
        assert(app.toast().indexOf("Budget_B") === -1, entry.method + " never claims B");
        assert(app.inst.loadedSheet.id === SHEET_B.id, entry.method + " leaves B live");
        assert(app.ctx.__SHEET_INITIAL_ID === SHEET_B.id, entry.method + " leaves B as the save target");
      });
    });
  });
  return chain;
});

test("reopening another workbook changes the generation and discards the stale reply", function () {
  var app = boot();
  var job = app.start("xlsx");
  // A -> B -> back to A: the id matches again, but the binding generation does
  // not, so the in-flight reply belongs to the earlier A binding.
  app.switchToB();
  app.name.value = "Budget_A";
  app.ctx.SheetDefaults.bindSheet(app.inst, SHEET_A.id, SHEET_A);
  assert(app.ctx.SheetDefaults.boundSheetId(app.inst) === SHEET_A.id, "A is bound again");
  app.resolve(okResponse("marker-A"));
  return job.promise.then(function () {
    assert(app.downloads()[0] === "Budget_A.xlsx", "the bytes still download under A's name");
    assert(app.notices.length === 0, "a reply from an older generation does not land in the new one");
  });
});

test("a second window opened mid-flight is never the target of A's reply", function () {
  var app = boot();
  var job = app.start("xlsx");
  var other = app.windowFor("sheet-2", SHEET_B);
  app.activate("sheet-2");
  app.resolve(okResponse("marker-A"));
  return job.promise.then(function () {
    assert(app.downloads().length === 1 && app.downloads()[0] === "Budget_A.xlsx", "A saves under A's name; got " + JSON.stringify(app.downloads()));
    assert(app.markers()[0] === "marker-A", "A's bytes stay with A's name");
    assert(app.notices.length === 0 && app.shown.length === 0, "B's window keeps its own save state");
    assert(app.inst.loadedSheet.id === SHEET_A.id, "A's window is unchanged");
    assert(other.loadedSheet.id === SHEET_B.id, "B's window is unchanged");
  });
});

test("B's save notice survives A's late failure", function () {
  var app = boot();
  var jobA = app.start("xlsx");
  app.switchToB();
  var jobB = app.start("csv");
  app.resolve(okResponse("marker-B"), SHEET_B.id);
  return jobB.promise.then(function () {
    assert(app.notices.length === 1 && app.notices[0].filename === "Budget_B.csv", "B's notice is recorded; got " + JSON.stringify(app.notices));
    var liveToast = app.toast();
    app.resolve(failureResponse(), SHEET_A.id);
    return jobA.promise.then(function () {
      assert(app.downloads().length === 1, "A's failure adds no download");
      assert(app.notices.length === 1 && app.notices[0].filename === "Budget_B.csv", "A's failure does not enter B's save state");
      assert(app.shown.length === 0, "no failure notice is published over B");
      assert(app.toast() === liveToast, "B's visible state is untouched; got " + app.toast());
    });
  });
});

h.finish();
