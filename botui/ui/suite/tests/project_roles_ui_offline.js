#!/usr/bin/env node
"use strict";

/*
 * #4265 — Project role UI contracts: a planner creates/edits drafts, an
 * approver reviews and publishes the bound revision, and a read-only viewer
 * gets an explicit read-only response/manual path with zero mutations.
 *
 * Run: node botui/ui/suite/tests/project_roles_ui_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function makeNode(extra) {
  return Object.assign({
    value: "",
    checked: false,
    hidden: false,
    disabled: false,
    innerHTML: "",
    textContent: "",
    className: "",
    attrs: {},
    addEventListener() {},
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return this.attrs[name] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    appendChild() {},
    focus() {},
    setSelectionRange() {},
    classList: { add() {}, remove() {} }
  }, extra || {});
}

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
    text: async () => (body == null ? "" : JSON.stringify(body))
  };
}

function intakeSandbox(fetchImpl) {
  const nodes = {
    "project-intake-brief": makeNode(),
    "project-intake-status": makeNode(),
    "project-intake-question": makeNode(),
    "project-intake-answer": makeNode(),
    "project-intake-ask": makeNode(),
    "project-intake-followup": makeNode(),
    "project-intake-update": makeNode(),
    "project-intake-submit": makeNode(),
    "project-intake-manual": makeNode(),
    "project-intake-draft": makeNode(),
    "project-intake-summary": makeNode(),
    "project-intake-tasks": makeNode(),
    "project-intake-answer": makeNode(),
    "project-modal": makeNode()
  };
  const document = {
    readyState: "loading",
    cookie: "csrf_token=csrf-4265",
    body: makeNode(),
    addEventListener() {},
    createElement() { return makeNode(); },
    getElementById(id) { return nodes[id] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  };
  const window = {
    document,
    currentProjectId: "p-4265",
    __gbAppParams__: {},
    location: { search: "", hash: "" },
    addEventListener() {},
    setTimeout() {},
    fetch: fetchImpl,
    Headers,
    URLSearchParams
  };
  const sandbox = {
    window,
    document,
    fetch: fetchImpl,
    Headers,
    URLSearchParams,
    setTimeout,
    clearTimeout,
    console,
    URLSearchParams
  };
  sandbox.globalThis = window;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/project/project-intake-render.js"), sandbox, {
    filename: "project-intake-render.js"
  });
  vm.runInContext(read("botui/ui/suite/project/project-planning.js"), sandbox, {
    filename: "project-planning.js"
  });
  return { window, document, nodes, sandbox };
}

async function flush() {
  for (let index = 0; index < 8; index += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

async function testPlannerAndReadOnlyIntake() {
  const calls = [];
  const draft = {
    id: "draft-4265",
    revision: 2,
    brief: "Build a launch plan",
    status: "draft",
    inputs: {},
    tasks: [],
    assumptions: [],
    missing_questions: []
  };
  const sandbox = intakeSandbox(async (url, options) => {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    calls.push({ url, method, body });
    if (url === "/api/project-planning/turn" && method === "POST") {
      return response(200, { draft_id: draft.id, draft, operation: "create", answer: null });
    }
    if (url === "/api/project-planning/drafts") return response(200, []);
    if (url.startsWith("/api/project-planning/drafts/") && method === "GET") {
      return response(200, draft);
    }
    if (url.endsWith("/question") && method === "POST") {
      return response(200, {
        draft,
        answer: { read_only: true, answer: "No change; the plan was not changed." }
      });
    }
    return response(404, { error: "not_found" });
  });

  // Planner: creates a draft through the typed Project planning turn endpoint.
  sandbox.nodes["project-intake-brief"].value = "Build a launch plan";
  sandbox.window.projectPlanningSubmit();
  await flush();
  const turn = calls.find((call) => call.url === "/api/project-planning/turn");
  assert.ok(turn, "planner submit calls the planning turn endpoint");
  assert.strictEqual(turn.method, "POST");
  assert.strictEqual(turn.body.brief, "Build a launch plan");
  assert.strictEqual(turn.body.automation_enabled, true);
  assert.strictEqual(turn.body.project_id, "p-4265");
  assert.strictEqual(calls.some((call) => call.url.endsWith("/publish")), false,
    "planner UI never publishes implicitly");

  // Read-only question: asks without changing the plan and announces read-only.
  sandbox.window.projectPlanningResume("draft-4265");
  await flush();
  sandbox.nodes["project-intake-question"].value = "Who is overloaded?";
  sandbox.window.projectPlanningAsk();
  await flush();
  const question = calls.find((call) => call.url.endsWith("/question"));
  assert.ok(question, "planner/read-only question uses the dedicated question endpoint");
  assert.strictEqual(question.method, "POST");
  assert.match(sandbox.nodes["project-intake-answer"].textContent, /Read-only answer/);
  assert.match(sandbox.nodes["project-intake-answer"].textContent, /not changed/);

  // Read-only viewer: server refusal maps to the localized viewer/manual path
  // and creates no draft, turn retry or publish mutation.
  const deniedCalls = [];
  const denied = intakeSandbox(async (url, options) => {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    deniedCalls.push({ url, method, body });
    if (url === "/api/project-planning/turn") {
      return response(403, {
        error: "viewer_read_only",
        message: "Viewer permissions are read-only; the brief is preserved for the manual project form.",
        manual_path: true,
        brief: body && body.brief
      });
    }
    return response(404, { error: "not_found" });
  });
  denied.nodes["project-intake-brief"].value = "Keep my brief for the manual form";
  denied.window.projectPlanningSubmit();
  await flush();
  assert.strictEqual(deniedCalls.length, 1);
  assert.strictEqual(deniedCalls[0].url, "/api/project-planning/turn");
  const viewerStatus = denied.nodes["project-intake-status"].innerHTML;
  assert.match(viewerStatus, /Viewer permissions are read-only/);
  assert.match(viewerStatus, /project-intake-error-manual/,
    "read-only refusal offers the manual form path");
  assert.strictEqual(denied.window.GBProjectPlanning.state.draft, null,
    "read-only refusal never creates a local draft");
  assert.strictEqual(deniedCalls.some((call) => call.url.includes("/publish")), false);
}

function reviewSandbox(fetchImpl) {
  const host = makeNode({ hidden: true });
  const document = {
    readyState: "loading",
    cookie: "csrf_token=csrf-4291",
    body: makeNode(),
    addEventListener() {},
    createElement() { return makeNode(); },
    getElementById(id) { return id === "project-planning-review" ? host : null; },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  };
  const window = {
    document,
    location: { search: "", hash: "" },
    addEventListener() {},
    fetch: fetchImpl,
    URLSearchParams,
    gbT(key, fallback) { return fallback; }
  };
  const sandbox = {
    window,
    document,
    fetch: fetchImpl,
    URLSearchParams,
    setTimeout,
    clearTimeout,
    console
  };
  let hooks = null;
  sandbox.console = console;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/project/project-planning-review-render.js"), sandbox, {
    filename: "project-planning-review-render.js"
  });
  vm.runInContext(read("botui/ui/suite/project/project-planning-review-api.js"), sandbox, {
    filename: "project-planning-review-api.js"
  });
  vm.runInContext(read("botui/ui/suite/project/project-planning-review-events.js"), sandbox, {
    filename: "project-planning-review-events.js"
  });
  // Capture the event hooks without needing a real DOM event dispatcher.
  vm.runInContext(`(function () {
    var original = window.ProjectPlanningBindEvents;
    window.ProjectPlanningBindEvents = function (host, capturedHooks) {
      original(host, capturedHooks);
      window.__capturedPlanningHooks = capturedHooks;
    };
  })();`, sandbox);
  vm.runInContext(read("botui/ui/suite/project/project-planning-review.js"), sandbox, {
    filename: "project-planning-review.js"
  });
  return {
    window,
    document,
    host,
    hooks: () => window.__capturedPlanningHooks || hooks
  };
}

async function testPlannerEditAndApproverPublish() {
  const calls = [];
  const draft = {
    id: "draft-4291",
    revision: 4,
    status: "draft",
    name: "Launch plan",
    brief: "Build a launch plan",
    inputs: {},
    tasks: [{
      id: "task-1", kind: "work", name: "Build", wbs: "1", duration_days: 2,
      effort: { low_hours: 8, high_hours: 12 }, pinned: false, locked: false
    }],
    allocations: { assignments: [], unfilled: [], capacity: [] },
    schedule: {
      project_start: "2026-09-07", project_finish: "2026-09-08", tasks: [],
      cost: { known_cost: 0, currency: "USD", partial: false },
      effort_by_discipline: [], critical_path: [], shortlist: []
    },
    assumptions: [], missing_questions: [], validation: { errors: [] },
    active_project_id: "project-4265",
    source_revision: 7,
    availability_snapshot_id: "snapshot-4265",
    export_capabilities: { xml: true, mpp: false, mpp_label: "XML only" }
  };
  let currentDraft = draft;
  const sandbox = reviewSandbox(async (url, options) => {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    calls.push({ url, method, body });
    if (url === "/api/project-planning/drafts/draft-4291" && method === "GET") {
      return response(200, currentDraft);
    }
    if (url.endsWith("/publish-preview")) {
      return response(200, { draft_id: draft.id, revision: currentDraft.revision, conflicts: [] });
    }
    if (url.endsWith("/tasks/edit")) {
      currentDraft = Object.assign({}, currentDraft, {
        revision: currentDraft.revision + 1,
        tasks: [Object.assign({}, currentDraft.tasks[0], { name: body.name })]
      });
      return response(200, currentDraft);
    }
    if (url.endsWith("/publish")) {
      return response(200, {
        idempotency_key: body.idempotency_key,
        draft_id: draft.id,
        draft_revision: body.revision,
        project_id: "project-4265",
        task_ids: ["task-1"],
        assignment_ids: [],
        resource_ids: [],
        revision_id: "rev-5",
        committed_at: "2026-09-07T00:00:00Z",
        reconciliation_state: "reconciled",
        downstream: [],
        goals_links: []
      });
    }
    return response(404, { error: "not_found" });
  });
  const Review = sandbox.window.ProjectPlanningReview;

  // Planner: loads/edits a draft row through the draft task edit endpoint.
  await Review.openDraft("draft-4291");
  const hooks = sandbox.hooks();
  assert.ok(hooks && typeof hooks.edit === "function", "planner edit hook is bound");
  assert.ok(typeof hooks.approve === "function", "approver publish hook is bound");
  assert.match(sandbox.host.innerHTML, /data-planning-edit/,
    "planner grid exposes editable task controls");
  const control = { value: "Build revised", disabled: false };
  await hooks.edit("task-1", "name", control);
  const editCall = calls.find((call) => call.url.endsWith("/tasks/edit"));
  assert.ok(editCall, "planner edit calls the task edit endpoint");
  assert.strictEqual(editCall.method, "POST");
  assert.deepStrictEqual(editCall.body, { task_id: "task-1", name: "Build revised" });
  assert.strictEqual(control.disabled, true, "saved edit control is replaced by the rerender");
  assert.strictEqual(Review.state.draft.revision, 5);
  assert.strictEqual(Review.state.draft.tasks[0].name, "Build revised");
  assert.strictEqual(Review.state.receipt, null, "planner edit never publishes");

  // Approver: publishes the exact bound revision with an idempotency key.
  await hooks.approve();
  const publishCall = calls.find((call) => call.url.endsWith("/publish"));
  assert.ok(publishCall, "approver publish calls the publish endpoint");
  assert.strictEqual(publishCall.method, "POST");
  assert.strictEqual(publishCall.body.revision, 5);
  assert.strictEqual(publishCall.body.active_project_id, "project-4265");
  assert.strictEqual(publishCall.body.source_revision, 7);
  assert.strictEqual(publishCall.body.availability_snapshot_id, "snapshot-4265");
  assert.strictEqual(publishCall.body.idempotency_key, "planning:draft-4291:r5");
  assert.deepStrictEqual(publishCall.body.notify_recipients, []);
  assert.strictEqual(publishCall.body.confirm_external_communication, false);
  assert.strictEqual(Review.state.receipt.project_id, "project-4265");
  assert.strictEqual(Review.state.draft.status, "published");
  assert.match(Review.state.statusMessage, /Published revision 5/);
  assert.match(sandbox.host.innerHTML, /planning-receipt/);
}

async function testReadOnlyReviewNeverClaimsSave() {
  const calls = [];
  const draft = {
    id: "draft-ro",
    revision: 3,
    status: "draft",
    name: "Read-only plan",
    brief: "Read only",
    inputs: {},
    tasks: [{ id: "task-ro", kind: "work", name: "Keep", wbs: "1", duration_days: 1 }],
    allocations: { assignments: [], unfilled: [], capacity: [] },
    schedule: {
      project_start: "2026-09-07", project_finish: "2026-09-07", tasks: [],
      cost: { known_cost: 0, currency: "USD", partial: false },
      effort_by_discipline: [], critical_path: []
    },
    assumptions: [], missing_questions: [], validation: { errors: [] },
    active_project_id: null,
    source_revision: null,
    availability_snapshot_id: null,
    export_capabilities: { xml: true, mpp: false, mpp_label: "XML only" }
  };
  const sandbox = reviewSandbox(async (url, options) => {
    const method = String((options && options.method) || "GET").toUpperCase();
    const body = options && options.body ? JSON.parse(options.body) : null;
    calls.push({ url, method, body });
    if (url === "/api/project-planning/drafts/draft-ro" && method === "GET") {
      return response(200, draft);
    }
    if (url.endsWith("/publish-preview")) return response(200, { conflicts: [] });
    if (url.endsWith("/tasks/edit")) {
      return response(403, { error: "viewer_read_only", message: "Viewer permissions are read-only" });
    }
    if (url.endsWith("/publish")) {
      return response(403, { error: "forbidden", message: "Forbidden" });
    }
    return response(404, { error: "not_found" });
  });
  const Review = sandbox.window.ProjectPlanningReview;
  await Review.openDraft("draft-ro");
  const hooks = sandbox.hooks();

  const editControl = { value: "Nope", disabled: false };
  await hooks.edit("task-ro", "name", editControl);
  assert.strictEqual(editControl.disabled, false);
  assert.match(Review.state.statusMessage, /read-only/i);
  assert.strictEqual(Review.state.draft.revision, 3);
  assert.strictEqual(Review.state.draft.tasks[0].name, "Keep");

  await hooks.approve();
  assert.strictEqual(Review.state.publishing, false);
  assert.strictEqual(Review.state.receipt, null, "read-only publish never claims a receipt");
  assert.strictEqual(Review.state.draft.status, "draft");
  assert.match(Review.state.statusMessage, /read-only/i);
  assert.strictEqual(Review.state.tone, "error");
  assert.doesNotMatch(sandbox.host.innerHTML, /planning-receipt/);
  assert.strictEqual(calls.some((call) => call.url.endsWith("/publish")), true);
}

(async () => {
  // Static source contracts for both Project role surfaces.
  const intake = read("botui/ui/suite/project/project-planning.js");
  const review = read("botui/ui/suite/project/project-planning-review.js");
  const render = read("botui/ui/suite/project/project-planning-review-render.js");
  assert.match(intake, /viewer_read_only/);
  assert.match(intake, /project-intake-error-manual/);
  assert.match(intake, /project-intake-question-readonly/);
  const api = read("botui/ui/suite/project/project-planning-review-api.js");
  assert.match(api, /isReadOnlyFailure/);
  assert.match(api, /viewer_read_only/);
  assert.match(review, /failureMessage/);
  assert.match(render, /data-planning-edit/);
  assert.match(render, /data-planning-approve/);
  assert.match(render, /data-planning-review-changed/);
  const growthPreview = read("botui/ui/suite/project/project-growth-preview.js");
  assert.match(growthPreview, /plan\.review\?\.can_edit === true && plan\.status === "draft"/);
  assert.match(growthPreview, /field\.disabled = !editable/,
    "growth preview fields are read-only unless the reviewer can edit a draft");
  assert.match(growthPreview, /editable \? "notice" : "readonly"/);

  await testPlannerAndReadOnlyIntake();
  await testPlannerEditAndApproverPublish();
  await testReadOnlyReviewNeverClaimsSave();
  console.log("Project planner/approver/read-only role UI offline: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
