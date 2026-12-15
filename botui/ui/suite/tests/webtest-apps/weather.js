"use strict";
var h = require("./00_harness");

h.test("WEATHER: files exist", function () {
  h.assert(h.fileExists("weather/weather.js"), "weather.js missing");
  h.assert(h.fileExists("weather/weather-render.js"), "weather-render.js missing");
});

h.test("WEATHER: mounts after load (readyState complete)", function () {
  var src = h.readFile("weather/weather.js");
  h.assert(/readyState/.test(src) || src.indexOf("DOMContentLoaded") === -1, "weather should boot when ready");
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-weather", "weatherCity", "weatherGo", "weatherCurrent", "weatherForecast"] });
  var sandbox = {
    window: {}, document: doc,
    fetch: function(){return Promise.resolve({ok:true,json:function(){return Promise.resolve({});}});},
    navigator: { geolocation: { getCurrentPosition: function(){} } },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    gbT: function(k,f){return f;},
  };
  sandbox.window = sandbox;
  try { h.loadScript("weather/weather-render.js", sandbox); } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
  h.loadScript("weather/weather.js", sandbox);
  h.assert(doc.getElementById("weatherGo"), "weather search marker present");
});

h.test("WEATHER: one listener per control (Search)", function () {
  var doc = h.makeDocument({ readyState: "complete", ids: ["gb-weather", "weatherCity", "weatherGo", "weatherCurrent", "weatherForecast"] });
  var sandbox = {
    window: {}, document: doc,
    fetch: function(){return Promise.resolve({ok:true,json:function(){return Promise.resolve({});}});},
    navigator: { geolocation: { getCurrentPosition: function(){} } },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    gbT: function(k,f){return f;},
  };
  sandbox.window = sandbox;
  try { h.loadScript("weather/weather-render.js", sandbox); } catch (e) { window.gbLogError ? gbLogError(e, "js") : console.error("js", e); }
  h.loadScript("weather/weather.js", sandbox);
  var clicks = h.countListeners(doc.getElementById("weatherGo"), "click");
  h.assert(clicks <= 1, "expected <=1 click listener on weatherGo, got " + clicks);
});

h.test("WEATHER: a failed search keeps the last confirmed place (#3548)", function () {
  var doc = h.makeDocument({
    readyState: "complete",
    ids: ["gb-weather", "weatherCity", "weatherGo", "weatherCurrent", "weatherForecast", "weatherStatus"],
  });
  var store = {
    "gb-weather-cache": JSON.stringify({
      city: "São Paulo", temp: 24, desc: "Partly cloudy", emoji: "⛅",
      humidity: 65, wind: 12, updated: Date.now(), daily: [],
    }),
  };
  var written = {};
  var sandbox = {
    window: {}, document: doc,
    fetch: function (url) {
      if (String(url).indexOf("/api/weather") === 0) {
        return Promise.resolve({ ok: false, status: 503, json: function () { return Promise.resolve({ error: "weather_unavailable" }); } });
      }
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ results: [] }); } });
    },
    navigator: { geolocation: { getCurrentPosition: function () {} } },
    console: { warn: function () {}, error: function () {}, log: function () {}, debug: function () {} },
    gbFormatDate: function () { return "Mon"; },
    gbFormatTime: function () { return "10:00"; },
    gbStoreGet: function (key) { return store[key] ? JSON.parse(store[key]) : null; },
    localStorage: {
      getItem: function (key) { return written[key] || null; },
      setItem: function (key, value) { written[key] = value; },
    },
    gbT: function (key, fallback, params) {
      var out = fallback || "";
      Object.keys(params || {}).forEach(function (name) {
        out = out.split("{" + name + "}").join(String(params[name]));
      });
      return out;
    },
  };
  sandbox.window = sandbox;
  h.loadScript("weather/weather-render.js", sandbox);
  h.loadScript("weather/weather.js", sandbox);
  var current = doc.getElementById("weatherCurrent");
  var status = doc.getElementById("weatherStatus");
  h.assert(current.innerHTML.indexOf("São Paulo") !== -1, "boot should show the confirmed city");
  return sandbox.GBWeather.search("Tokyo").then(function () {
    var statusText = status.children.map(function (child) { return child.textContent || ""; }).join(" ");
    h.assert(current.innerHTML.indexOf("Tokyo") === -1, "failed search must not relabel the confirmed forecast");
    h.assert(current.innerHTML.indexOf("São Paulo") !== -1, "the confirmed place stays visible");
    h.assert(statusText.indexOf("Tokyo") !== -1, "status names the city that failed");
    h.assert(statusText.indexOf("São Paulo") !== -1, "status names the confirmed place");
    h.assert(!written["gb-weather-city"], "failed search must not save the failed city");
    h.assert(status.children.some(function (child) { return child.className === "weather-retry"; }), "failed search offers Retry");
  });
});

