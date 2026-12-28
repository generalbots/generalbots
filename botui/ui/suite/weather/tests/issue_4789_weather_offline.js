#!/usr/bin/env node
"use strict";

/*
 * #4789 — Weather MVP offline contract: deterministic fixture payloads,
 * sample-location helper, fixture-labelled UI and localized keys.
 * Run: node botui/ui/suite/weather/tests/issue_4789_weather_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const APP = path.resolve(__dirname, "..");
const ROOT = path.resolve(APP, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const json = (rel) => JSON.parse(read(rel));

const forecast = json("botui/ui/suite/weather/fixtures/sample-forecast.json");
const hourly = json("botui/ui/suite/weather/fixtures/sample-hourly.json");
const geolocation = json("botui/ui/suite/weather/fixtures/sample-geolocation.json");

assert.strictEqual(forecast.fixture, true);
assert.strictEqual(forecast.source, "sample-fixture");
assert.strictEqual(forecast.timezone, "America/Sao_Paulo");
assert.strictEqual(forecast.daily.time.length, 7);
for (const key of ["weather_code", "temperature_2m_max", "temperature_2m_min"]) {
  assert.strictEqual(forecast.daily[key].length, 7, `daily ${key}`);
}
assert.ok(Number.isFinite(forecast.current.temperature_2m));
assert.ok(Number.isFinite(forecast.current.wind_speed_10m));

assert.strictEqual(hourly.fixture, true);
assert.strictEqual(hourly.hourly.time.length, 24 * 9);
for (const key of ["temperature_2m", "precipitation_probability", "wind_speed_10m"]) {
  assert.strictEqual(hourly.hourly[key].length, hourly.hourly.time.length, `hourly ${key}`);
}
for (let i = 1; i < hourly.hourly.time.length; i += 1) {
  assert.ok(hourly.hourly.time[i] > hourly.hourly.time[i - 1], "hourly timestamps increase");
}
assert.strictEqual(geolocation.city, "São Paulo");
assert.ok(Number.isFinite(geolocation.latitude) && Number.isFinite(geolocation.longitude));

for (const [name, raw] of [
  ["forecast", read("botui/ui/suite/weather/fixtures/sample-forecast.json")],
  ["hourly", read("botui/ui/suite/weather/fixtures/sample-hourly.json")],
  ["geolocation", read("botui/ui/suite/weather/fixtures/sample-geolocation.json")],
]) {
  for (const forbidden of ["http://", "https://", "password", "secret", "token", "@"]) {
    assert.ok(!raw.toLowerCase().includes(forbidden), `${name} fixture has no ${forbidden}`);
  }
}

const html = read("botui/ui/suite/weather/weather.html");
assert.ok(html.includes('id="weatherLocate"'));
assert.ok(html.includes('data-i18n="weather-use-location"'));
assert.ok(html.includes("/suite/weather/modules/02_location.js"));
assert.ok(html.includes("/suite/weather/modules/01_hourly.js"));

const weatherJs = read("botui/ui/suite/weather/weather.js");
for (const token of [
  "function fixtureRequested()",
  "const request = { city: label };",
  "if (btn) btn.addEventListener(\"click\", doSearch);",
  "function useMyLocation()",
  "function useFixtureLocation()",
  "/suite/weather/fixtures/sample-forecast.json",
  "weather-fixture-location",
]) {
  assert.ok(weatherJs.includes(token), `weather.js keeps ${token}`);
}

const renderJs = read("botui/ui/suite/weather/weather-render.js");
assert.ok(renderJs.includes("weather-fixture-notice"));
assert.ok(renderJs.includes("if (d.fixture)"));
assert.ok(renderJs.includes('box.className = "weather-empty weather-offline"'));

const hourlyJs = read("botui/ui/suite/weather/modules/01_hourly.js");
assert.ok(hourlyJs.includes('data.fixture ? "gb-weather-hourly-fixture" : "gb-weather-hourly"'));
assert.ok(hourlyJs.includes("localStorage.getItem(cacheKey(data))"));
assert.ok(hourlyJs.includes("localStorage.setItem(cacheKey(data),"));
assert.ok(hourlyJs.includes("&fixture=1"));
assert.ok(hourlyJs.includes("/suite/weather/fixtures/sample-hourly.json"));

const locationSource = read("botui/ui/suite/weather/modules/02_location.js");
const sandbox = {
  window: { GB_WEATHER_FIXTURE: false, location: { search: "?fixture=1" } },
  fetch: async (url) => {
    assert.strictEqual(url, "/suite/weather/fixtures/sample-geolocation.json");
    return { ok: true, status: 200, json: async () => geolocation };
  },
  Number: Number,
  String: String,
  Error: Error,
};
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(locationSource, sandbox);
const helper = sandbox.window.GBWeatherLocation;
assert.ok(helper.fixtureRequested("?fixture=1"));
assert.ok(helper.fixtureRequested("?a=1&fixture=1&b=2"));
assert.ok(!helper.fixtureRequested("?fixture=0"));
assert.strictEqual(helper.SAMPLE_CITY, "São Paulo");

(async () => {
  const coords = await helper.loadGeolocation();
  const calls = [];
  const storage = new Map([["gb-weather-city", "Original"]]);
  let deviceRequests = 0;
  const render = {
    text: (_, fallback) => fallback, setStatus() {}, clearStatus() {},
    clearMatches() {}, render() {}, renderOffline() {}, renderStale() {},
  };
  const page = {
    window: { GBWeatherLocation: helper, __GB_COOKIE_SESSION__: true },
    GBWeatherRender: render,
    document: { readyState: "loading", addEventListener() {}, getElementById: () => ({ value: "" }) },
    navigator: { geolocation: { getCurrentPosition() { deviceRequests++; } } },
    localStorage: { setItem: (key, value) => storage.set(key, value), getItem: key => storage.get(key) },
    fetch: async url => {
      calls.push(url);
      return { ok: true, json: async () => ({ ...forecast, city: "Recife" }) };
    },
  };
  vm.runInNewContext(weatherJs, page);
  await page.window.GBWeather.search("Recife");
  assert.strictEqual(storage.get("gb-weather-city"), "Original");
  assert.strictEqual(storage.get("gb-weather-city-fixture"), "Recife");
  page.window.GBWeather.locate();
  await new Promise(resolve => setImmediate(resolve));
  assert.strictEqual(deviceRequests, 0);
  assert.strictEqual(calls.length, 2);
  assert.ok(calls.every(url => url.startsWith("/api/weather?") && url.includes("fixture=1")));
  assert.ok(calls[1].includes("lat=" + coords.latitude));
  calls.length = 0;
  page.fetch = async url => { calls.push(url); throw new Error("offline"); };
  await page.window.GBWeather.search("Recife");
  assert.strictEqual(calls.length, 2);
  assert.ok(calls.every(url => url.startsWith("/")), "failed fixtures stay local");
  assert.strictEqual(coords.latitude, geolocation.latitude);
  assert.strictEqual(coords.longitude, geolocation.longitude);
  assert.strictEqual(coords.city, "São Paulo");
  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = read(`botlib/locales/${locale}/weather.ftl`);
    for (const key of [
      "weather-use-location =",
      "weather-fixture-location =",
      "weather-fixture-notice =",
    ]) {
      assert.ok(catalog.includes(key), `${locale} has ${key}`);
    }
  }
  console.log("issue 4789 Weather MVP offline fixture/UI/locales: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
