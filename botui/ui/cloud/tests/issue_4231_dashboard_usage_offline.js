"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const page = require("node:fs").readFileSync(require.resolve("../dashboard.html"), "utf8");
const script = page.slice(page.indexOf("  async function loadDashboard()"), page.indexOf("  await loadDashboard();"));

async function render(stats) {
  const nodes = {};
  const element = () => ({ style: {}, replaceChildren() {} });
  const document = { createElement: element, getElementById(id) { return nodes[id] ||= element(); } };
  document.getElementById("upgrade-card").style.display = "none";
  const cloudFetch = async url => ({
    ok: url.endsWith("/stats") ? !!stats : url.endsWith("/organizations"),
    json: async () => url.endsWith("/stats") ? stats : { organizations: [{ name: "Workspace", plan: "free" }] },
  });
  await vm.runInNewContext(script + "\nloadDashboard()", {
    document, cloudFetch, window: {}, console: { error: (_, e) => { throw e; } }, t: (_, fallback) => fallback,
  });
  return nodes;
}

test("a Free workspace has only the dismissible Home comparison and no hidden bot renderer", async () => {
  assert.doesNotMatch(page, /id="bots-grid"|await loadBots\(|Starting at \$3\.99/);
  assert.match(page, /id="upgrade-card" style="display:none"/);
  const nodes = await render({ plan_id: "free", users: { used: 3, limit: 5 } });
  assert.equal(nodes["usage-org-label"].textContent, "3 / 5");
  assert.equal(nodes["usage-org-bar"].style.width, "60%");
  assert.equal(nodes["upgrade-card"].style.display, "none");
  assert.equal(nodes["usage-msgs-label"], undefined);
});

test("missing and unknown quotas remain unavailable while explicit unlimited is displayed", async () => {
  for (const stats of [null, { plan_id: "unknown", users: { used: 2, limit: null } }]) {
    assert.equal((await render(stats))["usage-org-label"], undefined);
  }
  const nodes = await render({ plan_id: "private-cloud", users: { used: 2, limit: null } });
  assert.equal(nodes["usage-org-label"].textContent, "2 / Unlimited");
  assert.equal(nodes["upgrade-card"].style.display, "none");
});

test("the current bot link renders before the Create link", () => {
  const home = require("../js/cloud-home-first-bot.js");
  const html = home.renderHome({ bots: [{ id: "a", name: "Current", slug: "current", is_active: true }] });
  const open = html.indexOf('data-chfb-action="open-first"');
  const create = html.indexOf('data-chfb-action="new-bot"');
  assert.ok(open >= 0 && create >= 0 && open < create, "rendered current bot link precedes rendered Create link");
  assert.equal(html.match(/data-chfb-action="open-first"/g).length, 1);
});

test("paused and provisioning lead bots cannot launch while Create remains available", () => {
  const home = require("../js/cloud-home-first-bot.js");
  for (const bot of [
    { id: "paused", name: "Paused", slug: "paused", is_active: false },
    { id: "provisioning", name: "Provisioning", slug: "provisioning", is_active: true, provisioning_status: "pending" },
  ]) {
    const html = home.renderHome({ bots: [bot] });
    assert.doesNotMatch(html, /data-chfb-action="open-first"/, `${bot.id} lead has no launch link`);
    assert.match(html, /data-chfb-action="new-bot"/, `${bot.id} state keeps Create available`);
  }
});
