"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const body = { innerHTML: "", querySelector() { return null; } };
const totals = { textContent: "" };
const state = { campaigns: [], igCampaigns: [], monitorFilter: "all" };
const api = {
  async list() { return []; },
  async listInstagram() {
    return { campaigns: [
      { id: "draft", title: "Draft", status: "draft" },
      { id: "scheduled", title: "Scheduled", status: "scheduled", metrics: { sent: null } },
      { id: "zero", title: "Zero measured", status: "published", metrics: { sent: 0 } },
      { id: "measured", title: "Measured", status: "published", metrics: { sent: 7 } },
    ] };
  },
};
const context = {
  window: { CampStudio: { state, api } },
  document: { getElementById(id) { return id === "studio-monitor-body" ? body : totals; } },
  escapeHtml: value => String(value),
};
const modulePath = path.join(__dirname, "../js/campaigns/04_monitor.js");
vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), context);

async function main() {
  const monitor = context.window.CampStudio.monitor;
  await monitor.load();
  assert.match(totals.textContent, /Sent 7/);
  assert.match(totals.textContent, /measured activity only/);
  assert.match(body.innerHTML, /Unavailable/);
  assert.match(body.innerHTML, /<td>0<\/td>/);
  state.monitorFilter = "email";
  monitor.render();
  assert.match(body.innerHTML, /No campaigns match/);
  state.monitorFilter = "instagram";
  monitor.render();
  assert.match(totals.textContent, /Sent 7/);
  api.listInstagram = async () => { throw new Error("offline"); };
  await monitor.load();
  assert.match(totals.textContent, /Refresh to try again/);
  assert.doesNotMatch(totals.textContent, /Sent 0/);
}

main().catch(error => { console.error(error); process.exitCode = 1; });
