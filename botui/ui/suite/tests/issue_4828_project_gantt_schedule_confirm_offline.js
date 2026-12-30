#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline Project Gantt explicit confirm, stale conflict, refusal and
 * drag/keyboard/key-fallback wiring regression.
 *
 * Run: node botui/ui/suite/tests/issue_4828_project_gantt_schedule_confirm_offline.js
 */
const assert = require("assert");
const path = require("path");
const {
  ROOT, PROJECT, read, plain, TASK_ID, PROJECT_ID,
  task, updatedTask, makeSandbox, wait
} = require("./issue_4828_project_gantt_schedule_ui_offline.js");

async function testConfirmPayloadAndSuccess() {
  const box = makeSandbox({ responses: [{
    ok: true, status: 200, body: {
      project_id: PROJECT_ID, task_id: TASK_ID, task_uid: 1,
      mode: "confirm", preview_only: false, requires_explicit_commit: false,
      accepted: true, refused: false, applied: true, durable: true,
      base_revision: 5, resulting_revision: 6,
      old: { start_date: "2026-09-07", end_date: "2026-09-08", duration_days: 2 },
      new: { start_date: "2026-09-08", end_date: "2026-09-09", duration_days: 2 },
      warnings: [], refusal: null, code: null, reason: null,
      task: updatedTask(task(TASK_ID, "Design", "2026-09-07", "2026-09-08"),
        "2026-09-08", "2026-09-09")
    }
  }] });
  const Review = box.context.ProjectGanttScheduleReview;
  const preview = await Review.previewNudge(TASK_ID, 1);
  assert.strictEqual(box.requests.length, 0, "preview performs zero requests");
  assert.strictEqual(preview.engine, "local");
  const savedStartDay = preview.start_day;
  const savedEndDay = preview.end_day;
  const result = await Review.confirmDraft();
  assert.strictEqual(result.ok, true);
  assert.strictEqual(result.applied, true);
  assert.strictEqual(box.requests.length, 1);
  const request = box.requests[0];
  assert.strictEqual(request.method, "POST");
  assert.strictEqual(request.url,
    "/api/projects/" + PROJECT_ID + "/tasks/" + TASK_ID + "/schedule-change");
  assert.strictEqual(request.credentials, "same-origin");
  assert.strictEqual(request.headers["Content-Type"], "application/json");
  assert.strictEqual(request.headers["X-CSRF-Token"], "csrf-4828");
  assert.strictEqual(request.body.confirm, true);
  assert.strictEqual(request.body.base_revision, 5);
  assert.strictEqual(request.body.proposed_start_day, savedStartDay);
  assert.strictEqual(request.body.proposed_end_day, savedEndDay);
  assert.strictEqual(request.body.task_uid, preview.task_uid);
  assert.ok(preview.task_uid > 0);
  assert.ok(!Object.prototype.hasOwnProperty.call(request.body, "proposed_start_date"),
    "server rejects mixed day/date proposals");
  assert.strictEqual(request.body.applied, undefined);
  assert.strictEqual(box.requests.filter((item) => item.method === "PUT").length, 0);
  assert.strictEqual(box.tasks[0].start_date, "2026-09-08");
  assert.strictEqual(box.tasks[0].end_date, "2026-09-09");
  assert.strictEqual(box.context.currentProjectData.revision, 6);
  assert.strictEqual(Review.currentDraft(), null);
  assert.strictEqual(box.review.hidden, true);
  assert.strictEqual(box.status.getAttribute("data-tone"), "success");
  assert.strictEqual(box.status.getAttribute("data-applied"), "true");
  assert.strictEqual(box.status.getAttribute("data-resulting-revision"), "6");
  assert.ok(box.renders.length >= 1, "confirmed task refreshes project views");
}

