"use strict";
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");

function escapeHtml(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function loadGrowthPlanUi(overrides) {
  const doc = {
    _ids: {},
    _listeners: {},
    readyState: "complete",
    addEventListener: function (type, fn) {
      (this._listeners[type] = this._listeners[type] || []).push(fn);
    },
    createElement: function (tag) {
      return { tagName: tag.toUpperCase(), style: {}, setAttribute: function () {}, appendChild: function () {}, addEventListener: function () {} };
    },
    getElementById: function (id) { return doc._ids[id] || null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
  };
  const app = {
    t: function (key, fallback, params) {
      let text = fallback == null ? key : fallback;
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
        text = text.split("{ " + name + " }").join(String(params[name]));
      });
      return text;
    },
    escapeHtml: escapeHtml,
    state: {},
    announce: function () {},
    currentPeriod: function () { return ""; },
  };
  const win = {
    document: doc,
    setTimeout: function () { return 0; },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    location: { search: "", href: "" },
    __gbGoals: app,
    __gbGoalsGrowthPlan: undefined,
    fetch: overrides && overrides.fetch,
  };
  const ctx = {
    window: win,
    document: doc,
    console: console,
    fetch: function () { return win.fetch.apply(win, arguments); },
    setTimeout: win.setTimeout,
    URLSearchParams: URLSearchParams,
    encodeURIComponent: encodeURIComponent,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    JSON: JSON,
    Promise: Promise,
  };
  vm.createContext(ctx);
  const modules = [
    "20_growth_plan.js", "20b_growth_plan_view.js", "20c_growth_plan_draft.js",
    "20d_growth_plan_actions.js", "20e_growth_plan_cascade.js",
    "20f_growth_plan_reconcile.js", "20g_growth_plan_reconcile_actions.js",
    "20h_growth_plan_review.js", "20i_growth_plan_review_actions.js",
    "20j_growth_plan_initiatives.js",
  ];
  modules.forEach(function (name) {
    const file = path.join(SUITE, "goals/modules", name);
    vm.runInContext(fs.readFileSync(file, "utf8"), ctx, { filename: file });
  });
  return { app: app, G: win.__gbGoalsGrowthPlan, win: win, doc: doc, ctx: ctx };
}

module.exports = { loadGrowthPlanUi: loadGrowthPlanUi, ROOT: ROOT, SUITE: SUITE };
