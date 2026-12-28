#!/usr/bin/env node
"use strict";

/* #4789 — synchronous geolocation failures must leave a retryable UI state. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const statuses = [];
const elements = {
  weatherCity: { value: "", dataset: {}, addEventListener() {}, focus() {} },
  weatherCurrent: null,
};
const render = {
  text: (_key, fallback) => fallback,
  setStatus: (message, retry, isError) => statuses.push({ message, retry, isError }),
  clearStatus() {}, clearMatches() {}, render() {}, renderOffline() {}, renderStale() {},
  renderMatches() {}, matchLabel() { return ""; }, escapeHtml: value => String(value),
  units: () => "metric", unitLabel: () => "metric",
};
const context = {
  window: { GBWeatherRender: render, console: { debug() {} } },
  GBWeatherRender: render,
  document: {
    readyState: "complete", documentElement: { lang: "en" },
    getElementById: id => elements[id] || null, addEventListener() {},
  },
  localStorage: { getItem: () => null, setItem() {} },
  navigator: { geolocation: { getCurrentPosition() { throw new Error("blocked"); } } },
  Intl, Date, Number, String, Math, Array, Object, Promise, encodeURIComponent,
  setTimeout() { return 1; }, clearTimeout() {},
};

vm.runInNewContext(fs.readFileSync("botui/ui/suite/weather/weather.js", "utf8"), context);
elements.weatherCurrent = { innerHTML: "" };
statuses.length = 0;
context.window.GBWeather.locate();

assert.equal(statuses.length, 2, "location start and synchronous failure are both reported");
assert.equal(statuses[1].isError, true, "failure is rendered as an error state");
assert.equal(typeof statuses[1].retry, "function", "failure keeps the retry action");
assert.match(statuses[1].message, /Location unavailable/, "failure explains location is unavailable");
console.log("issue 4789 weather geolocation throw: PASS");
