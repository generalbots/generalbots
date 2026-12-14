"use strict";

// #3445 — offline contract for the Files-tab SharePoint import.
//
// The shipped suite modules run in a Node `vm`: no browser, no server and no
// network (the transport stub throws if anything tries to fetch). The test
// asserts the exact request body `routes_sharepoint_transfers.rs` validates and
// the destination key against the shared `contract.json`, which botdrive's
// `sharepoint_transfer_tests.rs` re-checks with the real `safe_id` and
// `safe_destination_key` rules. Drift on either side fails a gate.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.join(__dirname, "..");
var MODULES = path.join(SUITE_DIR, "integrations", "modules");
var FIXTURE = path.join(__dirname, "webtest-integrations-sharepoint-transfer", "contract.json");

var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  try {
    fn();
    PASS++;
  } catch (error) {
    FAIL++;
    console.error("FAIL " + name + ": " + (error && error.message));
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}

function assertEqual(actual, expected, message) {
  if (actual !== expected) {
    throw new Error((message || "value") + ": expected " + JSON.stringify(expected) +
      ", got " + JSON.stringify(actual));
  }
}

function assertJson(actual, expected, message) {
  assertEqual(JSON.stringify(actual), JSON.stringify(expected), message);
}

function element() {
  return {
    innerHTML: "",
    textContent: "",
    value: "",
    hidden: false,
    disabled: false,
    className: "",
    attributes: {},
    setAttribute: function (key, value) { this.attributes[key] = value; },
    removeAttribute: function (key) { delete this.attributes[key]; },
    appendChild: function () {}
  };
}

function loadModules() {
  var window = {};
  var sandbox = {
    window: window,
    document: {
      createElement: function () { return element(); },
      querySelector: function () { return null; }
    },
    console: console,
    Map: Map,
    Set: Set,
    Promise: Promise,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Date: Date,
    Intl: Intl,
    setTimeout: function () {},
    fetch: function () {
      throw new Error("network is not allowed in this contract test");
    }
  };
  ["01_state.js", "10_files_state.js", "10c_files_list.js", "10h_files_sharepoint.js", "10j_files_sharepoint_import.js"].forEach(function (file) {
    var full = path.join(MODULES, file);
    vm.runInNewContext(fs.readFileSync(full, "utf8"), sandbox, { filename: full });
  });
  return window.GBIntegrationsCatalog;
}

var api = loadModules();
var contract = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));

function makeFiles() {
  var root = { querySelector: function () { return null; } };
  api.createState(root);
  var files = api.filesState(root);
  files.provider = "sharepoint";
  files.sharepointSiteId = contract.request.site_id;
  files.sharepointListId = contract.request.list_id;
  files.sites = [{ id: contract.request.site_id, name: "Contoso", webUrl: "" }];
  files.sharepointLists = [{ id: contract.request.list_id, name: contract.request.list_name }];
  files.sharepointStatus = "ready";
  return { root: root, files: files };
}

api.filesDestinationTarget = function () {
  return { bucket: contract.request.destination_bucket, prefix: contract.request.destination_prefix, rootPath: "" };
};
api.filesDestinationLabel = function () {
  return contract.request.destination_bucket + "/" + contract.request.destination_prefix;
};

test("safe_id accepts every server-accepted id", function () {
  contract.safe_id.accepted.forEach(function (id) {
    assertEqual(api.filesSharepointSafeId(id), id, "accepted " + JSON.stringify(id));
  });
});

test("safe_id refuses every server-refused id", function () {
  contract.safe_id.refused.forEach(function (id) {
    assertEqual(api.filesSharepointSafeId(id), "", "refused " + JSON.stringify(id));
  });
});

test("safe_destination_key matches the server table", function () {
  contract.destination_key.forEach(function (entry) {
    var result = api.filesSharepointSafeKey(entry.prefix, entry.name);
    if (entry.key) {
      assertEqual(result.key, entry.key, "key for " + JSON.stringify(entry));
    } else {
      assertEqual(result.error, entry.error, "error for " + JSON.stringify(entry));
    }
  });
});

test("the built body is the validated request", function () {
  var made = makeFiles();
  made.files.sharepointColumns = contract.request.columns.map(function (name) {
    return { internal: name, display: name };
  });
  made.files.sharepointColumnsStatus = "ready";
  made.files.conflict = contract.request.conflict;
  var job = api.filesSharepointJob(made.root);
  assert(job, "job was built");
  assertEqual(job.name, contract.request.list_name, "job name");
  assertJson(job.body, contract.request.expected_body, "request body");
  assertEqual(job.body.destination_key, contract.request.expected_key, "destination key");
  assertEqual(job.provenance.site, "Contoso", "provenance site");
  assertEqual(job.provenance.list, contract.request.list_name, "provenance list");
  assertEqual(job.provenance.columns, contract.request.columns.length, "provenance columns");
});

