#!/usr/bin/env node
"use strict";

/* #4789 — current Weather data must expose a copyable summary even when the
   hourly disclosure has not been opened. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

class Node {
  constructor(tag) {
    this.tagName = tag;
    this.children = [];
    this.attributes = {};
    this.className = "";
    this.innerHTML = "";
    this.hidden = false;
    this.value = "";
    this.listeners = {};
  }
  append(...children) { this.children.push(...children); }
  appendChild(child) { this.children.push(child); return child; }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  addEventListener(name, callback) { this.listeners[name] = callback; }
  querySelectorAll() { return []; }
  focus() {}
  select() {}
}

const current = new Node("div");
const forecast = new Node("div");
const meta = new Node("div");
const nodes = { weatherCurrent: current, weatherForecast: forecast, weatherMeta: meta };
const copied = [];
const window = { GBIcons: null, GBWeatherHourly: null };
const document = {
  documentElement: { lang: "en" },
  getElementById(id) { return nodes[id] || null; },
  createElement(tag) { return new Node(tag); },
};
const context = {
  window,
  document,
  localStorage: { getItem() { return null; } },
  navigator: { clipboard: { writeText(value) { copied.push(value); return Promise.resolve(); } } },
  gbFormatTime() { return "10:00"; },
  Date,
  Number,
  String,
  Math,
  Set,
  WeakMap,
  Promise,
};
vm.runInNewContext(
  fs.readFileSync("botui/ui/suite/weather/weather-render.js", "utf8"),
  context
);

(async () => {
  const data = {
    city: "São Paulo",
    desc: "Partly cloudy",
    temp: 27,
    humidity: 68,
    wind: 11,
    updated: 0,
    fixture: true,
    daily: [
      { date: "2026-12-14", accessibleDay: "Monday, December 14, 2026", min: 19, max: 29 },
      { date: "2026-12-15", accessibleDay: "Tuesday, December 15, 2026", min: 18, max: 27 },
    ],
  };
  context.window.GBWeatherRender.render(data);
  const button = current.children.find(node => node.className === "weather-retry weather-current-copy");
  const status = current.children.find(node => node.className === "weather-current-copy-status");
  assert.ok(button, "current forecast renders a copy-summary control");
  assert.equal(button.textContent, "Copy forecast summary");
  button.listeners.click();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(copied.length, 1, "copy action writes one summary");
  assert.match(copied[0], /São Paulo/);
  assert.match(copied[0], /Temperature 27°C/);
  assert.match(copied[0], /Monday, December 14, 2026: 19°C–29°C/);
  assert.match(copied[0], /Sample data/);
  assert.equal(status.textContent, "Forecast summary copied.");
  context.navigator.clipboard = { writeText() { return Promise.resolve(); } };
  button.listeners.click();
  await new Promise(resolve => setImmediate(resolve));
  const manual = current.children.find(node => node.className === "weather-current-copy-manual");
  assert.equal(manual.hidden, false);
  assert.equal(manual.textContent, copied[0]);
  assert.equal(status.textContent, "Copy the forecast summary manually.");
  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = fs.readFileSync(`botlib/locales/${locale}/weather.ftl`, "utf8");
    for (const key of ["weather-copy-summary =", "weather-summary-copied =", "weather-summary-copy-manual ="]) {
      assert.ok(catalog.includes(key), `${locale} has ${key}`);
    }
  }
  console.log("issue 4789 Weather current summary copy: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
