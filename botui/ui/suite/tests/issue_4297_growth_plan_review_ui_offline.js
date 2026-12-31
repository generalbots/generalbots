#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { loadGrowthPlanUi, ROOT } = require("./growth_plan_ui_test_support");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/goals/goals.html");
assert.match(html, /20h_growth_plan_review\.js/);
assert.match(html, /20i_growth_plan_review_actions\.js/);
const reviewSrc = read("botui/ui/suite/goals/modules/20h_growth_plan_review.js");
const actionsSrc = read("botui/ui/suite/goals/modules/20i_growth_plan_review_actions.js");
assert.match(actionsSrc, /\/approve/);
assert.match(actionsSrc, /\/publish/);
assert.match(actionsSrc, /\/reject/);
assert.match(actionsSrc, /resume:\s*true/);
assert.match(actionsSrc, /include_subset_only/);
assert.match(actionsSrc, /reviewBusy/);

const { G, doc, win } = loadGrowthPlanUi();
const unitId = "11111111-1111-1111-1111-111111111111";
const initiativeId = "22222222-2222-2222-2222-222222222222";
const taskId = "33333333-3333-3333-3333-333333333333";
const approverId = "44444444-4444-4444-4444-444444444444";
const review = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 4, plan_hash: "abc123def456",
  financial_calculation: "BRL 10000000.00 x (1 + 30/100) = BRL 13000000.00; delta = BRL 3000000.00",
  revenue: { currency: "BRL", requested_relative_change: "30", baseline: { amount: "10000000.00", currency: "BRL" }, absolute_target: { amount: "13000000.00", currency: "BRL" } },
  contribution_reconciliation: { approved_delta: "3000000.00", allocated_incremental: "2700000.00", uncovered: "300000.00", over_allocated: "0.00" },
  department_tree: [
    { id: unitId, kind: "department", name: "Sales", included: true, restricted: false, lead_name: "Sales Lead" },
  ],
  owners: [{ unit_id: unitId, unit_name: "Sales", owner_id: approverId, owner_name: "Sales Lead", missing_accountability: false },
    { unit_id: "55555555-5555-5555-5555-555555555555", unit_name: "Pricing", owner_id: null, missing_accountability: true, reason: "manager_missing" }],
  planned_projects: [{ item_key: "init:1", initiative_id: initiativeId, title: "Campaign", kind: "new_project", why_needed: "Pipeline", accountable_sponsor_id: approverId, start_date: "2026-01-01", finish_date: "2026-03-31", budget: "50000", included: true, existing_project_id: null, project_deep_link: "app://project?project_id=" + initiativeId }],
  reused_work: [{ app: "project", item_key: "init:reuse", action: "unchanged", title: "Reused campaign", detail: "reuse existing", linked_id: initiativeId, drill_down: "project:init:reuse", included: true }],
  tasks: [{ item_key: "task:1", title: "Launch campaign", accountable_owner_id: approverId, effort_hours: 8, due_date: "2026-02-01", stable_task_id: taskId, linked_task_id: null, unassigned_reason: null }],
  deadlines: [{ item_key: "task:1", title: "Launch campaign", due_date: "2026-02-01", owner_id: approverId, app: "tasks" }],
  unfilled_capacity: [{ work_item_key: "task:2", hours: 12, reason: "no_eligible_person", queue: "unassigned" }],
  estimated_costs: [{ item_key: "init:1:estimated_cost", label: "Campaign delivery effort", amount: "800.00", currency: "BRL", assumption: "internal rate" }],
  diff: [{ app: "goals", item_key: "obj-1", action: "created", title: "Grow revenue", detail: "new", linked_id: null, drill_down: "goals:company:company", included: true }],
  diff_by_app: {
    goals: [{ app: "goals", item_key: "obj-1", action: "created", title: "Grow revenue", detail: "new", linked_id: null, drill_down: "goals:company:company", included: true }],
    project: [{ app: "project", item_key: "init:1", action: "changed", title: "Campaign", detail: "extend", linked_id: initiativeId, drill_down: "project:init:1", included: true }],
    tasks: [
      { app: "tasks", item_key: "task:1", action: "created", title: "Launch campaign", detail: "8h", linked_id: taskId, drill_down: "tasks:task:1", included: true },
      { app: "tasks", item_key: "task:old", action: "unchanged", title: "Existing task", detail: "reuse", linked_id: taskId, drill_down: "tasks:task:old", included: true },
      { app: "tasks", item_key: "task:excluded", action: "excluded", title: "Dropped task", detail: "branch rejected", linked_id: null, drill_down: "tasks:task:excluded", included: false },
    ],
  },
  notifications: [{ item_key: "notification:1", recipient_ids: [approverId], recipient_names: ["Sales Lead"], content_preview: "Growth plan revision 4 published.", separate_consent_required: true, send_authorized: false, outreach_authorized: false, sent: false }],
  approval: { bound_revision: 4, approver_id: approverId, approver_role: "admin", approved_at: "2026-12-23T10:00:00Z", plan_hash: "abc123def456", diff_hash: "diff999", valid: true, invalidated_reason: null, note: "looks good", visible_diff: [] },
  consent_history: [{ id: "c1", kind: "edit", actor_id: approverId, actor_role: "admin", revision: 3, at: "2026-12-23T09:00:00Z", note: "edited", implies_consent: false, payload_hash: "h1" },
    { id: "c2", kind: "approve", actor_id: approverId, actor_role: "admin", revision: 4, at: "2026-12-23T10:00:00Z", note: "approve", implies_consent: true, payload_hash: "h2" }],
  can_edit: true, restricted_finance: false,
};
const draft = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 4, currency: "BRL", period: "annual-2026",
  revenue: { currency: "BRL", source_revision: "fin-7", baseline: { amount: "10000000.00", currency: "BRL" }, absolute_target: { amount: "13000000.00", currency: "BRL" } },
  org_units: [{ id: unitId, kind: "department", name: "Sales", lead_user_id: approverId, lead_name: "Sales Lead" }],
  initiatives: [{ item_key: "init:1", title: "Campaign", included: true }, { item_key: "init:2", title: "Pricing", included: true }],
  objectives: [{ item_key: "obj-1", id: "66666666-6666-6666-6666-666666666666", title: "Grow revenue" }],
  work_items: [{ item_key: "task:1", title: "Launch campaign", stable_task_id: taskId, linked_task_id: null }],
  notifications: [{ item_key: "notification:1", recipient_ids: [approverId], recipient_names: ["Sales Lead"], content_preview: "Growth plan revision 4 published.", separate_consent_required: true, send_authorized: false, outreach_authorized: false, sent: false }],
  approval: review.approval,
  publication: {
    publication_id: "pub-1", draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 4, status: "incomplete", incomplete: true,
    resumable_action: "POST /publish resume=true", notifications_sent: 0, duplicate_notifications: 0, cancelled: false,
    items: [{ item_key: "task:task:1", app: "tasks", title: "Launch campaign", status: "failed", error: "apply_failed", created_id: null, attempts: 1 }],
  },
  consent_history: review.consent_history,
  review,
};
const markup = G.reviewHtml(draft);
assert.match(markup, /data-review-panel/);
assert.match(markup, /data-financial-calculation/);
assert.match(markup, /BRL 10000000\.00 x \(1 \+ 30\/100\)/);
assert.match(markup, /data-review-department-tree/);
assert.match(markup, /data-review-owner-missing="true"/);
assert.match(markup, /data-review-planned-projects/);
assert.match(markup, /data-review-project="init:1"/);
assert.match(markup, /data-review-project-included="true"/);
assert.match(markup, /data-review-tasks/);
assert.match(markup, /data-review-task-link="33333333-3333-3333-3333-333333333333"/);
assert.match(markup, /data-review-deadlines/);
assert.match(markup, /data-review-unfilled-capacity/);
assert.match(markup, /data-review-estimated-costs/);
assert.match(markup, /data-review-diff-app-group="goals"/);
assert.match(markup, /data-review-diff-app-group="project"/);
assert.match(markup, /data-diff-action="created"/);
assert.match(markup, /data-diff-action="changed"/);
assert.match(markup, /data-diff-action="unchanged"/);
assert.match(markup, /data-diff-action="excluded"/);
assert.match(markup, /data-review-diff-included="false"/);
assert.match(markup, /data-review-drill="tasks:task:1"/);
assert.match(markup, /data-notification-preview/);
assert.match(markup, /data-review-approval/);
assert.match(markup, /data-review-approve/);
assert.match(markup, /data-review-reject/);
assert.match(markup, /data-review-subset-key="init:1"/);
assert.match(markup, /data-review-recompute-subset/);
assert.match(markup, /data-review-preview-notification/);
assert.match(markup, /data-review-publish/);
assert.match(markup, /data-review-retry-publish/);
assert.match(markup, /data-review-resume-publish/);
assert.match(markup, /data-review-publication="incomplete"/);
assert.match(markup, /data-partial-coverage-warning/);
assert.match(markup, /data-review-consent-history/);
assert.match(markup, /data-consent-implies="false"/);
assert.match(markup, /data-consent-implies="true"/);
assert.match(markup, /data-review-publication-items/);
assert.match(markup, /apply_failed/);

