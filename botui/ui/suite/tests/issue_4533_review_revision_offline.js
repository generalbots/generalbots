"use strict";

const assert = require("node:assert/strict");
const { test } = require("node:test");
const fs = require("node:fs");
const vm = require("node:vm");
const script = fs.readFileSync(require.resolve("../project/project-tracking-timeclock.js"), "utf8");
const flush = () => new Promise(resolve => setImmediate(resolve));

async function mount(preview, status = 409, failure = { code: "revision_conflict" }) {
  const writes = [];
  const nodes = {};
  const document = {
    getElementById(id) {
      return nodes[id] ||= {
        value: "fixture",
        setAttribute() {},
        addEventListener(type, fn) { this[type] = fn; }
      };
    }
  };
  const window = { currentProjectId: "example", currentProjectData: { revision: 3 } };
  vm.runInNewContext(script, {
    window, document,
    async fetch(url, options) {
      const write = options.method === "POST";
      if (write) writes.push(JSON.parse(options.body));
      return {
        ok: !write, status: write ? status : 200,
        text: async () => JSON.stringify(write ? failure : preview)
      };
    }
  });
  window.ProjectTrackingTimeclock.mount();
  await flush();
  window.currentProjectData.revision = 4;
  return { nodes, writes };
}

const review = { project_id: "example", revision: 3, can_review: true, rows: [{ status: "ready" }] };
for (const action of ["apply", "link-confirm"]) {
  test(action + " uses the reviewed revision and blocks stale retries", async () => {
    const { nodes, writes } = await mount(review);
    nodes["project-timeclock-" + action].click();
    await flush();
    assert.equal(writes.length, 1);
    assert.equal(writes[0].base_revision, 3);
    assert.equal(nodes["project-timeclock-apply"].disabled, true);
    assert.equal(nodes["project-timeclock-link-confirm"].disabled, true);
  });
}
test("a foreign or unversioned preview only offers a refresh", async () => {
  for (const override of [{ project_id: "other" }, { revision: null }]) {
    const { nodes } = await mount({ ...review, ...override });
    assert.ok(nodes["project-timeclock-retry"].click);
    assert.equal(nodes["project-timeclock-apply"], undefined);
  }
});

test("an unavailable Tasks record can be corrected without claiming success", async () => {
  const { nodes, writes } = await mount(review, 422, {
    code: "timeclock_source_unavailable", durable: false
  });
  nodes["project-timeclock-link-confirm"].click();
  await flush();
  assert.equal(writes.length, 1);
  assert.match(nodes["project-timeclock-feedback"].textContent, /current branch/);
  assert.ok(!nodes["project-timeclock-link-confirm"].disabled);
});
