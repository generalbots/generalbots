"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const state = { objectives: [], selectedObjective: { id: "q1" } };
const pending = [];
let period = "q1-2026";
let loaded = 0;
let closed = 0;
const node = () => ({ innerHTML: "", setAttribute() {}, removeAttribute() {}, classList: { toggle() {}, remove() {} } });
const sidebar = node();
const table = node();
const cards = node();
const root = node();
const document = {
  getElementById(id) { return id === "objectives-list" ? sidebar : id === "objectives-table-body" ? table : null; },
  querySelector(selector) { return selector === ".goals-app" ? root : cards; },
  addEventListener() {},
  dispatchEvent(event) { if (event.type === "goals:objectives-loaded") loaded++; },
};
const app = {
  state,
  t: (_key, fallback) => fallback,
  escapeHtml: value => String(value ?? ""),
  humanizeText: value => String(value ?? ""),
  formatDate: () => "",
  closeGoalsPanel: () => { closed++; },
  objectivesQuery: () => "/api/goals/objectives?period=" + period + "&level=team&status=active",
};
const context = {
  document,
  window: { __gbGoals: app },
  CustomEvent: class { constructor(type) { this.type = type; } },
  fetch: url => new Promise(resolve => pending.push({ url, resolve })),
};
const modulePath = path.join(__dirname, "../goals/modules/03_objectives.js");
vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), context);

async function main() {
  const first = app.loadObjectives();
  period = "q2-2026";
  const second = app.loadObjectives();
  pending[1].resolve({ ok: true, json: async () => [{ id: "q2", title: "Second quarter" }] });
  await second;
  pending[0].resolve({ ok: false });
  await first;
  assert.equal(loaded, 1);
  assert.equal(closed, 1);
  assert.equal(state.objectives[0].id, "q2");
  for (const surface of [sidebar, table, cards]) assert.match(surface.innerHTML, /Second quarter/);
  const failed = app.loadObjectives();
  pending[2].resolve({ ok: false });
  await failed;
  assert.match(sidebar.innerHTML, /data-goals-load-retry/);
  const retry = app.loadObjectives();
  assert.equal(pending[3].url, pending[2].url);
  pending[3].resolve({ ok: true, json: async () => [{ id: "q2", title: "Recovered" }] });
  await retry;
  assert.match(cards.innerHTML, /Recovered/);
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
