"use strict";

/*
 * #3548 — offline contract for keeping a forecast tied to the place it came
 * from. The shipped weather modules run in a DOM sandbox with a memory cache:
 *   - a failed search for another city never relabels the cached figures;
 *   - Retry targets the city the user asked for, not the cached one;
 *   - denied geolocation shows a manual search prompt with no invented data;
 *   - a manual search then renders real requested values.
 *
 * Run: node botui/tests/issue_3548_weather_place.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
const IDS = ["weatherCity", "weatherGo", "weatherStatus", "weatherCurrent", "weatherForecast"];

function textOf(element) {
  return (element.textContent || "") + " " + (element.innerHTML || "") + " " +
    (element.children || []).map((child) => textOf(child)).join(" ");
}

function bootWeather(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "complete" });
  IDS.forEach((id) => document.register(id));
  if (opts.ids) {
    Object.keys(opts.ids).forEach((id) => {
      const node = document.getElementById(id);
      if (node) node.value = opts.ids[id];
    });
  }
  const storage = opts.storage || dom.memoryStorage();
  const calls = [];
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {}, debug() {} },
    localStorage: storage,
    JSON,
    Date,
    Number,
    Array,
    Object,
    String,
    Math,
    setTimeout(callback) { if (callback) callback(); return 0; },
    clearTimeout() {},
    gbStoreGet(key) {
      const raw = storage.getItem(key);
      if (!raw) return null;
      try { return JSON.parse(raw); } catch (error) { return null; }
    },
    gbFormatDate: () => "Mon",
    gbFormatTime: () => "10:00",
    gbT(key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    navigator: opts.navigator || {
      geolocation: {
        getCurrentPosition(success, failure) {
          if (failure) failure({ code: 1, message: "denied" });
        },
      },
    },
    fetch(url, init) {
      calls.push({ url: String(url), init: init || {} });
      const route = String(url);
      if (route.indexOf("/api/weather?") === 0) {
        if (opts.weatherFails) {
          return Promise.resolve({
            ok: false,
            status: 503,
            json: async () => ({ error: "weather_unavailable" }),
          });
        }
        const query = new URLSearchParams(route.slice(route.indexOf("?") + 1));
        return Promise.resolve({
          ok: true,
          status: 200,
          json: async () => ({
            city: query.get("city") || "Current location",
            current: {
              temperature_2m: 28,
              relative_humidity_2m: 70,
              weather_code: 0,
              wind_speed_10m: 11,
            },
            daily: {
              time: ["2026-12-14"],
              weather_code: [0],
              temperature_2m_max: [30],
              temperature_2m_min: [24],
            },
          }),
        });
      }
      if (route.indexOf("geocoding-api.open-meteo.com") !== -1) {
        return Promise.resolve({ ok: true, json: async () => ({ results: [] }) });
      }
      if (route.indexOf("/api/user/profile") === 0) {
        return Promise.resolve({ ok: true, text: async () => "" });
      }
      return Promise.resolve({ ok: true, status: 200, json: async () => ({}) });
    },
  };
  sandbox.window = sandbox;
  const realContext = vm.createContext(sandbox);
  dom.runIn(realContext, "weather/weather-render.js");
  dom.runIn(realContext, "weather/weather.js");
  return { sandbox, document, storage, calls, context: realContext };
}

async function failedSearchNeverRelabelsCache() {
  const storage = dom.memoryStorage();
  storage.setItem("gb-weather-cache", JSON.stringify({
    city: "Lisbon", temp: 22, desc: "Sunny", emoji: "☀️",
    humidity: 55, wind: 14, updated: 1000, daily: [],
  }));
  storage.setItem("gb-weather-city", "Lisbon");
  const app = bootWeather({ storage, weatherFails: true });
  const current = app.document.getElementById("weatherCurrent");
  assert(/Lisbon/.test(current.innerHTML), "the cached forecast starts under its own place");
  assert(!/Porto/.test(current.innerHTML), "the cached forecast is not labelled with the new search");

  await app.sandbox.GBWeather.search("Porto");
  await dom.flush();
  assert(/Lisbon/.test(current.innerHTML), "a failed search keeps the confirmed forecast visible");
  assert(!/Porto/.test(current.innerHTML), "the failed city never becomes the label over old figures");
  const status = app.document.getElementById("weatherStatus");
  const statusText = textOf(status);
  assert(/Porto/.test(statusText), "the status names the city that failed");
  assert(/Lisbon/.test(statusText), "the status names the city whose figures are still shown");
  const retry = status.children.filter((child) => child.tagName === "BUTTON")[0];
  assert(retry, "the failed search offers Retry");

  const before = app.calls.length;
  retry.click();
  await dom.flush();
  const retried = app.calls.slice(before).filter((call) => call.url.indexOf("/api/weather?") === 0);
  assert(retried.length > 0, "Retry performs another request");
  assert(/[?&]city=Porto(&|$)/.test(retried[0].url), "Retry targets the requested city, not the cached one");
  assert.strictEqual(storage.getItem("gb-weather-city"), "Lisbon",
    "a failed search never overwrites the saved place");
}

async function offlineWithoutCacheInventsNothing() {
  const app = bootWeather({ storage: dom.memoryStorage(), weatherFails: true });
  await app.sandbox.GBWeather.search("Atlantis");
  await dom.flush();
  const current = app.document.getElementById("weatherCurrent");
  assert(/Weather is offline and no saved data exists/.test(textOf(current)),
    "an offline search without cache shows the offline state");
  assert(!/weather-temp/.test(current.innerHTML), "no temperature block is invented");
  assert(!/weather-city/.test(current.innerHTML), "no place label is invented");
}

async function deniedGeolocationThenManualSearch() {
  const storage = dom.memoryStorage();
  const app = bootWeather({ storage });
  const current = app.document.getElementById("weatherCurrent");
  const input = app.document.getElementById("weatherCity");
  assert(/Search for a city/.test(textOf(current)),
    "denied geolocation shows the manual search prompt");
  assert(!/weather-temp/.test(current.innerHTML) && !/weather-city/.test(current.innerHTML),
    "the denied prompt contains no invented conditions");
  assert.strictEqual(input.focused, true, "the manual search field receives focus");

  input.value = "Recife";
  app.document.getElementById("weatherGo").click();
  await dom.flush();
  const weatherCall = app.calls.filter((call) => call.url.indexOf("/api/weather?") === 0).pop();
  assert(weatherCall, "a manual search reaches the weather endpoint");
  assert(/[?&]city=Recife(&|$)/.test(weatherCall.url), "the manual search requests the typed city");
  assert(/Recife/.test(current.innerHTML), "the requested place is rendered after a manual search");
  assert(/28°C/.test(current.innerHTML), "the requested current temperature is rendered");
  assert(/30°/.test(app.document.getElementById("weatherForecast").innerHTML),
    "the requested daily high is rendered");
  assert.strictEqual(storage.getItem("gb-weather-city"), "Recife", "the successful manual search saves the place");
}

function unitsAndFreshnessResidual() {
  const render = fs.readFileSync(path.join(SUITE, "weather/weather-render.js"), "utf8");
  const html = fs.readFileSync(path.join(SUITE, "weather/weather.html"), "utf8");
  const js = fs.readFileSync(path.join(SUITE, "weather/weather.js"), "utf8");
  assert(render.indexOf("+ \"\\u00b0C\"") !== -1, "the renderer currently hardcodes Celsius");
  assert(render.indexOf("+ \" km/h\"") !== -1, "the renderer currently hardcodes km/h");
  assert(html.indexOf("weatherUnit") === -1 && html.indexOf("weather-unit") === -1,
    "there is no unit switch in the weather markup");
  assert(js.indexOf("count=1") !== -1, "geocoding still asks for a single match");
}

async function main() {
  await failedSearchNeverRelabelsCache();
  await offlineWithoutCacheInventsNothing();
  await deniedGeolocationThenManualSearch();
  unitsAndFreshnessResidual();
  console.log("issue #3548 offline: PASS (cache stays with its place, Retry targets the request, denied geolocation -> manual search)");
  console.log("issue #3548 residual: no selected-place/observation/units/freshness header, no unit switch (Celsius and km/h are hardcoded), no ambiguous-match list, and no GBEntityChat handoff.");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
