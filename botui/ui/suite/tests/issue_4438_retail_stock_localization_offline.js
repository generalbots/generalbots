"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const hosts = new Map([
  ["top-products-list", { innerHTML: "" }],
  ["branch-performance", { innerHTML: "" }],
  ["stock-alerts", { innerHTML: "" }],
]);
const window = {
  gbT(key, fallback) { return fallback; },
  GBAppKit: { escapeHtml: (value) => String(value ?? "").replace(/[&<>\"']/g, ""), },
};
const context = vm.createContext({
  window,
  document: {
    getElementById: (id) => hosts.get(id) || null,
    querySelector: () => null,
  },
  console,
});

for (const file of [
  "botui/ui/suite/retail/retail-dashboard.js",
  "botui/ui/suite/retail/retail.js",
]) {
  vm.runInContext(fs.readFileSync(path.join(root, file), "utf8"), context, { filename: file });
}

const retail = window._retail;
assert.ok(retail, "Retail initializes without a mounted app and exposes its label adapter");

const cases = [
  ["retail-stock-unverified", "Stock readings to verify: {count}", { count: 2 }, "Stock readings to verify: 2"],
  ["retail-stock-mixed", "{low} low · {unknown} unverified", { low: 1, unknown: 2 }, "1 low · 2 unverified"],
];
for (const [key, fallback, params, expected] of cases) {
  assert.equal(retail.label(key, fallback, params), expected, `${key} replaces all supplied parameters`);
}

const alerts = hosts.get("stock-alerts");
window.GBRetailDashboard.render({
  state: { stockLoaded: true },
  states: { loading() {}, empty() {}, denied() {}, error() {} },
  esc: (value) => String(value),
  label: retail.label,
  finite: (value) => Number.isFinite(Number(value)) ? Number(value) : null,
  money: String,
  stockSku: () => "SKU-1",
  stockBranch: () => "branch-a",
  branches: [],
  stock: [
    { sku: "SKU-1", branch: "branch-a", availability: "unavailable" },
    { sku: "SKU-2", branch: "branch-a", available: 8, min: 2 },
  ],
  assessment: { state: "alerts", total: 2, unknown: 1, low: 0 },
  reload: { branches() {}, stock() {}, topProducts() {} },
});
assert.match(alerts.innerHTML, /Stock readings to verify: 1/);
assert.doesNotMatch(alerts.innerHTML, /\{\s*\$?count\s*\}/, "dashboard never exposes a raw count placeholder");

const localeRoot = path.join(root, "botlib/locales");
for (const locale of ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"]) {
  const catalog = fs.readFileSync(path.join(localeRoot, locale, "ui-app-workflows.ftl"), "utf8");
  assert.match(catalog, /^retail-stock-unverified\s*=\s*.+\{count\}/m, `${locale} keeps the count variable`);
}

let totals;
window.GBAppKit.setStatValues = values => { totals = values; };
window.GBRetailMetrics = { statValues: () => ({ "stat-orders": "0" }) };
retail.state.branchesLoaded = true;
retail.state.branches = [];
retail.updateStats();
assert.equal(totals["stat-revenue"], "—");
assert.equal(totals["stat-orders"], "—", "no authorized branch is not a measured zero");
retail.state.branches = [{ id: "A" }];
retail.state.currentBranch = "all";
retail.updateStats();
assert.equal(totals["stat-orders"], "0", "a measured zero remains visible");
retail.state.branchesLoaded = false;
retail.updateStats();
assert.equal(totals["stat-orders"], "—");

console.log("#4438 Retail stock localization offline checks passed");