async function testRefusedAndStaleConfirmPreserveDraft() {
  // Confirm refusal (e.g. server-side non_working_start).
  const refusedBox = makeSandbox({ responses: [{
    ok: false, status: 400, body: {
      error: "Gantt schedule change refused", code: "non_working_start",
      refused: true, accepted: false, applied: false, durable: false,
      preview_only: true, requires_explicit_commit: true,
      refusal: { code: "non_working_start", reason: "Proposed start is a non-working day" }
    }
  }] });
  const refusedReview = refusedBox.context.ProjectGanttScheduleReview;
  await refusedReview.previewNudge(TASK_ID, 1);
  const refusedBefore = JSON.stringify(refusedBox.tasks[0]);
  const refusedResult = await refusedReview.confirmDraft();
  assert.strictEqual(refusedResult.ok, false);
  assert.strictEqual(refusedResult.refused, true);
  assert.strictEqual(refusedResult.code, "non_working_start");
  assert.strictEqual(refusedResult.draftKept, true);
  assert.strictEqual(refusedBox.requests.length, 1);
  assert.strictEqual(refusedBox.requests[0].method, "POST");
  assert.strictEqual(refusedBox.requests[0].body.confirm, true);
  assert.strictEqual(refusedBox.requests[0].body.base_revision, 5);
  assert.strictEqual(JSON.stringify(refusedBox.tasks[0]), refusedBefore);
  assert.strictEqual(refusedBox.context.currentProjectData.revision, 5);
  assert.ok(refusedReview.currentDraft(), "refusal keeps the draft");
  assert.strictEqual(refusedBox.review.hidden, false);
  assert.strictEqual(refusedBox.review.getAttribute("data-state"), "refused");
  assert.strictEqual(refusedBox.review.getAttribute("data-refusal-code"), "non_working_start");
  assert.strictEqual(refusedBox.status.getAttribute("data-tone"), "error");
  assert.strictEqual(refusedBox.status.getAttribute("data-refusal-code"), "non_working_start");
  assert.match(refusedBox.status.textContent, /No dates were changed/);

  // Stale revision conflict (409) keeps both draft and original task.
  const staleBox = makeSandbox({ responses: [{
    ok: false, status: 409, body: {
      error: "The project changed since this edit was prepared.",
      code: "revision_conflict", durable: false, applied: false,
      expected_revision: 5, current_revision: 7
    }
  }] });
  const staleReview = staleBox.context.ProjectGanttScheduleReview;
  await staleReview.previewNudge(TASK_ID, 1);
  const staleDraft = plain(staleReview.currentDraft());
  const staleTask = JSON.stringify(staleBox.tasks[0]);
  const staleResult = await staleReview.confirmDraft();
  assert.strictEqual(staleResult.ok, false);
  assert.strictEqual(staleResult.conflict, true);
  assert.strictEqual(staleResult.code, "revision_conflict");
  assert.strictEqual(staleResult.draftKept, true);
  assert.strictEqual(staleBox.requests.length, 1);
  assert.strictEqual(staleBox.requests[0].body.base_revision, 5);
  assert.strictEqual(staleBox.requests[0].body.confirm, true);
  assert.strictEqual(JSON.stringify(staleBox.tasks[0]), staleTask,
    "stale conflict must not mutate the original task");
  assert.strictEqual(staleBox.context.currentProjectData.revision, 5,
    "stale conflict must not advance the local revision");
  const staleDraftAfter = plain(staleReview.currentDraft());
  ["projectId", "taskId", "taskName", "taskUid", "oldStartDate", "oldEndDate",
    "proposedStartDay", "proposedEndDay", "proposedStartDate", "proposedEndDate",
    "baseRevision", "warnings", "engine"].forEach((key) => {
    assert.deepStrictEqual(staleDraftAfter[key], staleDraft[key],
      "stale conflict preserves draft field " + key);
  });
  assert.strictEqual(staleBox.review.hidden, false);
  assert.strictEqual(staleBox.review.getAttribute("data-state"), "conflict");
  assert.strictEqual(staleBox.review.getAttribute("data-conflict-code"), "revision_conflict");
  assert.strictEqual(staleBox.status.getAttribute("data-tone"), "error");
  assert.strictEqual(staleBox.status.getAttribute("data-conflict-code"), "revision_conflict");
  assert.strictEqual(staleBox.status.getAttribute("data-expected-revision"), "5");
  assert.strictEqual(staleBox.status.getAttribute("data-current-revision"), "7");
  assert.match(staleBox.status.textContent, /Expected revision 5, current revision 7/);
  assert.strictEqual(staleBox.requests.filter((item) => item.method === "PUT").length, 0);
  staleReview.discardDraft();
  assert.strictEqual(staleReview.currentDraft(), null);
  assert.strictEqual(staleBox.review.hidden, true);
  assert.strictEqual(JSON.stringify(staleBox.tasks[0]), staleTask);
}

