"use strict";
const assert = require("node:assert/strict");
const { loadGrowthPlanUi } = require("./growth_plan_ui_test_support");

(async function () {
  const requests = [];
  const { G } = loadGrowthPlanUi({
    fetch: async (url, options) => {
      requests.push({ url, options });
      return { ok: true, json: async () => ({ assignments: [], unassigned: [], uncovered_hours: 0 }) };
    },
  });
  const draft = {
    draft_id: "draft-1", revision: 4,
    review: { can_edit: true },
    org_units: [
      { id: "sales", name: "Sales", kind: "department", included: true },
      { id: "hidden", name: "Hidden", kind: "department", included: false },
      { id: "private", name: "Private", kind: "department", included: true, restricted: true },
      { id: "company", name: "Company", kind: "company", included: true },
    ],
    work_items: [{ item_key: "work-1", title: "Call customers", effort_hours: 12 }],
    assignment_preview: {
      assignments: [{ work_item_key: "work-1", user_id: "rep-1", hours: 4,
        reason: "eligible, four hours free", pinned: false }],
      unassigned: [{ work_item_key: "work-1", hours: 2, reason: "capacity_exhausted" }],
      people: [{ user_id: "rep-1", name: "A. Rep", available_hours: 4, eligible: true }],
      uncovered_hours: 2,
    },
  };
  const html = G.assignmentHtml(draft, true);
  assert.match(html, /A\. Rep/);
  assert.match(html, /eligible, four hours free/);
  assert.match(html, /Hours awaiting manager assignment: 2/);
  assert.match(html, /value="sales"/);
  assert.doesNotMatch(html, /value="hidden"|value="private"|value="company"/);
  assert.match(G.assignmentHtml(draft, false), /data-assignment-recommendation/);
  assert.doesNotMatch(G.assignmentHtml(draft, false), /data-assignment-rerun/);

  G.currentDraft = draft;
  const retained = { ...draft, assignment_preview: {}, work_items: [
    { item_key: "old", assignment: { user_id: "retained-user", hours: 5 } },
  ] };
  assert.match(G.assignmentHtml(retained, false), /retained-user/);
  let loads = 0;
  G.reloadDraft = async () => { loads++; draft.revision++; };
  await G.rerunAssignmentDepartment("sales", { disabled: false });
  assert.equal(requests.length, 1);
  assert.equal(loads, 1);
  assert.equal(requests[0].url, "/api/goals/growth-plan/draft-1/assignments/preview");
  assert.equal(requests[0].options.method, "POST");
  assert.deepEqual(JSON.parse(requests[0].options.body), { rerun_department_id: "sales" });
  assert.equal(requests[0].options.credentials, "same-origin");
  assert.doesNotMatch(requests[0].options.body, /people|role_eligible|active|bookings/);
  await G.rerunAssignmentDepartment("hidden", { disabled: false });
  await G.rerunAssignmentDepartment("private", { disabled: false });
  assert.equal(requests.length, 1, "out-of-scope and restricted department IDs are refused locally");
  draft.review.can_edit = false;
  await G.rerunAssignmentDepartment("sales", { disabled: false });
  assert.equal(requests.length, 1, "read-only users cannot rerun assignment");
  draft.review.can_edit = true;
  const pending = G.rerunAssignmentDepartment("sales", { disabled: false });
  G.currentDraft = { ...draft, draft_id: "another" };
  await pending;
  assert.equal(loads, 1, "late response cannot reload a different draft");
  console.log("PASS #4298 assignment rendering, uncovered hours, scoped rerun contract and read-only guard");
})().catch(error => { console.error(error); process.exitCode = 1; });
