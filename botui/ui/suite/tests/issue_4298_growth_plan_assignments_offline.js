"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const window = { __gbGoals: {
  t: (_, fallback) => fallback,
  escapeHtml: text => text.replaceAll("<", "&lt;").replaceAll(">", "&gt;")
} };
vm.runInNewContext(fs.readFileSync(require.resolve("../goals/modules/20c_growth_plan_draft.js"), "utf8"), { window });
const render = window.__gbGoalsGrowthPlan.workItemsHtml;
const item = { item_key: "leads", unit_id: "s", due_date: "2026-12-04", assignment: { user_id: "a", hours: 4 } };
const draft = {
  work_items: [item], org_units: [{ id: "s", name: "Sales" }],
  assignment_preview: {
    people: [{ user_id: "a", name: "Alice" }, { user_id: "b", name: "Bob" }],
    assignments: [
      { work_item_key: "leads", user_id: "a", hours: 4, reason: "<capacity>" },
      { work_item_key: "leads", user_id: "b", hours: 6 },
      { work_item_key: "other", user_id: "c", hours: 90 }
    ],
    unassigned: [{ work_item_key: "leads", hours: 2 }]
  }
};
const html = render(draft);
assert.equal(html.match(/data-work-assignee/g).length, 2);
assert.match(html, /Sales.*2026-12-04.*Alice.*hours\) 4.*&lt;capacity&gt;.*Bob.*hours\) 6.*Unassigned.*hours\) 2/);
assert.doesNotMatch(html, /90|<capacity>/);
assert.match(render({ work_items: [item] }), /data-work-assignee/);
assert.match(render({ work_items: [{}] }), /Unassigned/);
console.log("PASS #4298 split work, unassigned hours and legacy draft");
