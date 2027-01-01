#!/usr/bin/env node
"use strict";
const assert = require("assert");
const { loadGrowthPlanUi } = require("../../tests/growth_plan_ui_test_support");

const { G, doc, win } = loadGrowthPlanUi();
const unitId = "11111111-1111-1111-1111-111111111111";
const initiativeId = "22222222-2222-2222-2222-222222222222";
const approverId = "44444444-4444-4444-4444-444444444444";
const recipientId = "77777777-7777-7777-7777-777777777777";
const baseReview = {
  revision: 4,
  plan_hash: "abc123",
  financial_calculation: "BRL 100 x 1.3 = BRL 130",
  revenue: { currency: "BRL" },
  contribution_reconciliation: {},
  department_tree: [], owners: [], planned_projects: [], reused_work: [],
  tasks: [], deadlines: [], unfilled_capacity: [], estimated_costs: [],
  diff_by_app: {}, notifications: [], consent_history: [],
  approval: {
    bound_revision: 4, approver_id: approverId, approver_role: "admin",
    approved_at: "2026-12-23T10:00:00Z", plan_hash: "abc123", diff_hash: "def456",
    valid: true, invalidated_reason: null, note: "ok",
  },
  can_edit: true, restricted_finance: false,
};
const baseDraft = {
  draft_id: "dddddddd-dddd-dddd-dddd-dddddddddddd", revision: 4, currency: "BRL",
  revenue: { currency: "BRL", source_revision: "fin-7" },
  org_units: [{ id: unitId, name: "Sales", lead_user_id: approverId, lead_name: "Sales Lead" }],
  initiatives: [
    { item_key: "init:1", title: "Campaign", included: true, start_date: "2026-01-01", finish_date: "2026-03-01" },
    { item_key: "init:2", title: "Pricing", included: true, start_date: "2026-03-01", finish_date: "2026-02-01" },
  ],
  work_items: [{ item_key: "task:1", title: "Launch", unit_id: unitId }],
  review: baseReview,
  approval: baseReview.approval,
  publication: {
    status: "incomplete", incomplete: true, notifications_sent: 0, resumable_action: "POST /publish resume=true",
    cancelled: false,
    items: [{ item_key: "task:task:1", app: "tasks", title: "Launch", status: "failed", error: "apply_failed", attempts: 1 }],
  },
  consent_history: [],
};

const markup = G.reviewHtml(baseDraft);
assert.match(markup, /id="review-notification-send-consent"/);
assert.match(markup, /data-review-cancel-plan/);
assert.match(markup, /data-publication-failed-count="1"/);
assert.match(markup, /data-publication-failures/);
assert.match(markup, /apply_failed/);

const staleDraft = Object.assign({}, baseDraft, {
  review: Object.assign({}, baseReview, {
    approval: Object.assign({}, baseReview.approval, {
      bound_revision: 3, valid: false, invalidated_reason: "plan_edited_after_approval",
    }),
  }),
});
const stale = G.reviewHtml(staleDraft);
assert.match(stale, /data-approval-stale-difference/);
assert.match(stale, /plan_edited_after_approval/);
assert.match(stale, /data-approval-valid="false"/);

const cancelledDraft = Object.assign({}, baseDraft, {
  publication: Object.assign({}, baseDraft.publication, { status: "incomplete", cancelled: true }),
});
assert.match(G.reviewHtml(cancelledDraft), /data-publication-cancelled-note/);

assert.strictEqual(G.errorMessage({ status: 409, code: "growth_plan_conflict", reason: "approval_required" }),
  "Approve the current revision before publishing.");
assert.match(G.errorMessage({ status: 409, code: "growth_plan_conflict", reason: "plan_diff_changed" }),
  /plan_diff_changed/);
assert.strictEqual(G.errorMessage({ status: 409, code: "growth_plan_conflict", reason: "plan_not_publishable" }),
  "This plan cannot be published in its current state.");

