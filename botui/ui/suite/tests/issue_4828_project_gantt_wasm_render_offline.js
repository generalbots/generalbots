#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline production-caller regression for Project Gantt WASM render.
 * Verifies the timeline geometry consumer asks ProjectGanttScheduleCore to
 * run gb_gantt_render through the worker client, validates the decoded
 * geometry through the shared normalizer, paints `data-gantt-source="wasm-render"`,
 * and keeps the native geometry paint when WASM is unavailable/fails.
 *
 * Run: node botui/ui/suite/tests/issue_4828_project_gantt_wasm_render_offline.js
 */
const assert = require("assert");
const {
  PROJECT_ID, makeSandbox, wait
} = require("./issue_4828_project_gantt_schedule_ui_offline.js");
const { makeGeometry } = require("./fixtures/project/project_gantt_geometry_support.js");

const plain = (value) => JSON.parse(JSON.stringify(value));
const PX = { day: 40, week: 18, month: 6, quarter: 2 };

function fill(critical, baseline) {
  if (baseline) return { r: 107, g: 114, b: 128, a: 255 };
  return critical ? { r: 220, g: 38, b: 38, a: 255 } : { r: 37, g: 99, b: 235, a: 255 };
}

function fakeRender(schedule, view) {
  const px = PX[view.zoom] || 40;
  const rowHeight = view.row_height_css_px || 36;
  const start = view.visible_start_day - view.date_margin_days;
  const end = view.visible_end_day + view.date_margin_days;
  const rows = schedule.tasks.slice(view.first_visible_row).map((task, index) => {
    const bar = task.is_milestone ? null : {
      start_day: task.start_day, end_day: task.end_day,
      x_milli_css_px: Math.round((task.start_day - start) * px * 1000),
      width_milli_css_px: Math.round((task.end_day - task.start_day + 1) * px * 1000),
      critical: !!task.is_critical, fill: fill(task.is_critical, false)
    };
    const milestone = task.is_milestone ? {
      day: task.start_day,
      x_milli_css_px: Math.round(((task.start_day - start) * px + px / 2) * 1000),
      size_milli_css_px: 10000, visible: true,
      critical: !!task.is_critical, fill: fill(task.is_critical, false)
    } : null;
    const baseline = task.baseline ? {
      start_day: task.baseline.start_day, end_day: task.baseline.end_day,
      x_milli_css_px: Math.round((task.baseline.start_day - start) * px * 1000),
      width_milli_css_px: Math.round((task.baseline.end_day - task.baseline.start_day + 1) * px * 1000),
      critical: false, fill: fill(false, true)
    } : null;
    return {
      uid: task.uid, name: task.name, depth: task.depth,
      top_milli_css_px: Math.round(index * rowHeight * 1000),
      height_milli_css_px: Math.round(rowHeight * 1000),
      bar: bar, baseline_bar: baseline, milestone: milestone,
      accessible_label: task.name + " (task " + task.uid + ")"
    };
  });
  const bands = [];
  for (let day = start; day <= end; day += 1) {
    const weekday = ((day % 7) + 7) % 7;
    bands.push({
      start_day: day, end_day: day,
      working: weekday < 5, holiday: false,
      x_milli_css_px: Math.round((day - start) * px * 1000),
      width_milli_css_px: Math.round(px * 1000)
    });
  }
  const rowIndex = Object.create(null);
  rows.forEach((row, index) => { rowIndex[row.uid] = index * rowHeight; });
  const dependencies = schedule.dependencies.map((dep) => ({
    predecessor_uid: dep.predecessor_uid, successor_uid: dep.successor_uid,
    code: dep.kind === "SS" ? "SS" : dep.kind === "FF" ? "FF"
      : dep.kind === "SF" ? "SF" : "FS",
    kind: dep.kind === "SS" ? "start_to_start" : dep.kind === "FF" ? "finish_to_finish"
      : dep.kind === "SF" ? "start_to_finish" : "finish_to_start",
    from_x_milli_css_px: Math.round(start * px * 1000),
    from_y_milli_css_px: Math.round(((rowIndex[dep.predecessor_uid] || 0) + rowHeight / 2) * 1000),
    to_x_milli_css_px: Math.round(end * px * 1000),
    to_y_milli_css_px: Math.round(((rowIndex[dep.successor_uid] || 0) + rowHeight / 2) * 1000),
    lag_days: dep.lag_days
  }));
  return {
    ok: true, zoom: view.zoom, px_per_day_milli: Math.round(px * 1000),
    effective_start_day: start, effective_end_day: end,
    rendered_days: bands.length, rendered_rows: rows.length,
    rows: rows, working_bands: bands, dependency_endpoints: dependencies
  };
}