async function testKeyboardDragAndSafeFallback() {
  const box = makeSandbox();
  const Review = box.context.ProjectGanttScheduleReview;
  const before = JSON.stringify(box.tasks[0]);
  const bar = {
    closest(selector) {
      if (selector === ".gantt-bar, .gantt-milestone") return bar;
      if (selector === ".gantt-row") return { getAttribute: () => TASK_ID };
      return null;
    },
    getAttribute(name) {
      return name === "data-task-id" ? TASK_ID : null;
    }
  };
  let prevented = false;
  let stopped = false;
  const keyEvent = {
    altKey: true, key: "ArrowRight", target: bar,
    preventDefault() { prevented = true; },
    stopImmediatePropagation() { stopped = true; },
    stopPropagation() { stopped = true; }
  };
  box.listeners.keydown.forEach((entry) => entry.fn(keyEvent));
  await wait(20);
  assert.strictEqual(prevented, true);
  assert.strictEqual(stopped, true);
  assert.strictEqual(box.requests.length, 0);
  assert.strictEqual(JSON.stringify(box.tasks[0]), before);
  assert.ok(Review.currentDraft(), "keyboard nudge opens the review draft");
  assert.strictEqual(Review.currentDraft().source, "keyboard");
  Review.discardDraft();

  // Pointer/mouse drag preview uses the same non-mutating review flow.
  const down = box.listeners.mousedown[0].fn;
  const move = box.listeners.mousemove[0].fn;
  const up = box.listeners.mouseup[0].fn;
  down({ button: 0, clientX: 100, target: bar });
  move({ clientX: 180, target: bar });
  up({ clientX: 180, target: bar });
  await wait(20);
  assert.strictEqual(box.requests.length, 0);
  assert.strictEqual(JSON.stringify(box.tasks[0]), before);
  const dragDraft = Review.currentDraft();
  assert.ok(dragDraft);
  assert.strictEqual(dragDraft.source, "drag");
  assert.strictEqual(dragDraft.proposedStartDate, "2026-09-09");

  // task-sheet-edit.nudgeTask delegates to the preview flow (never legacy PUT).
  const editBox = makeSandbox();
  const editBefore = JSON.stringify(editBox.tasks[0]);
  const editResult = await editBox.context.ProjectTaskSheetEdit.nudgeTask(TASK_ID, 1);
  assert.strictEqual(editResult.ok, true);
  assert.strictEqual(editBox.requests.length, 0);
  assert.strictEqual(JSON.stringify(editBox.tasks[0]), editBefore);
  assert.ok(editBox.context.ProjectGanttScheduleReview.currentDraft());

  // Without a preview controller, nudgeTask fails closed without any PUT.
  const fallbackBox = makeSandbox({ includeReview: false });
  const fallbackBefore = JSON.stringify(fallbackBox.tasks[0]);
  await fallbackBox.context.ProjectTaskSheetEdit.nudgeTask(TASK_ID, 1);
  assert.strictEqual(fallbackBox.requests.length, 0);
  assert.strictEqual(JSON.stringify(fallbackBox.tasks[0]), fallbackBefore);
  assert.strictEqual(fallbackBox.statuses[0].tone, "error");
}

function testStaticWiring() {
  const html = read(path.join(ROOT, "botui/ui/suite"), "project/project.html");
  const order = [
    "project-gantt-geometry-preview.js",
    "project-gantt-wasm-codec.js",
    "project-gantt-wasm-render-codec.js",
    "project-gantt-wasm-client.js",
    "project-gantt-schedule-core.js",
    "project-gantt-schedule-ui.js",
    "project-gantt-schedule-review.js",
    "project-gantt-geometry-render.js",
    "project-gantt.js",
    "project-task-sheet-edit.js"
  ];
  let previous = -1;
  order.forEach((name) => {
    const at = html.indexOf(name);
    assert.ok(at > previous, name + " loads in wiring order");
    previous = at;
  });
  assert.ok(html.includes('id="project-gantt-schedule-review"'));
  const review = read(PROJECT, "project-gantt-schedule-review.js");
  const core = read(PROJECT, "project-gantt-schedule-core.js");
  const render = read(PROJECT, "project-gantt-geometry-render.js");
  const edit = read(PROJECT, "project-task-sheet-edit.js");
  assert.ok(review.includes("/schedule-change"));
  assert.ok(review.includes("confirm: true"));
  assert.ok(review.includes("base_revision"));
  assert.ok(!/"PUT"/.test(review) && !/method:\s*['"]PUT/.test(review));
  assert.ok(core.includes("previewWithEngine"));
  assert.ok(core.includes("previewDrag"));
  assert.ok(render.includes("ProjectGanttScheduleReview"));
  assert.match(render, /review\.previewNudge\(taskId, direction\)/);
  assert.match(edit, /review\.previewNudge\(taskId, days\)/);
  assert.match(edit, /applyScheduleResult: applyScheduleResult/);
  assert.ok(!/putTaskPatch\(taskId, patch\)\.then/.test(edit.slice(
    edit.indexOf("function nudgeTask"), edit.indexOf("function applyScheduleResult"))));
}

async function main() {
  await testConfirmPayloadAndSuccess();
  await testRefusedAndStaleConfirmPreserveDraft();
  await testKeyboardDragAndSafeFallback();
  testStaticWiring();
  console.log("#4828 project Gantt schedule confirm offline checks: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
