#!/usr/bin/env node
"use strict";

/*
 * #4725 — Automations standalone page did not load gbT/gbFormatDateTime and
 * rendered raw {count}/{error} templates while New Schedule threw
 * ReferenceError. Fallbacks must interpolate params and format timestamps.
 * Run: node botui/ui/suite/tests/issue_4725_automations_standalone_boot_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const state = read("botui/ui/suite/automations/automations-state.js");
const render = read("botui/ui/suite/automations/automations-render.js");

assert.ok(state.includes("function autoT("), "automations state defines autoT");
assert.ok(render.includes("function autoFmtWhen("), "automations render defines autoFmtWhen");
assert.ok(!/(?<!window\.)\bgbFormatDateTime\s*\(/.test(render), "automations render guards gbFormatDateTime");
assert.ok(/typeof window\.gbFormatDateTime === ["']function["']/.test(render), "automations render checks gbFormatDateTime");

const ctx = {
  console,
  window: null,
  document: {
    readyState: "complete",
    hidden: false,
    documentElement: { lang: "en" },
    addEventListener() {},
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  },
  setInterval() { return 1; },
  clearInterval() {},
  setTimeout,
  clearTimeout,
  Date,
  Promise,
};
ctx.window = ctx;
vm.runInNewContext(state, ctx, { filename: "automations-state.js" });
vm.runInNewContext(render, ctx, { filename: "automations-render.js" });

assert.strictEqual(ctx.autoT("ann-count", "{count} schedules", { count: 5 }), "5 schedules",
  "autoT interpolates count without gbT");
assert.strictEqual(ctx.autoT("ann-load-schedules-failed", "Failed to load schedules: {error}", { error: "boom" }),
  "Failed to load schedules: boom", "autoT interpolates error without gbT");
assert.strictEqual(ctx.autoT("ann-schedule-label", "Schedule { title }", { title: "Daily" }),
  "Schedule Daily", "autoT interpolates spaced placeholders");

const when = ctx.autoFmtWhen("2026-12-23T12:00:00Z");
assert.ok(typeof when === "string" && when.length > 0, "autoFmtWhen works without gbFormatDateTime");
assert.strictEqual(ctx.autoFmtWhen("not-a-date"), "", "invalid date returns empty string");
assert.strictEqual(ctx.autoFmtElapsed("not-a-date", "2026-12-23T12:00:00Z"), "",
  "invalid run start does not render NaN duration");
assert.strictEqual(ctx.autoFmtElapsed("2026-12-23T12:00:00Z", "not-a-date"), "",
  "invalid run finish does not render NaN duration");
assert.strictEqual(ctx.autoFmtElapsed("2026-12-23T12:00:00Z", "2026-12-23T12:01:05Z"), "1m 5s",
  "valid run timestamps still render elapsed time");

console.log("issue 4725 Automations standalone boot/time fallback: PASS");
