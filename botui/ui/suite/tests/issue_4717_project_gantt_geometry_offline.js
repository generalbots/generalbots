#!/usr/bin/env node
"use strict";
/*
 * #4717 — offline Node regression for the Project UI consumer of the additive
 * timeline `gantt_geometry` payload and the read-only drag-preview refusal.
 *
 * Run: node botui/ui/suite/tests/issue_4717_project_gantt_geometry_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const {
  ROOT, read, makeSandbox, task, fixtureTasks, makeGeometry
} = require("./fixtures/project/project_gantt_geometry_support.js");
const plain = (value) => JSON.parse(JSON.stringify(value));
function testNormalizationBounds() {
  const G = makeSandbox().ProjectGanttGeometry;
  const tasks = fixtureTasks();
  const fixture = makeGeometry(G, tasks, { baseline: true, dependencies: true });
  const normalized = G.normalize(fixture);
  assert.ok(normalized);
  assert.strictEqual(normalized.zoom, "day");
  assert.strictEqual(normalized.rows.length, 3);
  assert.strictEqual(normalized.working_bands.length, 3);
  assert.strictEqual(normalized.dependency_endpoints.length, 1);
  assert.strictEqual(normalized.total_width_css_px, 400);

  const damages = [
    (g) => { g.zoom = "century"; },
    (g) => { g.px_per_day = 0; },
    (g) => { g.effective_end_day = g.effective_start_day - 1; },
    (g) => { g.rendered_days = 11; },
    (g) => { g.rendered_rows = 2; },
    (g) => { g.rows[0].uid = 0; },
    (g) => { g.rows[1].uid = g.rows[0].uid; },
    (g) => { g.rows[0].height_css_px = NaN; },
    (g) => { g.rows[0].bar.x_css_px = Infinity; },
    (g) => { g.rows[0].bar.width_css_px = 0; },
    (g) => { g.rows[0].bar.fill.r = 300; },
    (g) => { g.rows[2].milestone.visible = "yes"; },
    (g) => { g.rows[0].accessible_label = new Array(5000).join("x"); },
    (g) => { g.working_bands[1].start_day = 4; },
    (g) => { g.working_bands[0].x_css_px = -10; },
    (g) => { g.dependency_endpoints[0].predecessor_uid = 999; },
    (g) => { g.dependency_endpoints[0].kind = "start_to_start"; },
    (g) => { g.dependency_endpoints[0].lag_days = 1.5; }
  ];
  damages.forEach((damage) => {
    const damaged = JSON.parse(JSON.stringify(fixture));
    damage(damaged);
    assert.strictEqual(G.normalize(damaged), null, "malformed geometry must be rejected");
  });

  const tooMany = JSON.parse(JSON.stringify(fixture));
  tooMany.rows = new Array(G.MAX_ROWS + 1);
  assert.strictEqual(G.normalize(tooMany), null);
  const tooLong = JSON.parse(JSON.stringify(fixture));
  tooLong.effective_end_day = tooLong.effective_start_day + G.MAX_DAYS;
  tooLong.rendered_days = G.MAX_DAYS + 1;
  assert.strictEqual(G.normalize(tooLong), null);
  assert.strictEqual(G.normalize(null), null);
}

function testStableUidsAndViewProjection() {
  const G = makeSandbox().ProjectGanttGeometry;
  const tasks = fixtureTasks();
  const forward = G.taskUids(tasks);
  const reverse = G.taskUids(tasks.slice().reverse());
  assert.ok(forward && reverse);
  assert.deepStrictEqual(plain(forward.byTaskId), plain(reverse.byTaskId));
  assert.strictEqual(forward.byTaskId[String(tasks[1].id)], 500);
  assert.strictEqual(forward.byUid[500], String(tasks[1].id));
  const duplicate = task("00000000-0000-0000-0000-000000000099", "Duplicate", "2026-09-07", "2026-09-07", {
    source_uid: 500
  });
  const deduped = G.taskUids(tasks.concat([duplicate]));
  assert.strictEqual(deduped.byTaskId[String(tasks[1].id)], 500);
  assert.notStrictEqual(deduped.byTaskId[String(duplicate.id)], 500);
  assert.strictEqual(G.taskUids([{ id: "not-a-uuid" }]), null);

  const fixture = makeGeometry(G, tasks, { baseline: true, dependencies: true });
  const geometry = G.normalize(fixture);
  const view = G.buildView(geometry, tasks, {
    zoom: "week", pxPerDay: 18, visibleTaskIds: {
      [String(tasks[0].id)]: true,
      [String(tasks[1].id)]: true,
      [String(tasks[2].id)]: true
    }
  });
  assert.ok(view);
  assert.strictEqual(view.px_per_day, 18);
  assert.strictEqual(view.total_width_css_px, 180);
  assert.strictEqual(view.rows.length, 3);
  assert.strictEqual(view.rows[0].uid, forward.byTaskId[String(tasks[0].id)]);
  assert.strictEqual(view.rows[0].bar.width_css_px, 36);
  assert.strictEqual(view.rows[2].milestone.x_css_px, 4 * 40 * (18 / 40) + 20 * (18 / 40));
  assert.strictEqual(view.dependency_endpoints.length, 1);
  assert.strictEqual(view.dependency_endpoints[0].from_y_css_px, 18);
  assert.strictEqual(view.dependency_endpoints[0].to_y_css_px, 54);
  assert.strictEqual(view.working_bands.length, 3);
  assert.strictEqual(view.working_bands[1].x_css_px, 5 * 40 * (18 / 40));

  assert.deepStrictEqual(plain(G.hitTest(view, 10, 10)), {
    kind: "bar", uid: view.rows[0].uid, task_id: String(tasks[0].id),
    start_day: 0, end_day: 1, critical: true
  });
  assert.strictEqual(G.hitTest(view, 10, 10, { top: 36, left: 0 }).kind, "row");
  assert.strictEqual(G.hitTest(view, 10, 10, { top: 36, left: 0 }).task_id, String(tasks[1].id));
  const milestoneHit = G.hitTest(view, view.rows[2].milestone.x_css_px, 90);
  assert.strictEqual(milestoneHit.kind, "milestone");
  assert.strictEqual(milestoneHit.task_id, String(tasks[2].id));
  assert.strictEqual(G.hitTest(view, -1, 10), null);
  assert.strictEqual(G.hitTest(view, 9999, 10), null);
  const windowed = G.visibleWindow(view, { top: 36, left: 18 }, 18, 36);
  assert.deepStrictEqual(plain(windowed.rowUids), [view.rows[1].uid]);
  assert.strictEqual(windowed.startDay, 1);
  assert.strictEqual(windowed.endDay, 1);

  const collapsed = G.buildView(geometry, tasks, {
    zoom: "day", pxPerDay: 40,
    visibleTaskIds: {
      [String(tasks[0].id)]: true,
      [String(tasks[2].id)]: true
    }
  });
  assert.ok(collapsed);
  assert.deepStrictEqual(plain(collapsed.rows.map((row) => row.task_id)),
    [String(tasks[0].id), String(tasks[2].id)]);
  assert.strictEqual(collapsed.rows[1].top_css_px, 36);
  assert.strictEqual(collapsed.dependency_endpoints.length, 0);
  assert.strictEqual(collapsed.total_height_css_px, 72);

  const partialGeometry = JSON.parse(JSON.stringify(fixture));
  partialGeometry.rows = [partialGeometry.rows[0]];
  partialGeometry.rendered_rows = 1;
  partialGeometry.dependency_endpoints = [];
  assert.strictEqual(G.buildView(G.normalize(partialGeometry), tasks, {}), null,
    "incomplete rows fall back instead of fabricating missing tasks");
}

function testRenderConsumeAndFallback() {
  const ctx = makeSandbox({ dom: true, render: true });
  const G = ctx.ProjectGanttGeometry;
  const Render = ctx.ProjectGanttGeometryRender;
  assert.ok(G && Render);
  const tasks = fixtureTasks();
  const fixture = makeGeometry(G, tasks, { baseline: true, dependencies: true });
  ctx.currentProjectId = "project-1";
  ctx.currentTasks = tasks;
  ctx.selectedTask = { id: String(tasks[1].id) };
  ctx.currentProjectData = { status_date: "1970-01-07" };

  const geometry = Render.applyTimeline("project-1", { gantt_geometry: fixture }, tasks);
  assert.ok(geometry);
  assert.strictEqual(Render.consume(tasks, "week", {}), true);
  const body = ctx.document.getElementById("gantt-chart-body");
  const header = ctx.document.getElementById("gantt-timeline-header");
  assert.strictEqual(body.getAttribute("data-gantt-source"), "geometry");
  assert.strictEqual(header.getAttribute("data-gantt-source"), "geometry");
  assert.strictEqual(body.style.width, "180px");
  assert.strictEqual(header.style.width, "180px");
  assert.match(body.innerHTML, /data-gantt-uid="\d+"/);
  assert.match(body.innerHTML, new RegExp('data-task-id="' + tasks[0].id + '"'));
  assert.match(body.innerHTML, /gantt-band nonworking/);
  assert.match(body.innerHTML, /class="gantt-baseline-bar"/);
  assert.match(body.innerHTML, /class="gantt-milestone"/);
  assert.match(body.innerHTML, /class="gantt-arrow/);
  assert.match(body.innerHTML, /class="gantt-progress-line"/);
  assert.match(body.innerHTML, /gantt-row selected/);
  assert.strictEqual(ctx.filtersApplied, 1);
  assert.strictEqual(ctx.scrollSynced, 1);
  assert.strictEqual(ctx.selectionSynced, true);

  const changed = JSON.parse(JSON.stringify(tasks));
  changed[0].end_date = changed[0].endDate = "2026-09-12";
  assert.strictEqual(Render.consume(changed, "day", {}), false,
    "stale geometry after task changes falls back");

  const malformed = JSON.parse(JSON.stringify(fixture));
  malformed.effective_end_day = malformed.effective_start_day + G.MAX_DAYS;
  assert.strictEqual(Render.applyTimeline("project-1", { gantt_geometry: malformed }, tasks), null);
  assert.strictEqual(Render.consume(tasks, "week", {}), false,
    "malformed geometry falls back");

  assert.strictEqual(Render.applyTimeline("project-1", {}, tasks), null,
    "missing additive field falls back");
  ctx.currentProjectId = "project-2";
  Render.applyTimeline("project-1", { gantt_geometry: fixture }, tasks);
  assert.strictEqual(Render.consume(tasks, "week", {}), false,
    "geometry is project scoped");
}

async function testTimelineFetch() {
  const ctx = makeSandbox({ render: true });
  const Render = ctx.ProjectGanttGeometryRender;
  const tasks = fixtureTasks();
  const fixture = makeGeometry(ctx.ProjectGanttGeometry, tasks, {});
  let url = "";
  ctx.fetch = function (requested) {
    url = String(requested);
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ project_id: "project-1", gantt_geometry: fixture })
    });
  };
  const good = await Render.fetchTimeline("project-1");
  assert.ok(good);
  assert.strictEqual(url, "/api/projects/project-1/timeline");

  ctx.fetch = function () {
    return Promise.resolve({ ok: true, json: () => Promise.resolve({ project_id: "other" }) });
  };
  assert.strictEqual(await Render.fetchTimeline("project-1"), null);
  ctx.fetch = function () { return Promise.resolve({ ok: false, json: () => Promise.resolve({}) }); };
  assert.strictEqual(await Render.fetchTimeline("project-1"), null);
  ctx.fetch = function () { return Promise.reject(new Error("offline")); };
  assert.strictEqual(await Render.fetchTimeline("project-1"), null);
}

function testPreviewRefusalAndStatus() {
  const ctx = makeSandbox({ dom: true, render: true });
  const G = ctx.ProjectGanttGeometry;
  const Render = ctx.ProjectGanttGeometryRender;
  const unsupported = task("00000000-0000-0000-0000-000000000010", "Imported", "2026-09-07", "2026-09-08", {
    constraint_type: "start_no_earlier_than",
    constraint_date: "2026-09-07"
  });
  const before = JSON.stringify(unsupported);
  const refused = G.previewDrag(unsupported, 10, 11, { uid: 42 });
  assert.strictEqual(refused.ok, false);
  assert.strictEqual(refused.refused, true);
  assert.strictEqual(refused.code, "unsupported_constraint");
  assert.strictEqual(refused.uid, 42);
  assert.strictEqual(refused.applied, false);
  assert.match(refused.reason, /start_no_earlier_than/);
  assert.match(G.refusalMessage(refused), /No dates were changed/);
  assert.strictEqual(JSON.stringify(unsupported), before, "refusal must not mutate the task");

  const mustStart = task("00000000-0000-0000-0000-000000000011", "Gate", "2026-09-07", "2026-09-07", {
    is_milestone: true, constraint_type: "must_start_on", constraint_date: "2026-09-07"
  });
  const ok = G.previewDrag(mustStart, 4, 4, { uid: 43 });
  assert.strictEqual(ok.ok, true);
  assert.strictEqual(ok.applied, false);
  assert.strictEqual(ok.preview_only, true);
  assert.strictEqual(ok.requires_explicit_commit, true);
  assert.strictEqual(ok.preview.applied, false);

  const missingDate = task("00000000-0000-0000-0000-000000000012", "No date", "2026-09-07", "2026-09-07", {
    constraint_type: "must_start_on"
  });
  assert.strictEqual(G.previewDrag(missingDate, 4, 4, {}).code, "unsupported_constraint");
  assert.strictEqual(G.previewDrag(mustStart, 6, 4, {}).code, "invalid_range");
  const nonWorking = G.previewDrag(mustStart, 5, 5, {
    calendar: { working_weekdays: [true, true, true, true, true, false, false], holidays: [] }
  });
  assert.strictEqual(nonWorking.code, "non_working_start");

  const tasks = [unsupported, mustStart];
  ctx.currentProjectId = "project-1";
  ctx.currentTasks = tasks;
  const outcome = Render.requestPreview(String(unsupported.id), 1);
  assert.strictEqual(outcome.refused, true);
  const status = ctx.document.getElementById("project-gantt-preview-status");
  assert.strictEqual(status.getAttribute("data-tone"), "error");
  assert.strictEqual(status.getAttribute("data-refusal-code"), "unsupported_constraint");
  assert.match(status.textContent, /No dates were changed/);
  assert.strictEqual(JSON.stringify(unsupported), before, "UI refusal must not mutate the task");

  const listeners = ctx.document.listeners.keydown;
  assert.ok(listeners.length >= 1, "capture keydown guard is installed");
  let prevented = false;
  let stopped = false;
  const bar = {
    closest(selector) {
      if (selector === ".gantt-bar, .gantt-milestone") return bar;
      if (selector === ".gantt-row") return { getAttribute: () => String(unsupported.id) };
      return null;
    },
    getAttribute(name) { return name === "data-task-id" ? String(unsupported.id) : null; }
  };
  listeners[0].fn({
    altKey: true, key: "ArrowRight", target: bar,
    preventDefault() { prevented = true; },
    stopImmediatePropagation() { stopped = true; },
    stopPropagation() { stopped = true; }
  });
  assert.strictEqual(prevented, true);
  assert.strictEqual(stopped, true);
  assert.strictEqual(JSON.stringify(unsupported), before);
}

function testStaticWiring() {
  const html = read("botui/ui/suite/project/project.html");
  const order = [
    "project-gantt-geometry-normalize.js",
    "project-gantt-geometry.js",
    "project-gantt-geometry-preview.js",
    "project-gantt-geometry-render.js",
    "project-gantt.js",
    "project-state_a.js"
  ];
  let previous = -1;
  order.forEach((name) => {
    const at = html.indexOf(name);
    assert.ok(at > previous, name + " loads in consumer order");
    previous = at;
  });
  assert.ok(html.includes('id="project-gantt-preview-status"'));
  const gantt = read("botui/ui/suite/project/project-gantt.js");
  assert.match(gantt, /ProjectGanttGeometryRender\.consume\(allTasks, zoom/);
  assert.match(gantt, /window\.ganttRenderHeader = ganttRenderHeader/);
  assert.match(gantt, /window\.syncGanttScroll = syncGanttScroll/);
  const state = read("botui/ui/suite/project/project-state_a.js");
  assert.match(state, /ProjectGanttGeometryRender\.fetchTimeline\(projectId\)/);
  assert.match(state, /ProjectGanttGeometryRender\.applyTimeline\(projectId, timelineView, tasks\)/);
  assert.match(state, /ProjectGanttGeometryRender\.clear\(\)/);
}

async function main() {
  testNormalizationBounds();
  testStableUidsAndViewProjection();
  testRenderConsumeAndFallback();
  await testTimelineFetch();
  testPreviewRefusalAndStatus();
  testStaticWiring();
  console.log("#4717 project gantt geometry offline checks: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
