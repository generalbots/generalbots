#!/usr/bin/env node
"use strict";
/* #4789 — HTTP failures from the city geocoder must not be parsed as results. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/weather/weather.js", "utf8");
const start = source.indexOf("  function geocodeCity(city) {");
const end = source.indexOf("\n\n  let discoverGeneration", start);
assert.ok(start >= 0 && end > start, "city geocoding helper remains isolated");

let response;
let jsonCalls = 0;
let requestUrl = "";
const context = {
  encodeURIComponent,
  fetch(url) {
    requestUrl = url;
    return Promise.resolve(response);
  },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.geocodeCity = geocodeCity;", context);

(async () => {
  response = { ok: false, status: 503, json: async () => { jsonCalls += 1; return { results: [] }; } };
  await assert.rejects(context.geocodeCity("Porto"), /weather geocoding provider 503/);
  assert.equal(jsonCalls, 0, "an HTTP error is rejected before parsing its body as a city list");
  assert.match(requestUrl, /name=Porto/);

  response = { ok: true, json: async () => ({ results: [{ name: "Porto" }] }) };
  const result = await context.geocodeCity("Porto");
  assert.equal(result.results[0].name, "Porto", "successful geocoder results remain available");
  assert.equal(jsonCalls, 0);
  console.log("issue 4789 Weather geocoder HTTP status: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