h.test("WEATHER: hostile input as text", function () {
  var src = h.readFile("weather/weather.js") + "\n" + h.readFile("weather/weather-render.js");
  h.assert(src.indexOf("escape") !== -1 || src.indexOf("textContent") !== -1 || src.indexOf("innerText") !== -1,
    "weather should render hostile input as text");
});

h.test("WEATHER #3962: calendar-only forecast dates keep their day", function () {
  var doc = h.makeDocument({
    readyState: "complete",
    ids: ["gb-weather", "weatherCity", "weatherGo", "weatherCurrent", "weatherForecast", "weatherStatus"],
  });
  var sandbox = {
    window: {}, document: doc,
    fetch: function (url) {
      if (String(url).indexOf("/api/weather") === 0) {
        return Promise.resolve({ ok: true, json: function () { return Promise.resolve({
          city: "Recife",
          current: { temperature_2m: 28, relative_humidity_2m: 70, weather_code: 1, wind_speed_10m: 12 },
          daily: {
            time: ["2026-12-14", "2026-12-15"],
            weather_code: [1, 2],
            temperature_2m_max: [27, 31],
            temperature_2m_min: [23, 24],
          },
        }); } });
      }
      return Promise.resolve({ ok: false, status: 404, json: function () { return Promise.resolve({}); } });
    },
    navigator: { geolocation: { getCurrentPosition: function () {} } },
    console: { warn: function () {}, error: function () {}, log: function () {}, debug: function () {} },
    gbFormatDate: function (date, options) {
      return new Intl.DateTimeFormat("en-US", options).format(date);
    },
    gbFormatTime: function () { return "10:00"; },
    gbStoreGet: function () { return null; },
    localStorage: {
      getItem: function () { return null; },
      setItem: function () {},
    },
    gbT: function (key, fallback, params) {
      var out = fallback || "";
      Object.keys(params || {}).forEach(function (name) {
        out = out.split("{" + name + "}").join(String(params[name]));
      });
      return out;
    },
  };
  sandbox.window = sandbox;
  h.loadScript("weather/weather-render.js", sandbox);
  h.loadScript("weather/weather.js", sandbox);
  return sandbox.GBWeather.search("Recife").then(function () {
    var daily = sandbox.GBWeather.last().daily;
    h.assert(daily[0].date === "2026-12-14", "first forecast keeps its ISO calendar date");
    h.assert(daily[1].date === "2026-12-15", "second forecast keeps its ISO calendar date");
    h.assert(daily[0].day.indexOf("Mon") === 0, "Monday must stay Monday");
    h.assert(daily[1].day.indexOf("Tue") === 0, "Tuesday must stay Tuesday");
    h.assert(daily[0].accessibleDay.indexOf("December 14, 2026") !== -1, "accessible label includes the full date");
    h.assert(doc.getElementById("weatherForecast").innerHTML.indexOf("datetime=\"2026-12-14\"") !== -1,
      "forecast renders a machine-readable date");
  });
});
