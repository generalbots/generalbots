#!/usr/bin/env node
"use strict";
/* #4725 — legacy channel flags and the channel list render each channel once. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const context = {
  window: {},
  document: {
    addEventListener() {},
    getElementById() { return null; }
  },
  AutoState: { runs: {} },
  autoT(_key, fallback, params) {
    return Object.keys(params || {}).reduce((text, key) =>
      text.replace("{" + key + "}", String(params[key])), fallback);
  },
  autoEsc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, "_");
  },
  autoDescribeCron() { return ""; },
  autoFmtWhen() { return ""; }
};
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../automations/automations-render.js"), "utf8"),
  context
);

const html = context.autoLaneHtml({
  id: "schedule-1",
  title: "Daily report",
  cron_expr: "0 9 * * *",
  enabled: true,
  delivery: { email: true, channels: ["email", "SMS", "webhook"] }
});
assert.match(html, /via email, SMS, webhook/);
assert.doesNotMatch(html, /via email, email/);
console.log("issue 4725 Automations channel display: PASS");