(async () => {
  doc._ids["growth-plan-status"] = { textContent: "" };
  doc._ids["growth-plan-review-status"] = { textContent: "" };
  doc._ids["review-publish-consent"] = { checked: true };
  doc._ids["review-notification-send-consent"] = { checked: true };
  doc._ids["review-autotask-consent"] = { checked: false };
  doc._ids["review-outreach-consent"] = { checked: false };
  doc._ids["review-notify-ids"] = { value: recipientId };
  doc._ids["review-notify-preview"] = { value: "Please review tasks" };
  doc._ids["review-financial-revision"] = { value: "fin-7" };
  const defaultQuery = doc.querySelectorAll;
  doc.querySelectorAll = function (selector) {
    if (selector === "[data-review-subset-key]") {
      return [{ checked: true, getAttribute: () => "init:1" }, { checked: false, getAttribute: () => "init:2" }];
    }
    if (selector === "[data-notify-recipient]") {
      return [{ checked: true, getAttribute: () => approverId }];
    }
    return [];
  };
  G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
  G.currentDraft.consent_history = [];
  const revalidation = G.collectReviewRevalidation();
  assert.strictEqual(revalidation.role_valid, true);
  assert.strictEqual(revalidation.unit_membership_valid, true);
  assert.strictEqual(revalidation.project_dates_valid, false, "invalid project dates are reported honestly");
  assert.strictEqual(revalidation.financial_source_revision, "fin-7");

  const full = { user_id: "alice", active: true, in_scope: true, role_eligible: true,
    availability_known: true, eligible: false, exclusion_reason: "no_remaining_capacity",
    weekly_hours: 40, booked_hours: 32, leave_hours: 4 };
  G.currentDraft.assignment_preview = { people: [full],
    assignments: [{ user_id: "alice", hours: 4 }] };
  assert.equal(G.collectReviewRevalidation().availability_valid, true, "exactly filled week");
  full.active = false;
  assert.equal(G.collectReviewRevalidation().availability_valid, false, "inactive owner");
  full.active = true;
  G.currentDraft.assignment_preview.assignments.push({ user_id: "alice", hours: 1 });
  assert.equal(G.collectReviewRevalidation().availability_valid, false, "combined work exceeds capacity");
  const firstWeek = "2026-12-21", secondWeek = "2026-12-28";
  G.currentDraft.assignment_preview = {
    people: [{ ...full, week_key: firstWeek }, { ...full, week_key: secondWeek, leave_hours: 2 }],
    assignments: [{ user_id: "alice", hours: 4, week_key: firstWeek },
      { user_id: "alice", hours: 6, week_key: secondWeek }]
  };
  assert.equal(G.collectReviewRevalidation().availability_valid, true, "each week has its own capacity");
  G.currentDraft.assignment_preview.assignments[1].hours = 7;
  assert.equal(G.collectReviewRevalidation().availability_valid, false, "second week exceeds capacity");
  G.currentDraft.assignment_preview.assignments[1].week_key = "2027-01-04";
  assert.equal(G.collectReviewRevalidation().availability_valid, false, "unknown week");
  delete G.currentDraft.assignment_preview;

  const calls = [];
  let mode = "ok";
  let release;
  win.fetch = function (url, init) {
    const body = init && init.body ? JSON.parse(init.body) : null;
    calls.push({ url, method: (init && init.method) || "GET", body });
    if (mode === "lose") return Promise.reject(new Error("network lost"));
    if (mode === "hold") {
      return new Promise(function (resolve) {
        release = function () {
          resolve({ ok: true, status: 200, json: async () =>
            ({ publication: { status: "incomplete", items: baseDraft.publication.items, notifications_sent: 0, resumable_action: "POST /publish resume=true" }, duplicate_notifications: 0 }) });
        };
      });
    }
    return Promise.resolve({ ok: true, status: 200, json: async () =>
      ({ publication: { status: "incomplete", items: baseDraft.publication.items, notifications_sent: 0, resumable_action: "POST /publish resume=true" }, duplicate_notifications: 0 }) });
  };
  G.renderDraft = function () {};
  const reloadDraft = G.reloadDraft;
  G.reloadDraft = async function () {};
  G.status = function () {};
  G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
  G.lastPublishPayload = null;
  G.lastPublishDraftId = null;
  doc.querySelectorAll = function (selector) {
    if (selector === "[data-review-subset-key]") {
      return [{ checked: true, getAttribute: () => "init:1" }, { checked: false, getAttribute: () => "init:2" }];
    }
    if (selector === "[data-notify-recipient]") return [{ checked: true, getAttribute: () => approverId }];
    if (selector.indexOf("data-review-publish") >= 0) {
      return [{ disabled: false, setAttribute: function () {}, getAttribute: function () { return ""; } }];
    }
    return defaultQuery.call(doc, selector);
  };
  await G.previewNotificationOnly();
  assert.strictEqual(calls.length, 0, "preview must not write or send");

  doc._ids["review-notify-ids"] = { value: "not-a-uuid" };
  await G.reviewPublish({});
  assert.strictEqual(calls.length, 0, "invalid recipient must not publish");
  assert.match(doc._ids["growth-plan-review-status"].textContent, /UUID/);
  doc._ids["review-notify-ids"] = { value: recipientId };

  calls.length = 0;
  mode = "ok";
  G.reviewBusy = false;
  await G.reviewPublish({});
  const normal = calls.find(function (call) { return call.url.endsWith("/publish"); });
  assert.ok(normal);
  assert.strictEqual(normal.body.consent, true);
  assert.strictEqual(normal.body.notification_send_consent, true);
  assert.strictEqual(normal.body.autotask_consent, false);
  assert.strictEqual(normal.body.outreach_consent, false);
  assert.strictEqual(normal.body.revalidate.project_dates_valid, false);
  assert.deepStrictEqual(normal.body.notification_recipients, [approverId, recipientId]);
  assert.match(doc._ids["growth-plan-review-status"].textContent, /Publication incomplete/);

  calls.length = 0;
  mode = "lose";
  G.reviewBusy = false;
  G.lastPublishPayload = null;
  G.lastPublishDraftId = null;
  await G.reviewPublish({});
  assert.strictEqual(calls.length, 1);
  assert.match(doc._ids["growth-plan-review-status"].textContent, /lost/i);
  mode = "ok";
  await G.reviewPublish({ retry: true });
  assert.strictEqual(calls.length, 2);
  assert.strictEqual(calls[1].body.resume, true, "retry resumes the same idempotent publication");
  assert.strictEqual(calls[1].body.expected_revision, 4);
  assert.strictEqual(calls[1].body.consent, false);
  for (const key of ["notification_send_consent", "notification_preview", "notification_recipients",
    "autotask_consent", "outreach_consent"]) {
    assert.ok(!(key in calls[1].body), key + " must not be replayed");
    assert.ok(!(key in G.lastPublishPayload), key + " must not be cached");
  }
  assert.deepStrictEqual(calls[1].body.subset_keys, ["init:1"]);

  calls.length = 0;
  G.reviewBusy = false;
  await G.reviewPublish({ resume: true });
  assert.strictEqual(calls.length, 1);
  assert.strictEqual(calls[0].body.resume, true);
  assert.strictEqual(calls[0].body.consent, false);

  calls.length = 0;
  mode = "hold";
  G.reviewBusy = false;
  const first = G.reviewPublish({});
  const second = G.reviewPublish({});
  await Promise.resolve();
  assert.strictEqual(calls.length, 1, "double click sends only one publish request");
  release();
  await Promise.all([first, second]);

  const pending = G.reviewPublish({ retry: true });
  const other = { draft_id: "other", revision: 4 };
  G.currentDraft = other;
  G.activeTab = "overview";
  release();
  await pending;
  assert.strictEqual(other.publication, undefined, "late reply must stay on the original draft");
  assert.strictEqual(G.activeTab, "overview");
  assert.strictEqual(G.reviewBusy, false);

  doc._ids["review-reject-branch"] = { value: "init:1" };
  const fetchBeforeBusyChecks = win.fetch;
  for (const [name, action] of [["approve", G.approveReview], ["reject", G.rejectReviewBranch],
    ["recompute", G.recomputeReviewSubset]]) {
    G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
    G.reviewBusy = false;
    let finishAction;
    let actionCalls = 0;
    win.fetch = () => {
      actionCalls += 1;
      return new Promise(resolve => { finishAction = resolve; });
    };
    const firstAction = action();
    const duplicateAction = action();
    assert.strictEqual(actionCalls, 1, name + " blocks a concurrent duplicate request");
    assert.strictEqual(G.reviewBusy, true, name + " marks review busy during request");
    finishAction({ ok: true, json: async () => JSON.parse(JSON.stringify(baseDraft)) });
    await Promise.all([firstAction, duplicateAction]);
    assert.strictEqual(G.reviewBusy, false, name + " clears busy after success");

    G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
    G.reviewBusy = false;
    win.fetch = () => Promise.reject(new Error(name + " network failure"));
    await assert.rejects(action(), /network failure/);
    assert.strictEqual(G.reviewBusy, false, name + " clears busy after thrown failure");
  }
  win.fetch = fetchBeforeBusyChecks;

  doc._ids["review-reject-branch"] = { value: "init:1" };
  for (const action of [G.refreshReview, G.approveReview, G.rejectReviewBranch,
    G.recomputeReviewSubset, G.cancelDraft]) {
    G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
    let finish;
    const originalFetch = win.fetch;
    win.fetch = () => new Promise(resolve => { finish = resolve; });
    const request = action();
    G.currentDraft = other;
    G.activeTab = "overview";
    G.lastPublishDraftId = other.draft_id;
    finish({ ok: true, json: async () => baseDraft });
    await request;
    win.fetch = originalFetch;
    assert.strictEqual(G.currentDraft, other);
    assert.strictEqual(other.review, undefined, "a delayed review cannot cross drafts");
    assert.strictEqual(G.activeTab, "overview");
    assert.strictEqual(G.lastPublishDraftId, other.draft_id);
  }

  const heldFetch = win.fetch;
  const originalReview = other.review;
  let reloads = 0;
  G.reloadDraft = async () => { reloads += 1; };
  win.fetch = async () => ({ ok: true, json: async () => ({
    draft_id: other.draft_id, revision: 5, review: { revision: 5 },
  }) });
  await G.refreshReview();
  assert.strictEqual(other.review, originalReview, "never mix review and draft revisions");
  assert.strictEqual(reloads, 1);
  win.fetch = heldFetch;
  G.reloadDraft = reloadDraft;

  const refresh = reloadDraft();
  const newer = { draft_id: "other", revision: 5 };
  G.currentDraft = newer;
  release();
  await refresh;
  assert.strictEqual(G.currentDraft, newer, "late refresh must not replace a newer revision");

  calls.length = 0;
  mode = "ok";
  G.currentDraft = JSON.parse(JSON.stringify(baseDraft));
  const rendered = [];
  G.renderDraft = function (draft) { rendered.push(draft); };
  G.status = function () {};
  await G.cancelDraft();
  assert.strictEqual(calls.length, 1);
  assert.ok(calls[0].url.endsWith("/" + baseDraft.draft_id + "/cancel"));
  assert.strictEqual(calls[0].method, "POST");
  assert.strictEqual(calls[0].body.expected_revision, 4);
  assert.ok(rendered.length >= 1, "cancel renders server cancelled draft");
  console.log("issue 4297 Goals review/retry/consent offline: PASS");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