test("the conflict policy is a closed vocabulary, defaulting to skip", function () {
  var made = makeFiles();
  var job = api.filesSharepointJob(made.root);
  assertEqual(job.body.conflict, "skip", "default policy");
  made.files.conflict = "overwrite";
  assertEqual(api.filesSharepointJob(made.root).body.conflict, "overwrite", "overwrite policy");
  made.files.conflict = "merge";
  assertEqual(api.filesSharepointJob(made.root).body.conflict, "skip", "unknown policy falls back");
});

test("the body omits mapping until the columns are known", function () {
  var made = makeFiles();
  var job = api.filesSharepointJob(made.root);
  assertEqual(job.body.mapping, undefined, "no mapping before columns load");
});

test("an unsafe site or list id disables the import with a reason", function () {
  var made = makeFiles();
  made.files.sharepointListId = "a/b";
  var capability = api.filesSharepointCapability(made.root);
  assertEqual(capability.enabled, false, "unsafe list disables");
  assert(capability.reason.length > 0, "reason is present");
  assertEqual(api.filesSharepointJob(made.root), null, "no job for an unsafe id");
});

test("an unsafe destination prefix is refused before the request", function () {
  var made = makeFiles();
  api.filesDestinationTarget = function () {
    return { bucket: contract.request.destination_bucket, prefix: "../etc", rootPath: "" };
  };
  var capability = api.filesSharepointCapability(made.root);
  assertEqual(capability.enabled, false, "unsafe prefix disables");
  assert(capability.reason.length > 0, "reason is present");
  assertEqual(api.filesSharepointJob(made.root), null, "no job for an unsafe path");
});

test("a list name always yields one safe CSV segment", function () {
  ["Q3 Contacts", "Q3 / Contacts", "..hidden", "  ", "a\nb", "x".repeat(260)].forEach(function (name) {
    var file = api.filesSharepointFileName(name);
    assert(/\.csv$/i.test(file), "csv extension for " + JSON.stringify(name));
    assert(file.indexOf("/") === -1 && file.indexOf("\\") === -1, "no separator in " + JSON.stringify(file));
    var key = api.filesSharepointSafeKey("imports", file);
    assert(key.key === "imports/" + file, "key accepts the generated name: " + JSON.stringify(file));
  });
  assertEqual(api.filesSharepointFileName(""), "sharepoint-list.csv", "nameless list fallback");
});

test("the fieldset shows the conflict policy and the provenance line", function () {
  var made = makeFiles();
  made.files.sharepointColumns = [{ internal: "Title", display: "Title" }];
  made.files.sharepointColumnsStatus = "ready";
  made.files.conflict = "keep_both";
  var nodes = {};
  made.root.querySelector = function (selector) {
    if (!nodes[selector]) nodes[selector] = element();
    return nodes[selector];
  };
  api.filesRenderSharepoint(made.root);
  assertEqual(nodes["[data-files-sharepoint-fields]"].hidden, false, "fieldset is visible");
  assertEqual(nodes["[data-files-conflict]"].value, "keep_both", "policy select is synced");
  var provenance = nodes["[data-files-sharepoint-provenance]"].textContent;
  assert(provenance.indexOf("Contoso") !== -1, "provenance names the site");
  assert(provenance.indexOf(contract.request.list_name) !== -1, "provenance names the list");
  assert(provenance.indexOf("1 columns") !== -1, "provenance counts the columns");
});

test("every typed SharePoint failure has actionable text", function () {
  var codes = [
    "not_connected",
    "not_configured",
    "provider_denied",
    "invalid_mapping",
    "path_refused",
    "too_large",
    "version_conflict"
  ];
  var seen = {};
  codes.forEach(function (code) {
    var message = api.filesErrorMessage({ code: code });
    assert(message && message.length > 0, code + " has text");
    assert(message !== "The request failed.", code + " is not the generic fallback");
    assert(!seen[message], code + " has distinct text");
    seen[message] = true;
  });
});

test("a mapping refusal names the fields the server rejected", function () {
  var message = api.filesSharepointFailure({
    code: "invalid_mapping",
    body: { errors: [{ field: "Owner", code: "unknown_column" }, { field: "Status" }] }
  });
  assert(message.indexOf("Owner") !== -1, "Owner is named");
  assert(message.indexOf("Status") !== -1, "Status is named");
  assert(message.indexOf("column mapping") !== -1, "typed mapping text is included");
});

console.log("integrations_sharepoint_transfer: " + PASS + " passed, " + FAIL + " failed");
process.exit(FAIL === 0 ? 0 : 1);