const readonlyDraft = Object.assign({}, draft, { review: Object.assign({}, review, { can_edit: false }) });
const readonlyMarkup = G.reviewHtml(readonlyDraft);
assert.ok(!/data-review-approve/.test(readonlyMarkup), "read-only viewer must not see approve control");
assert.ok(!/data-review-refresh/.test(readonlyMarkup), "read-only viewer must not invoke review refresh");
assert.ok(!/data-review-publish/.test(readonlyMarkup), "read-only viewer must not see publish control");
assert.ok(!/data-review-subset-key/.test(readonlyMarkup), "read-only viewer must not see subset controls");
assert.match(readonlyMarkup, /Read-only role/);

(async () => {
  doc._ids["growth-plan-status"] = { textContent: "" };
  doc._ids["growth-plan-review-status"] = { textContent: "" };
  doc._ids["review-approval-note"] = { value: "approved live" };
  doc._ids["review-reject-branch"] = { value: "init:2" };
  doc._ids["review-reject-reason"] = { value: "not needed" };
  doc._ids["review-publish-consent"] = { checked: true };
  doc._ids["review-notify-ids"] = { value: "77777777-7777-7777-7777-777777777777" };
  doc._ids["review-notify-preview"] = { value: "Please review your growth tasks" };
  doc._ids["review-financial-revision"] = { value: "fin-7" };
  doc._ids["review-autotask-consent"] = { checked: false };
  doc._ids["review-outreach-consent"] = { checked: false };
  doc.querySelectorAll = function (selector) {
    if (selector === "[data-review-subset-key]") {
      return [{ checked: true, getAttribute: () => "init:1" }, { checked: false, getAttribute: () => "init:2" }];
    }
    if (selector === "[data-notify-recipient]") {
      return [{ checked: true, getAttribute: () => approverId }];
    }
    return [];
  };
  G.currentDraft = draft;
  const calls = [];
  const responses = {
    "/review": { draft_id: draft.draft_id, revision: 4, review: Object.assign({}, review, { plan_hash: "fresh999" }), zero_live_records: true },
    "/approve": Object.assign({}, draft, { approval: Object.assign({}, review.approval, { note: "approved live" }) }),
    "/reject": Object.assign({}, draft, { revision: 5 }),
    "PUT": Object.assign({}, draft, { revision: 5, contribution_reconciliation: { uncovered: "600000.00" } }),
    "/publish": { publication: { publication_id: "pub-1", status: "partial", revision: 4, incomplete: false, resumable_action: null, notifications_sent: 0, duplicate_notifications: 0, cancelled: false, items: [] }, duplicate_notifications: 0, incomplete: false },
  };
  win.fetch = async function (url, init) {
    calls.push({ url, method: (init && init.method) || "GET", body: init && init.body ? JSON.parse(init.body) : null });
    if (url.indexOf("/review") >= 0) return { ok: true, json: async () => responses["/review"], status: 200 };
    if (url.indexOf("/approve") >= 0) return { ok: true, json: async () => responses["/approve"], status: 200 };
    if (url.indexOf("/reject") >= 0) return { ok: true, json: async () => responses["/reject"], status: 200 };
    if (url.indexOf("/publish") >= 0) return { ok: true, json: async () => responses["/publish"], status: 200 };
    return { ok: true, json: async () => responses["PUT"], status: 200 };
  };
  G.renderDraft = function () {};
  G.reloadDraft = async function () {};
  G.status = function () {};
  await G.refreshReview();
  assert.ok(calls.some(c => c.method === "POST" && c.url.endsWith("/review")));
  await G.approveReview();
  const approveCall = calls.find(c => c.url.endsWith("/approve"));
  assert.strictEqual(approveCall.body.expected_revision, 4);
  assert.strictEqual(approveCall.body.note, "approved live");

  // Review mutations share one in-flight guard; a slow approval cannot race a second approval.
  calls.length = 0;
  G.currentDraft = JSON.parse(JSON.stringify(draft));
  let releaseApproval;
  win.fetch = function (url, init) {
    calls.push({ url, method: (init && init.method) || "GET", body: init && init.body ? JSON.parse(init.body) : null });
    return new Promise(function (resolve) {
      releaseApproval = function () {
        resolve({ ok: true, status: 200, json: async () => responses["/approve"] });
      };
    });
  };
  const pendingApproval = G.approveReview();
  await Promise.resolve();
  await G.approveReview();
  assert.strictEqual(calls.length, 1, "concurrent approval must not send a duplicate request");
  releaseApproval();
  await pendingApproval;

  calls.length = 0;
  G.currentDraft = Object.assign({}, draft, { review: Object.assign({}, review, { can_edit: false }) });
  await G.approveReview();
  await G.rejectReviewBranch();
  await G.recomputeReviewSubset();
  assert.strictEqual(calls.length, 0, "read-only role must not invoke review mutations");
  calls.length = 0;
  G.currentDraft = JSON.parse(JSON.stringify(draft));
  await G.rejectReviewBranch();
  const rejectCall = calls.find(c => c.url.endsWith("/reject"));
  assert.strictEqual(rejectCall.body.branch_key, "init:2");
  assert.strictEqual(rejectCall.body.expected_revision, 4);
  await G.recomputeReviewSubset();
  const putCall = calls.find(c => c.method === "PUT");
  assert.deepStrictEqual(putCall.body.included_initiative_keys, ["init:1"]);
  assert.strictEqual(putCall.body.expected_revision, 5);

  calls.length = 0;
  G.currentDraft = Object.assign({}, draft, { approval: review.approval });
  G.reviewBusy = false;
  await G.previewNotificationOnly();
  assert.strictEqual(calls.length, 0, "notification preview must not write or send");
  await G.reviewPublish({});
  const publishCall = calls.find(c => c.url.endsWith("/publish"));
  assert.ok(publishCall);
  assert.strictEqual(publishCall.body.expected_revision, 4);
  assert.strictEqual(publishCall.body.consent, true);
  assert.deepStrictEqual(publishCall.body.subset_keys, ["init:1"]);
  assert.strictEqual(publishCall.body.include_subset_only, true);
  assert.deepStrictEqual(publishCall.body.notification_recipients, [approverId, "77777777-7777-7777-7777-777777777777"]);
  assert.strictEqual(publishCall.body.notification_preview, "Please review your growth tasks");
  assert.strictEqual(publishCall.body.autotask_consent, false);
  assert.strictEqual(publishCall.body.outreach_consent, false);
  assert.strictEqual(publishCall.body.revalidate.role_valid, true);
  assert.strictEqual(publishCall.body.revalidate.financial_source_revision, "fin-7");

  calls.length = 0;
  G.reviewBusy = false;
  let release;
  win.fetch = function (url, init) {
    const body = init && init.body ? JSON.parse(init.body) : null;
    calls.push({ url, method: (init && init.method) || "GET", body: body });
    if (body && body.resume) {
      return Promise.resolve({ ok: true, status: 200, json: async () => ({ publication: { status: "complete", items: [], notifications_sent: 0, resumable_action: null }, duplicate_notifications: 0, incomplete: false }) });
    }
    return new Promise(function (resolve) {
      release = function () {
        resolve({ ok: true, status: 200, json: async () => ({ publication: { status: "complete", items: [], notifications_sent: 0, resumable_action: null }, duplicate_notifications: 0, incomplete: false }) });
      };
    });
  };
  const first = G.reviewPublish({});
  const second = G.reviewPublish({});
  await Promise.resolve();
  const publishPosts = calls.filter(c => c.url.endsWith("/publish"));
  assert.strictEqual(publishPosts.length, 1, "double click must send only one publish request");
  release();
  await Promise.all([first, second]);
  await G.reviewPublish({ resume: true });
  assert.ok(calls.filter(c => c.url.endsWith("/publish")).some(c => c.body.resume === true));
  console.log("issue 4297 Goals review/publish UI offline: PASS");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
