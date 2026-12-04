"use strict";

var h = require("./00_harness");
var test = h.test;
var equal = h.equal;
var assert = h.assert;
var observe = h.observe;
var src = h.src;
var rustFiles = h.rustFiles;
var routeRegistrations = h.routeRegistrations;
var parseInventory = h.parseInventory;
var inventoryFiles = h.inventoryFiles;

function count(text, regex) {
  var matches = text.match(regex);
  return matches ? matches.length : 0;
}

test("[BASELINE-OBSERVE] 5,138 router Rust files, 2,521 .route( and 9 .nest( calls", function () {
  var files = rustFiles();
  var routeCalls = 0;
  var nestCalls = 0;
  var routeFiles = 0;
  files.forEach(function (rel) {
    var text = src(rel);
    routeCalls += count(text, /\.route\(/g);
    nestCalls += count(text, /\.nest\(/g);
    if (text.indexOf(".route(") >= 0) routeFiles++;
  });
  equal(files.length, 5138, "shipped router .rs file count");
  equal(routeCalls, 2521, "raw .route( call count");
  equal(nestCalls, 9, "raw .nest( call count");
  equal(routeFiles, 232, "files containing .route(");
  observe("Rust files / .route( calls / .nest( calls / router files",
    files.length + " / " + routeCalls + " / " + nestCalls + " / " + routeFiles);
});

test("[BASELINE-OBSERVE] 2,876 parsed registrations (2,842 unique method+path)", function () {
  var registrations = routeRegistrations();
  var keys = registrations.map(function (r) {
    return r.method + " " + h.canonical(r.path);
  });
  var unique = {};
  keys.forEach(function (key) { unique[key] = true; });
  equal(registrations.length, 2876, "parsed registration count");
  equal(Object.keys(unique).length, 2842, "unique method+path count");
  var sources = {};
  registrations.forEach(function (r) { sources[r.source] = true; });
  observe("parsed registrations / unique method+path / owning files",
    registrations.length + " / " + Object.keys(unique).length + " / " + Object.keys(sources).length);
});

test("[BASELINE-OBSERVE] 16 inventory files advertise 1,352 unique ApiEndpoint entries", function () {
  var files = inventoryFiles();
  var entries = parseInventory();
  var keys = entries.map(function (e) {
    return e.method + " " + h.canonical(e.path);
  });
  var unique = {};
  keys.forEach(function (key) { unique[key] = true; });
  equal(files.length, 16, "inventory source file count");
  equal(entries.length, 1352, "ApiEndpoint literal count");
  equal(Object.keys(unique).length, 1352, "unique catalog method+path count");
  observe("inventory files / catalog endpoints / unique entries",
    files.length + " / " + entries.length + " / " + Object.keys(unique).length);
});

test("[BASELINE-OBSERVE] catalog declares 11 owned NOT_IMPLEMENTED gaps", function () {
  var text = src(h.CATALOG_MOD);
  var marker = text.indexOf("NOT_IMPLEMENTED_ENDPOINTS: &[(&str, &str, &str)]");
  assert(marker >= 0, "declared-gap constant missing from api_catalog/mod.rs");
  var block = text.slice(marker, text.indexOf("];", marker) + 2);
  var strings = block.match(/"[^"]*"/g) || [];
  equal(strings.length % 3, 0, "declared gap triples");
  equal(strings.length / 3, 11, "declared gap count");
  observe("declared 501 gaps (method, path, owner)", String(strings.length / 3));
});

test("[BASELINE-OBSERVE] status field and availability filter are shipped in the LLM catalog", function () {
  var mod = src(h.CATALOG_MOD);
  var find = src(h.FIND_API);
  assert(mod.indexOf("pub enum EndpointStatus") >= 0, "EndpointStatus enum missing");
  assert(mod.indexOf("NotImplemented,") >= 0, "NotImplemented variant missing");
  assert(mod.indexOf("pub fn endpoint_status(") >= 0, "endpoint_status resolver missing");
  assert(find.indexOf("ep.is_available()") >= 0, "api.find availability filter missing");
  assert(find.indexOf(".filter(|ep| ep.is_available())") >= 0, "api.find catalog filter missing");
  observe("status enum / filter", "EndpointStatus in api_catalog/mod.rs; is_available() in find_api_entries.rs");
});
