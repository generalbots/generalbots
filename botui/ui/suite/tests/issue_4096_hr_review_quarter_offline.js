"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const modulePath = path.join(__dirname, "../hr/modules/04_recruitment.js");
let now;
let zone = "UTC";
let prompt;
let requests = [];
class FixtureDate extends Date {
  constructor() { super(now); }
}
const app = {
  async fetchApi(url, options) { requests.push([url, JSON.parse(options.body)]); },
  async loadPerformance() {},
  loadStats() {},
  showFeedback() {},
};
const context = {
  window: { __gbHr: app, localStorage: { getItem: () => zone } },
  Date: FixtureDate,
  GBModal: { prompt(label, suggestion, submit) { prompt = { label, suggestion, submit }; } },
  gbT(key, fallback, params = {}) {
    return fallback.replace(/\{(\w+)\}/g, (_, name) => params[name]);
  },
};
vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), context);

async function main() {
  for (let month = 0; month < 12; month++) {
    now = Date.UTC(2026, month, 15, 12);
    app.startReview();
    assert.equal(prompt.suggestion, "Q" + (Math.floor(month / 3) + 1) + " 2026 review");
    assert.equal(prompt.label, "Review cycle name:");
    await prompt.submit(null);
  }
  assert.equal(requests.length, 0);

  now = Date.UTC(2027, 0, 1, 0, 30);
  zone = "America/Sao_Paulo";
  app.startReview();
  assert.equal(prompt.suggestion, "Q4 2026 review");
  zone = "Europe/Paris";
  app.startReview();
  assert.equal(prompt.suggestion, "Q1 2027 review");
  await prompt.submit("  Annual manager review  ");
  assert.deepEqual(requests, [["/review-cycles", { name: "Annual manager review" }]]);
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
