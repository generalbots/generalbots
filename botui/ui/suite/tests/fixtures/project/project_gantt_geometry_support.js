"use strict";
/* Shared offline DOM/fixture support for issue_4717 project Gantt geometry tests. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const SCRIPT_DIR = "botui/ui/suite/project/";
const MODULES = [
  "project-gantt-geometry-normalize.js",
  "project-gantt-geometry.js",
  "project-gantt-geometry-preview.js"
];
const RENDER = "project-gantt-geometry-render.js";
const plain = (value) => JSON.parse(JSON.stringify(value));

function makeElement(tag, id) {
  return {
    tagName: tag || "DIV",
    id: id || "",
    className: "",
    innerHTML: "",
    textContent: "",
    style: {},
    attrs: Object.create(null),
    children: [],
    parentElement: null,
    scrollTop: 0,
    checked: true,
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return this.attrs[name] == null ? null : this.attrs[name]; },
    appendChild(child) { child.parentElement = this; this.children.push(child); return child; },
    insertBefore(child, before) {
      child.parentElement = this;
      const index = this.children.indexOf(before);
      if (index < 0) this.children.push(child);
      else this.children.splice(index, 0, child);
      return child;
    },
    addEventListener() {}
  };
}

function makeSandbox(options) {
  options = options || {};
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number,
    isFinite, isNaN, parseInt, parseFloat, encodeURIComponent, Map, Set
  };
  context.window = context;
  context.globalThis = context;
  if (options.dom) {
    const elements = Object.create(null);
    const header = makeElement("DIV", "gantt-timeline-header");
    const body = makeElement("DIV", "gantt-chart-body");
    const chartShell = makeElement("DIV");
    const host = makeElement("DIV", "gantt-view");
    const status = makeElement("DIV", "project-gantt-preview-status");
    const root = makeElement("DIV", "gantt-chart-body");
    chartShell.appendChild(body);
    host.appendChild(chartShell);
    status.parentElement = host;
    ["gantt-timeline-header", "gantt-chart-body", "project-gantt-preview-status",
      "gantt-view", "show-critical"].forEach((id) => {
      elements[id] = id === "gantt-timeline-header" ? header
        : id === "gantt-chart-body" ? body
          : id === "project-gantt-preview-status" ? status
            : id === "gantt-view" ? host : makeElement("INPUT", id);
    });
    const listeners = { keydown: [] };
    context.document = {
      readyState: "complete",
      elements,
      listeners,
      getElementById(id) { return elements[id] || null; },
      querySelector(selector) {
        if (selector === ".gantt-table") return root;
        if (selector === ".project-app") return host;
        return null;
      },
      createElement(tag) { return makeElement(tag); },
      addEventListener(type, fn, capture) {
        if (!listeners[type]) listeners[type] = [];
        listeners[type].push({ fn, capture: !!capture });
      }
    };
    context.GANTT_ROW_HEIGHT = 36;
    context.applyGanttFilters = function () { context.filtersApplied = (context.filtersApplied || 0) + 1; };
    context.syncGanttScroll = function () { context.scrollSynced = (context.scrollSynced || 0) + 1; };
    context.ganttRenderHeader = function () { return '<div class="timeline-day">header</div>'; };
    context.ProjectTaskSheet = {
      selectedTask() { return context.selectedTask || null; },
      isSummary() { return false; },
      syncGanttSelection() { context.selectionSynced = true; }
    };
    context.currentProjectData = { status_date: "2026-09-09" };
  }
  vm.createContext(context);
  MODULES.forEach((file) => {
    vm.runInContext(read(SCRIPT_DIR + file), context, { filename: file });
  });
  if (options.render) {
    vm.runInContext(read(SCRIPT_DIR + RENDER), context, { filename: RENDER });
  }
  return context;
}

function task(id, name, start, end, extra) {
  return Object.assign({
    id: id,
    name: name,
    start_date: start,
    end_date: end,
    startDate: start,
    endDate: end,
    percent_complete: 25,
    is_milestone: false,
    is_summary: false,
    is_critical: false,
    dependencies: []
  }, extra || {});
}

function fixtureTasks() {
  return [
    task("00000000-0000-0000-0000-000000000001", "Design", "2026-09-07", "2026-09-08", {
      is_critical: true
    }),
    task("00000000-0000-0000-0000-000000000002", "Build", "2026-09-09", "2026-09-10", {
      source_uid: 500
    }),
    task("00000000-0000-0000-0000-000000000003", "Launch", "2026-09-11", "2026-09-11", {
      is_milestone: true, percent_complete: 100
    })
  ];
}

function fill(r, g, b) {
  return { r, g, b, a: 255 };
}

function makeGeometry(G, tasks, options) {
  options = options || {};
  const uids = G.taskUids(tasks);
  assert.ok(uids, "fixture tasks have valid UUIDs");
  const px = 40;
  const startDay = 0;
  const endDay = 9;
  const span = endDay - startDay + 1;
  const rows = tasks.map((t, index) => {
    const uid = uids.byTaskId[String(t.id)];
    const isMilestone = !!t.is_milestone;
    const barStart = index * 2;
    const barEnd = barStart + 1;
    const row = {
      uid: uid,
      name: t.name,
      depth: index,
      top_css_px: index * 36,
      height_css_px: 36,
      bar: null,
      baseline_bar: null,
      milestone: null,
      accessible_label: t.name + " (task " + uid + ")"
    };
    if (isMilestone) {
      const day = 4;
      row.milestone = {
        day: day, x_css_px: day * px + px / 2, size_css_px: 10,
        visible: true, critical: !!t.is_critical, fill: fill(220, 38, 38)
      };
    } else {
      row.bar = {
        start_day: barStart, end_day: barEnd,
        x_css_px: barStart * px, width_css_px: 2 * px,
        critical: !!t.is_critical,
        fill: t.is_critical ? fill(220, 38, 38) : fill(37, 99, 235)
      };
    }
    if (options.baseline && index === 0) {
      row.baseline_bar = {
        start_day: 0, end_day: 0, x_css_px: 0, width_css_px: px,
        critical: false, fill: fill(107, 114, 128)
      };
    }
    return row;
  });
  const endpoints = [];
  if (options.dependencies && tasks.length >= 2) {
    endpoints.push({
      predecessor_uid: uids.byTaskId[String(tasks[0].id)],
      successor_uid: uids.byTaskId[String(tasks[1].id)],
      kind: "finish_to_start", code: "FS",
      from_x_css_px: 2 * px, from_y_css_px: 18,
      to_x_css_px: 2 * px, to_y_css_px: 54, lag_days: 1
    });
  }
  return {
    zoom: "day",
    px_per_day: px,
    effective_start_day: startDay,
    effective_end_day: endDay,
    rendered_days: span,
    rendered_rows: rows.length,
    rows: rows,
    working_bands: [
      { start_day: 0, end_day: 4, working: true, holiday: false, x_css_px: 0, width_css_px: 5 * px },
      { start_day: 5, end_day: 6, working: false, holiday: false, x_css_px: 5 * px, width_css_px: 2 * px },
      { start_day: 7, end_day: 9, working: true, holiday: false, x_css_px: 7 * px, width_css_px: 3 * px }
    ],
    dependency_endpoints: endpoints
  };
}

module.exports = {
  ROOT, read, SCRIPT_DIR, RENDER, plain,
  makeElement, makeSandbox, task, fixtureTasks, fill, makeGeometry
};