function wasmRenderStub(box, options) {
  options = options || {};
  const calls = [];
  box.context.ProjectGanttWasmClient = {
    createWorkerClient(workerUrl, clientOptions) {
      calls.push({ workerUrl, clientOptions });
      return {
        init(initOptions) {
          calls.push({ initOptions });
          if (options.initError) return Promise.reject(new Error("init failed"));
          return Promise.resolve({ protocolVersion: 1 });
        },
        previewDrag() { return Promise.reject(new Error("unused")); },
        render(schedule, view) {
          calls.push({ schedule: plain(schedule), view: plain(view) });
          if (options.renderError) return Promise.reject(new Error("render failed"));
          if (options.malformed) return Promise.resolve({ ok: true });
          return Promise.resolve(fakeRender(schedule, view));
        },
        dispose() {}
      };
    }
  };
  return calls;
}

function setupBox(options) {
  const box = makeSandbox();
  box.context.currentProjectId = PROJECT_ID;
  box.context.currentProjectData = {
    id: PROJECT_ID, revision: 5,
    settings: { working_days: ["mon", "tue", "wed", "thu", "fri"] }
  };
  const fixture = makeGeometry(box.context.ProjectGanttGeometry, box.tasks, {
    baseline: true, dependencies: true
  });
  const calls = wasmRenderStub(box, options);
  const Render = box.context.ProjectGanttGeometryRender;
  const geometry = Render.applyTimeline(PROJECT_ID, { gantt_geometry: fixture }, box.tasks);
  assert.ok(geometry);
  return { box, fixture, calls, Render };
}

async function testWasmRenderProductionCaller() {
  const { box, fixture, calls, Render } = setupBox();
  const body = box.elements["gantt-chart-body"];
  const header = box.elements["gantt-timeline-header"];
  const beforeTasks = JSON.stringify(box.tasks);
  assert.strictEqual(Render.consume(box.tasks, "day", {}), true);
  assert.strictEqual(body.getAttribute("data-gantt-source"), "geometry");
  await wait(30);
  assert.strictEqual(body.getAttribute("data-gantt-source"), "wasm-render");
  assert.strictEqual(header.getAttribute("data-gantt-source"), "wasm-render");
  assert.strictEqual(body.getAttribute("data-gantt-wasm"), "ok");
  const renderCall = calls.find((call) => call.schedule && call.view);
  assert.ok(renderCall, "production consumer called client.render(schedule, view)");
  assert.strictEqual(renderCall.schedule.tasks.length, box.tasks.length);
  assert.strictEqual(renderCall.schedule.tasks[0].name, "Design");
  assert.ok(renderCall.schedule.tasks[0].baseline, "baseline included in render schedule");
  assert.strictEqual(renderCall.schedule.dependencies.length, 1);
  assert.deepStrictEqual(renderCall.view, {
    visible_start_day: fixture.effective_start_day,
    visible_end_day: fixture.effective_end_day,
    zoom: "day", row_height_css_px: 36, first_visible_row: 0,
    visible_rows: box.tasks.length, collapsed_uids: [],
    date_margin_days: 0, row_margin: 0,
    max_days: Math.max(120, fixture.rendered_days),
    max_rows: 80
  });
  assert.match(body.innerHTML, /data-gantt-uid="\d+"/);
  assert.match(body.innerHTML, new RegExp('data-task-id="' + box.tasks[0].id + '"'));
  assert.match(body.innerHTML, /class="gantt-baseline-bar"/);
  assert.match(body.innerHTML, /class="gantt-arrow/);
  assert.strictEqual(JSON.stringify(box.tasks), beforeTasks,
    "render does not mutate task input");
}

async function testWasmRenderFailuresKeepNativeGeometry() {
  for (const options of [{ renderError: true }, { malformed: true }]) {
    const { box, Render } = setupBox(options);
    const body = box.elements["gantt-chart-body"];
    const header = box.elements["gantt-timeline-header"];
    assert.strictEqual(Render.consume(box.tasks, "day", {}), true);
    await wait(30);
    assert.strictEqual(body.getAttribute("data-gantt-source"), "geometry");
    assert.strictEqual(header.getAttribute("data-gantt-source"), "geometry");
    assert.strictEqual(body.getAttribute("data-gantt-wasm"), null);
    assert.match(body.innerHTML, new RegExp('data-task-id="' + box.tasks[0].id + '"'));
  }
  // Without a WASM client the sync native geometry path is never blocked.
  const box = makeSandbox();
  box.context.currentProjectId = PROJECT_ID;
  const fixture = makeGeometry(box.context.ProjectGanttGeometry, box.tasks, {
    baseline: true, dependencies: true
  });
  box.context.ProjectGanttWasmClient = undefined;
  const Render = box.context.ProjectGanttGeometryRender;
  Render.applyTimeline(PROJECT_ID, { gantt_geometry: fixture }, box.tasks);
  assert.strictEqual(Render.consume(box.tasks, "day", {}), true);
  assert.strictEqual(box.elements["gantt-chart-body"].getAttribute("data-gantt-source"),
    "geometry");
}

async function main() {
  await testWasmRenderProductionCaller();
  await testWasmRenderFailuresKeepNativeGeometry();
  console.log("#4828 project Gantt WASM render production caller offline checks: PASS");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
