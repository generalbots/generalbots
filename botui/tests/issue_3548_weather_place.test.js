"use strict";

/*
 * #3548 — offline contract for the weather place header, unit switch and
 * ambiguous-place chooser, on top of the earlier cache/retry guarantees.
 *
 * The shipped weather modules run in a DOM sandbox with a memory cache:
 *   - a failed search for another city never relabels the cached figures;
 *   - Retry targets the city the user asked for, not the cached one;
 *   - the header names the place, observation time, units and freshness;
 *   - switching units re-renders every current and daily reading;
 *   - a search matching several places asks before showing anything.
 *
 * Run: node botui/tests/issue_3548_weather_place.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
const IDS = [
  "weatherCity", "weatherGo", "weatherStatus", "weatherCurrent", "weatherForecast",
  "weatherMeta", "weatherUnit", "weatherMatches", "weatherChat",
];

function textOf(element) {
  return (element.textContent || "") + " " + (element.innerHTML || "") + " " +
    (element.children || []).map((child) => textOf(child)).join(" ");
}

function bootWeather(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "complete" });
  IDS.forEach((id) => document.register(id));
  const unit = document.getElementById("weatherUnit");
  unit.value = "metric";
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
        return Promise.resolve({ ok: true, json: async () => ({ results: opts.geoResults || [] }) });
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
  assert.strictEqual(app.document.getElementById("weatherMeta").innerHTML, "",
    "an offline state leaves no stale place header");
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
  assert(/30°C/.test(app.document.getElementById("weatherForecast").innerHTML),
    "the requested daily high is rendered");
  assert.strictEqual(storage.getItem("gb-weather-city"), "Recife", "the successful manual search saves the place");
}

async function unitSwitchUpdatesEveryReading() {
  const storage = dom.memoryStorage();
  const app = bootWeather({ storage });
  app.document.getElementById("weatherCity").value = "Recife";
  app.document.getElementById("weatherGo").click();
  await dom.flush();

  const current = app.document.getElementById("weatherCurrent");
  const forecast = app.document.getElementById("weatherForecast");
  const meta = app.document.getElementById("weatherMeta");
  assert(/28°C/.test(current.innerHTML), "metric is the default unit");
  assert(/11 km\/h/.test(current.innerHTML), "wind is shown in km/h by default");
  assert(/24°C/.test(forecast.innerHTML) && /30°C/.test(forecast.innerHTML),
    "daily readings use the same unit");
  assert(/°C, km\/h/.test(textOf(meta)), "the header names the active unit");

  const select = app.document.getElementById("weatherUnit");
  select.value = "imperial";
  select.dispatchEvent({ type: "change", target: select, preventDefault() {} });
  await dom.flush();

  assert(/82°F/.test(current.innerHTML), "switching units converts the current temperature");
  assert(/7 mph/.test(current.innerHTML), "switching units converts the wind speed");
  assert(/75°F/.test(forecast.innerHTML) && /86°F/.test(forecast.innerHTML),
    "switching units converts every daily reading");
  assert(/°F, mph/.test(textOf(meta)), "the header follows the unit switch");
  assert.strictEqual(storage.getItem("gb-weather-units"), "imperial", "the unit preference is stored");
  const cached = JSON.parse(storage.getItem("gb-weather-cache"));
  assert.strictEqual(cached.temp, 28, "the cached record keeps its metric value");
  assert.strictEqual(cached.wind, 11, "the cached wind keeps its metric value");
}

async function headerNamesPlaceObservationUnitsFreshness() {
  const app = bootWeather({ storage: dom.memoryStorage() });
  app.document.getElementById("weatherCity").value = "Recife";
  app.document.getElementById("weatherGo").click();
  await dom.flush();
  const header = textOf(app.document.getElementById("weatherMeta"));
  assert(/Recife/.test(header), "the header names the selected place");
  assert(/Observed 10:00/.test(header), "the header names the observation time");
  assert(/°C, km\/h/.test(header), "the header names the units");
  assert(/Updated just now ago|Updated just now|just now/.test(header),
    "the header names the freshness");
}

async function ambiguousPlaceAsksBeforeShowingFigures() {
  const storage = dom.memoryStorage();
  storage.setItem("gb-weather-cache", JSON.stringify({
    city: "Lisbon", temp: 22, desc: "Sunny", emoji: "☀️",
    humidity: 55, wind: 14, updated: 1000, daily: [],
  }));
  storage.setItem("gb-weather-city", "Lisbon");
  const app = bootWeather({
    storage,
    weatherFails: true,
    geoResults: [
      { name: "Springfield", admin1: "Illinois", country: "United States", latitude: 39.8, longitude: -89.6 },
      { name: "Springfield", admin1: "Missouri", country: "United States", latitude: 37.2, longitude: -93.3 },
    ],
  });
  await app.sandbox.GBWeather.search("Springfield");
  await dom.flush();

  const matches = app.document.getElementById("weatherMatches");
  assert.strictEqual(matches.hidden, false, "an ambiguous search reveals the chooser");
  const buttons = matches.children.filter((child) => child.tagName === "BUTTON");
  assert.strictEqual(buttons.length, 2, "every candidate place is offered");
  assert(/Illinois/.test(buttons[0].textContent) && /Missouri/.test(buttons[1].textContent),
    "each candidate is distinguished by region");
  const current = app.document.getElementById("weatherCurrent");
  assert(/Lisbon/.test(current.innerHTML) && !/Springfield/.test(current.innerHTML),
    "the cached place keeps its own label while the user chooses");
  assert.strictEqual(storage.getItem("gb-weather-city"), "Lisbon",
    "an ambiguous search does not overwrite the saved place");

  const before = app.calls.length;
  buttons[1].click();
  await dom.flush();
  const retried = app.calls.slice(before).filter((call) => call.url.indexOf("/api/weather?") === 0);
  assert(retried.length > 0, "choosing a candidate retries the search");
  assert(decodeURIComponent(retried[0].url).indexOf("city=Springfield, Missouri, United States") !== -1,
    "the retry targets the chosen place, including its region");
}

function sourceContract() {
  const render = fs.readFileSync(path.join(SUITE, "weather/weather-render.js"), "utf8");
  const html = fs.readFileSync(path.join(SUITE, "weather/weather.html"), "utf8");
  const js = fs.readFileSync(path.join(SUITE, "weather/weather.js"), "utf8");
  const chat = fs.readFileSync(path.join(SUITE, "weather/weather-chat.js"), "utf8");

  assert(render.indexOf("Math.round(n * 9 / 5 + 32)") !== -1,
    "the renderer converts Celsius to Fahrenheit");
  assert(render.indexOf("n * 0.621371") !== -1, "the renderer converts km/h to mph");
  assert(render.indexOf("weather-updated-ago") !== -1, "the header is translated");
  assert(render.indexOf("renderMatches") !== -1, "the renderer owns the chooser");
  assert(html.indexOf('id="weatherUnit"') !== -1, "markup exposes the unit switch");
  assert(html.indexOf('id="weatherMeta"') !== -1, "markup exposes the place header");
  assert(html.indexOf('id="weatherMatches"') !== -1, "markup exposes the ambiguous-match list");
  assert(html.indexOf("/suite/js/entity-chat.js") !== -1, "the app loads the shared Chat panel");
  assert(js.indexOf("count=5") !== -1, "geocoding asks for several matches");
  assert(js.indexOf("UNITS_KEY") !== -1 && js.indexOf("setUnits") !== -1,
    "the unit preference is part of the module");
  assert(chat.indexOf("window.GBEntityChat.attach") !== -1, "the Chat handoff uses the shared panel");
  assert(!/latitude|longitude|city/i.test(chat.replace(/weather-chat-question/g, "")),
    "the Chat context carries no place or coordinates");
}

async function main() {
  await failedSearchNeverRelabelsCache();
  await offlineWithoutCacheInventsNothing();
  await deniedGeolocationThenManualSearch();
  await unitSwitchUpdatesEveryReading();
  await headerNamesPlaceObservationUnitsFreshness();
  await ambiguousPlaceAsksBeforeShowingFigures();
  sourceContract();
  console.log("issue #3548 offline: PASS (place/observation/units/freshness header, unit switch, ambiguous-place chooser, cache stays with its place)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
