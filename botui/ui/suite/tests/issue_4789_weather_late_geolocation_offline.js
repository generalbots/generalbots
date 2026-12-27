#!/usr/bin/env node
"use strict";
/* #4789 — a late geolocation success cannot override the timeout fallback. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let onLocationSuccess;
let onTimeout;
let forecastRequests = 0;
const elements = {
  weatherCity: { value: "", dataset: {}, addEventListener() {}, focus() {}, placeholder: "" },
  weatherGo: { addEventListener() {} },
  weatherSavedPlaces: { value: "", innerHTML: "", addEventListener() {}, appendChild() {} },
  weatherSavePlace: { addEventListener() {} },
  weatherUnit: { value: "metric", addEventListener() {} },
  weatherCurrent: { innerHTML: "" },
};
const render = {
  text: (_key, fallback) => fallback,
  setStatus() {}, clearStatus() {}, clearMatches() {}, render() {},
  renderOffline() {}, renderStale() {}, renderMatches() {}, matchLabel() { return ""; },
  escapeHtml: value => String(value), units: () => "metric", unitLabel: () => "metric",
};
const window = { GBWeatherRender: render, console: { debug() {} } };
const document = {
  readyState: "complete", documentElement: { lang: "en" },
  getElementById: id => elements[id] || null,
  createElement: () => ({ value: "", textContent: "" }),
  addEventListener() {},
};
const localStorage = { getItem: () => null, setItem() {}, removeItem() {} };
const navigator = { geolocation: { getCurrentPosition(success) { onLocationSuccess = success; } } };
const fetch = async () => { forecastRequests++; return { ok: true, json: async () => ({}) }; };

vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../weather/weather.js"), "utf8"), {
  window, document, localStorage, navigator, fetch, GBWeatherRender: render, Intl, Date,
  Number, String, Math, Array, Object, encodeURIComponent, Promise,
  setTimeout(callback) { onTimeout = callback; return 1; }, clearTimeout() {},
});

onTimeout();
onLocationSuccess({ coords: { latitude: 41.15, longitude: -8.61 } });
setImmediate(() => {
  assert.strictEqual(forecastRequests, 0, "a timed-out location callback cannot start a late forecast");
  console.log("issue 4789 late geolocation timeout: PASS");
});
