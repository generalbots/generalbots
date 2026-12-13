"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.join(__dirname, "..", "ui", "suite", "js", "usage-stats.js");

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

const store = {};
const localStorage = {
  getItem: (k) => (Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null),
  setItem: (k, v) => { store[k] = String(v); },
};
const listeners = { window: {}, document: {} };
const window = {
  localStorage: localStorage,
  addEventListener: (type, fn) => { listeners.window[type] = fn; },
};
const document = {
  getElementById: () => null,
  addEventListener: (type, fn) => { listeners.document[type] = fn; },
};
const sandbox = {
  window: window,
  document: document,
  localStorage: localStorage,
  gbStoreGet: function (key, fallback) {
    const raw = localStorage.getItem(key);
    if (raw == null) return fallback;
    try { return JSON.parse(raw); } catch (error) { return fallback; }
  },
  setInterval: function () {},
  clearInterval: function () {},
  Date: Date,
  Math: Math,
  JSON: JSON,
  Object: Object,
  Array: Array,
  Number: Number,
  String: String,
  console: console,
};
vm.runInNewContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: MODULE });
store.gb_usage_stats_enabled = "true";
const usage = window.GBUsageStats;

usage.track("bot", 400, "auto", "bot:message-1");
usage.track("bot", 400, "auto", "bot:message-1");
usage.track("bot", 400, "auto", "bot:message-1");
let summary = usage.getSummary(30);
check(summary.messages_received === 1, "a streamed reply counts once, not once per frame");
check(summary.tokens_estimated === 100, "tokens are estimated once for the same message");

usage.track("bot", 800, "auto", "bot:message-2");
summary = usage.getSummary(30);
check(summary.messages_received === 2, "a different message id is counted");
check(summary.tokens_estimated === 300, "token estimate adds up");

listeners.window["gb-chat-message-sent"]({ detail: { content_length: 40, model: "fast" } });
summary = usage.getSummary(30);
check(summary.messages_sent === 1, "the sent message is counted");
check(summary.tokens_estimated === 310, "the sent message contributes its real length");

check(summary.cost === undefined, "local summary has no cost field");
const source = fs.readFileSync(MODULE, "utf8");
check(!/TOKEN_COST_PER_1K/.test(source), "no hardcoded price table remains");
check(!/cost_per_(1k|1m)|per_1k_tokens/i.test(source), "no per-token price constant remains");

console.log(`usage_stats: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
