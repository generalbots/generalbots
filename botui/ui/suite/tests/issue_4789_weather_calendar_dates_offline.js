#!/usr/bin/env node
"use strict";
/* #4789 — reject impossible forecast calendar dates instead of rolling them over. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const rendered = [];
const render = {
  text: (_key, fallback) => fallback,
  setStatus() {},
  clearStatus() {},
  clearMatches() {},
  render: data => rendered.push(data),
  renderOffline() {},
  renderStale() {},
  renderMatches() {},
  matchLabel: () => "",
  escapeHtml: value => String(value),
  units: () => "metric",
  unitLabel: () => "metric",
};
const local = new Map();
const window = { GBWeatherRender: render, console: { debug() {} } };
const document = {
  readyState: "complete",
  documentElement: { lang: "en" },
  getElementById: () => null,
  addEventListener() {},
};
const localStorage = {
  getItem: key => local.get(key) || null,
  setItem: (key, value) => local.set(key, String(value)),
};
const fetch = async () => ({
  ok: true,
  json: async () => ({
    city: "Porto",
    latitude: 41.15,
    longitude: -8.61,
    timezone: "Europe/Lisbon",
    current: { temperature_2m: 20, relative_humidity_2m: 50, weather_code: 1, wind_speed_10m: 8 },
    daily: {
      time: ["2026-02-31", "2024-02-29"],
      weather_code: [1, 0],
      temperature_2m_max: [21, 22],
      temperature_2m_min: [12, 13],
    },
  }),
});

vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../weather/weather.js"), "utf8"), {
  window, document, localStorage, fetch, GBWeatherRender: render, Intl, Date, Number, String, Math, Array, Object,
  encodeURIComponent, Promise, setTimeout, clearTimeout,
});

(async () => {
  await window.GBWeather.search("Porto");
  const days = window.GBWeather.last().daily;
  assert.strictEqual(days[0].day, "", "an impossible date must not roll into the next month");
  assert.strictEqual(days[0].accessibleDay, "", "invalid dates must not be announced as another day");
  assert.match(days[1].day, /Feb 29/, "a valid leap day remains displayable");
  assert.strictEqual(rendered.length, 1, "the forecast still renders with valid entries");
  console.log("issue 4789 weather calendar date validation: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
