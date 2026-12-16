#!/usr/bin/env node
"use strict";

/*
 * #4108 — shared HR timeline from the start date through the first review.
 * The shipped modules run in the tiny offline DOM against fixtures: the
 * 7/30/90-day milestones, a fixed first-review appointment, a holiday, a
 * changed start date, a manager handover, a missing owner, a completed
 * milestone with evidence and an unavailable linked source. No network,
 * browser, server or database is used.
 *
 * Run: node botui/ui/suite/tests/issue_4108_hr_timeline_offline.js
 */

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const TODAY = "2026-07-20";
const results = { pass: 0, fail: 0 };
let queue = Promise.resolve();

function read(relative) {
  return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

function test(name, fn) {
  queue = queue.then(async () => {
    try {
      await fn();
      results.pass += 1;
      console.log("  ok   " + name);
    } catch (error) {
      results.fail += 1;
      console.log("  FAIL " + name + " :: " + (error && error.message ? error.message : error));
    }
  });
}

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: { get: () => "application/json" },
    json: async () => body,
    text: async () => JSON.stringify(body),
  };
}

const employees = [
  { id: "e1", name: "Nina New", department: "engineering", hired_at: "2026-07-01" },
  { id: "e2", name: "Otto Old", department: "sales", hired_at: "2026-06-01" },
];

function milestoneRows() {
  return [
    {
      id: "m-week", employee_id: "e1", kind: "checkin", offset_days: 7,
      label: "First week check-in", owner_name: "Ana Manager",
      completed: true, completed_at: "2026-07-07T15:00:00Z",
      completed_owner_name: "Ana Manager",
      evidence_label: "Onboarding 101", evidence_tab: "training",
    },
    { id: "m-30", employee_id: "e1", kind: "checkin", offset_days: 30, label: "30-day check-in" },
    {
      id: "m-90", employee_id: "e1", kind: "checkin", offset_days: 90,
      label: "90-day review", owner_name: "Ana Manager", dependency_id: "m-30",
    },
    {
      id: "m-review", employee_id: "e1", kind: "appointment", fixed_date: "2026-08-20",
      label: "First review", owner_name: "Ana Manager",
    },
    { id: "m-private", employee_id: "e1", kind: "checkin", offset_days: 10, visibility: "private", label: "Private remark" },
    { id: "m-recruit", employee_id: "e1", kind: "recruiting", offset_days: 5, label: "Recruiting history" },
    {
      id: "m-src", employee_id: "e2", kind: "training", offset_days: 30,
      label: "Policy course", owner_name: "Ana Manager",
      completed: true, completed_at: "2026-07-01", source_unavailable: true,
      evidence_label: "Policy course", evidence_tab: "training",
    },
  ];
}

function makeSandbox(fetchImpl) {
  const doc = createDocument();
  doc.body.innerHTML = read("botui/ui/suite/hr/hr.html");
  const requests = [];
  const win = {
    __gbHr: {},
    location: { href: "" },
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    GBAppLifecycle: { begin() {} },
    __GB_SESSION__: { role: "admin" },
  };
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    fetch: async (url, options) => {
      requests.push({ url: String(url), method: String((options || {}).method || "GET").toUpperCase() });
      return fetchImpl(String(url), options);
    },
    localStorage: win.localStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: (key, fallback, params) => {
      let text = String(fallback === undefined || fallback === null ? key : fallback);
      if (params) {
        text = text.replace(/\{(\w+)\}/g, (whole, name) =>
          Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : whole);
      }
      return text;
    },
    gbFormatDate: (date) =>
      date.getFullYear() + "-" + String(date.getMonth() + 1).padStart(2, "0") + "-" + String(date.getDate()).padStart(2, "0"),
    GBModal: { confirm() {}, prompt() {} },
    Date: Date,
    URL: { createObjectURL: () => "", revokeObjectURL() {} },
    Blob: function Blob() {},
    Event: function Event(type) { this.type = type; },
    AbortController: AbortController,
    setTimeout: () => 0,
    clearTimeout() {},
    MutationObserver: undefined,
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  const load = (relative) => vm.runInContext(
    read("botui/ui/suite/" + relative), sandbox, { filename: relative },
  );
  load("hr/modules/01_state_utils.js");
  load("hr/modules/02_employees_shell.js");
  load("hr/modules/08_timeline.js");
  load("hr/modules/08_timeline_view.js");
  return { app: win.__gbHr, doc: doc, requests: requests };
}

function hrFetch(overrides) {
  return (url) => {
    const pathname = url.split("?")[0];
    if (overrides && overrides[pathname]) return overrides[pathname]();
    if (pathname === "/api/hr/employees") return response(200, { items: employees });
    if (pathname === "/api/hr/timeline") return response(200, { items: milestoneRows() });
    return response(404, { error: "not found" });
  };
}

function byId(entries) {
  const map = new Map();
  entries.forEach((entry) => map.set(entry.id, entry));
  return map;
}

async function main() {
  /* 1. The model: chronological milestones, holiday shift, fixed appointment. */
  const probe = makeSandbox(hrFetch());
  const app = probe.app;
  const entries = app.buildTimeline({
    employees: employees,
    milestones: milestoneRows(),
    today: TODAY,
    holidays: ["2026-07-31"],
  });

  test("one chronological list from the start date through the first review", () => {
    if (entries.length !== 5) throw new Error("expected 5 shared entries, got " + entries.length);
    const ids = entries.map((entry) => entry.id);
    if (JSON.stringify(ids) !== JSON.stringify(["m-src", "m-week", "m-30", "m-review", "m-90"])) {
      throw new Error("unexpected order: " + ids.join(","));
    }
  });

  test("the 7-day milestone keeps its completed evidence and owner", () => {
    const week = byId(entries).get("m-week");
    if (week.status !== "completed" || week.dueIso !== "2026-07-08") throw new Error("week: " + JSON.stringify(week));
    if (week.evidenceLabel !== "Onboarding 101" || week.evidenceTab !== "training") throw new Error("evidence lost");
    if (week.completedOwnerName !== "Ana Manager") throw new Error("completed owner lost");
  });

  test("a holiday moves the relative 30-day milestone to the next working day", () => {
    const thirty = byId(entries).get("m-30");
    if (thirty.dueIso !== "2026-08-03") throw new Error("due " + thirty.dueIso);
    if (thirty.status !== "unassigned") throw new Error("status " + thirty.status);
  });

  test("the fixed first-review appointment keeps its deliberate date", () => {
    const review = byId(entries).get("m-review");
    if (review.dueIso !== "2026-08-20" || review.fixed !== true) throw new Error(JSON.stringify(review));
    if (review.status !== "upcoming") throw new Error("status " + review.status);
  });

  test("an unresolved dependency waits instead of reading as complete", () => {
    const ninety = byId(entries).get("m-90");
    if (ninety.status !== "waiting") throw new Error("status " + ninety.status);
    if (ninety.dependencyLabel !== "30-day check-in") throw new Error("dep " + ninety.dependencyLabel);
  });

  test("private reviewer remarks and recruiting history stay out of the shared view", () => {
    const labels = entries.map((entry) => entry.label).join(" ");
    if (labels.indexOf("Private remark") !== -1 || labels.indexOf("Recruiting history") !== -1) {
      throw new Error("private content leaked: " + labels);
    }
  });

  test("an unavailable linked source never implies completion", () => {
    const source = byId(entries).get("m-src");
    if (source.completed !== false || source.status !== "source_unavailable") throw new Error(JSON.stringify(source));
  });

  test("the next agreed check-in is the earliest assigned future milestone", () => {
    const next = app.nextCheckin(entries, TODAY);
    if (!next || next.id !== "m-review" || next.ownerName !== "Ana Manager") throw new Error(JSON.stringify(next));
  });

  /* 2. A changed start date only proposes moves for future open milestones. */
  test("rescheduling moves only future proposals and never completed or fixed rows", () => {
    const moved = app.proposeReschedule(entries, { startDate: "2026-08-01", today: TODAY, holidays: ["2026-07-31"] });
    const map = byId(moved);
    if (map.get("m-week").proposedDueIso) throw new Error("completed milestone moved");
    if (map.get("m-review").proposedDueIso) throw new Error("fixed appointment moved");
    if (map.get("m-src").proposedDueIso) throw new Error("past milestone moved");
    if (map.get("m-30").proposedDueIso !== "2026-08-31") throw new Error("30-day " + map.get("m-30").proposedDueIso);
    if (map.get("m-90").proposedDueIso !== "2026-10-30") throw new Error("90-day " + map.get("m-90").proposedDueIso);
    if (map.get("m-30").dueIso !== "2026-08-03") throw new Error("committed due date changed");
  });

  test("a start date that would land in the past proposes nothing", () => {
    const moved = app.proposeReschedule(entries, { startDate: "2026-05-01", today: TODAY, holidays: [] });
    moved.forEach((entry) => {
      if (entry.proposedDueIso && entry.proposedDueIso < TODAY) throw new Error(entry.id + " proposed " + entry.proposedDueIso);
    });
  });

  /* 3. Manager handover preserves the completed owner and records the prior one. */
  test("handover changes future owners only and keeps completed ownership", () => {
    const handed = byId(app.applyHandover(entries, "Bia Next"));
    if (handed.get("m-week").ownerName !== "Ana Manager" || handed.get("m-week").completedOwnerName !== "Ana Manager") {
      throw new Error("completed owner rewritten");
    }
    if (handed.get("m-90").ownerName !== "Bia Next" || handed.get("m-90").previousOwnerName !== "Ana Manager") {
      throw new Error("pending owner not handed over");
    }
    if (handed.get("m-30").ownerName !== "Bia Next") throw new Error("unassigned row not assigned");
  });

  /* 4. The shipped view loads fixtures through the real modules. */
  const loaded = makeSandbox(hrFetch());
  loaded.app.configureTimeline({ today: TODAY, holidays: ["2026-07-31"] });
  await loaded.app.loadTab("timeline");
  const doc = loaded.doc;
  const state = loaded.app.timelineState();

  test("loadTab('timeline') renders every shared commitment", () => {
    if (state.loaded === false) throw new Error("state missing");
    if (doc.querySelectorAll(".hr-timeline-item").length !== 5) throw new Error("items " + doc.querySelectorAll(".hr-timeline-item").length);
    if (doc.getElementById("timelineStatus").textContent.indexOf("5 commitments") === -1) {
      throw new Error("status " + doc.getElementById("timelineStatus").textContent);
    }
    if (doc.getElementById("timelineNext").textContent.indexOf("First review") === -1) {
      throw new Error("next " + doc.getElementById("timelineNext").textContent);
    }
  });

  test("evidence is an accessible button that opens the linked training item", () => {
    const evidence = doc.querySelector(".hr-timeline-evidence");
    if (!evidence || evidence.getAttribute("data-evidence-tab") !== "training") throw new Error("no evidence button");
    if (evidence.getAttribute("data-milestone") !== "m-week") throw new Error("wrong milestone");
    evidence.click();
    if (state.focusId !== "m-week") throw new Error("focus not remembered");
  });

  test("completed rows show the completion owner and the blocked source is explicit", () => {
    const week = doc.querySelector('[data-milestone="m-week"]');
    if (week.textContent.indexOf("Completed by Ana Manager") === -1) throw new Error(week.textContent);
    const source = doc.querySelector('[data-milestone="m-src"]');
    if (source.textContent.indexOf("not confirmed") === -1) throw new Error(source.textContent);
  });

  test("employee and department filters survive the trip to a training item", async () => {
    const employee = doc.getElementById("timelineEmployee");
    employee.value = "e1";
    employee.dispatchEvent({ type: "change", target: employee });
    if (doc.querySelectorAll(".hr-timeline-item").length !== 4) throw new Error("employee filter ignored");
    if (state.filters.employeeId !== "e1") throw new Error("filter state lost");
    doc.querySelector(".hr-timeline-evidence").click();
    await loaded.app.loadTab("timeline");
    if (doc.getElementById("timelineEmployee").value !== "e1") throw new Error("filter not preserved");
    if (doc.activeElement !== doc.querySelector('[data-milestone="m-week"]')) throw new Error("milestone focus lost");
  });

  test("the manager view groups overdue, due soon and unassigned commitments", () => {
    const employee = doc.getElementById("timelineEmployee");
    employee.value = "";
    employee.dispatchEvent({ type: "change", target: employee });
    const manager = doc.querySelector('[data-timeline-view="manager"]');
    manager.click();
    if (manager.getAttribute("aria-pressed") !== "true") throw new Error("toggle not pressed");
    if (doc.querySelectorAll(".hr-timeline-group").length !== 4) throw new Error("groups missing");
    const unassigned = doc.querySelector("#hr-timeline-group-unassigned").parentElement;
    if (unassigned.querySelectorAll(".hr-timeline-item").length !== 1) throw new Error("unassigned group");
    const upcoming = doc.querySelector("#hr-timeline-group-upcoming").parentElement;
    if (upcoming.querySelectorAll(".hr-timeline-item").length !== 3) throw new Error("upcoming group");
  });

  test("an empty filter result says so instead of counting zero", () => {
    const employee = doc.getElementById("timelineEmployee");
    const department = doc.getElementById("timelineDept");
    employee.value = "e1";
    employee.dispatchEvent({ type: "change", target: employee });
    department.value = "sales";
    department.dispatchEvent({ type: "change", target: department });
    if (doc.querySelectorAll(".hr-timeline-item").length !== 0) throw new Error("filter not applied");
    if (doc.getElementById("timelineStatus").textContent.indexOf("No commitments match") === -1) {
      throw new Error(doc.getElementById("timelineStatus").textContent);
    }
    employee.value = "";
    employee.dispatchEvent({ type: "change", target: employee });
    department.value = "";
    department.dispatchEvent({ type: "change", target: department });
  });

  test("the timeline only reads: no personnel action or notification is fired", () => {    loaded.requests.forEach((request) => {
      if (request.method !== "GET") throw new Error(request.method + " " + request.url);
      if (request.url !== "/api/hr/employees" && request.url !== "/api/hr/timeline") {
        throw new Error("unexpected request " + request.url);
      }
    });
  });

  /* 5. Denied and missing sources are explicit, never a silent completion. */
  const denied = makeSandbox(() => response(403, { error: "forbidden" }));
  denied.app.configureTimeline({ today: TODAY });
  await denied.app.loadTimeline();
  test("a denied source says so and shows nothing as completed", () => {
    if (denied.doc.getElementById("timelineStatus").textContent.indexOf("unavailable") === -1) {
      throw new Error(denied.doc.getElementById("timelineStatus").textContent);
    }
    if (denied.doc.querySelectorAll('[data-status="completed"]').length !== 0) throw new Error("completed row shown");
  });

  const missing = makeSandbox(hrFetch({ "/api/hr/timeline": () => response(404, { error: "not found" }) }));
  missing.app.configureTimeline({ today: TODAY });
  await missing.app.loadTimeline();
  test("without the linked source the milestones are proposed from the start date", () => {
    const derived = missing.app.timelineState();
    if (derived.derived !== true) throw new Error("not marked derived");
    if (derived.entries.length !== 6) throw new Error("entries " + derived.entries.length);
    if (missing.doc.querySelectorAll('[data-status="completed"]').length !== 0) throw new Error("implied completion");
    if (missing.doc.getElementById("timelineStatus").textContent.indexOf("proposed from each start date") === -1) {
      throw new Error(missing.doc.getElementById("timelineStatus").textContent);
    }
    if (missing.doc.getElementById("timelineList").textContent.indexOf("30-day check-in") === -1) throw new Error("labels missing");
  });

  /* 6. Static contracts: catalogs, markup and responsive token styling. */
  test("every new message is localized in all ten catalogs with long pt-BR labels", () => {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    const keys = [
      "hr-timeline-tab", "hr-timeline-title", "hr-timeline-view", "hr-timeline-view-employee",
      "hr-timeline-view-manager", "hr-timeline-employee-label", "hr-timeline-dept-label",
      "hr-timeline-owner-filter", "hr-timeline-all", "hr-timeline-private-note",
      "hr-timeline-empty", "hr-timeline-unavailable", "hr-timeline-derived",
      "hr-timeline-announce", "hr-timeline-overdue", "hr-timeline-due-soon",
      "hr-timeline-unassigned", "hr-timeline-upcoming", "hr-timeline-completed",
      "hr-timeline-waiting", "hr-timeline-source-unavailable", "hr-timeline-due",
      "hr-timeline-dependency", "hr-timeline-completed-by", "hr-timeline-previous-owner",
      "hr-timeline-evidence", "hr-timeline-evidence-missing", "hr-timeline-next-checkin",
      "hr-timeline-next-none", "hr-timeline-proposed", "hr-timeline-milestone-first-week",
      "hr-timeline-milestone-thirty-day", "hr-timeline-milestone-ninety-day",
      "hr-timeline-milestone-review",
    ];
    const catalogs = new Map();
    locales.forEach((locale) => {
      const source = read("botlib/locales/" + locale + "/hr-timeline.ftl");
      const defined = new Map();
      source.split("\n").forEach((line) => {
        const match = /^([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
        if (match) defined.set(match[1], match[2]);
      });
      keys.forEach((key) => {
        if (!defined.get(key)) throw new Error(locale + " is missing " + key);
        if (defined.get(key).indexOf("auto-") !== -1) throw new Error(locale + " invents auto key");
      });
      catalogs.set(locale, defined);
    });
    if (catalogs.get("pt-BR").get("hr-timeline-derived") === catalogs.get("en").get("hr-timeline-derived")) {
      throw new Error("pt-BR not translated");
    }
    if (catalogs.get("pt-BR").get("hr-timeline-private-note").length < 60) throw new Error("pt-BR label too short");
  });

  test("the timeline markup exposes a labelled list and a polite status region", () => {
    const html = read("botui/ui/suite/hr/hr.html");
    if (html.indexOf('id="panel-timeline"') === -1) throw new Error("panel missing");
    if (!/id="panel-timeline"[^>]*aria-labelledby="hr-timeline-heading"/.test(html)) throw new Error("panel not labelled");
    if (!/data-tab="timeline"[^>]*data-i18n="hr-timeline-tab"/.test(html)) throw new Error("tab not localized");
    if (!/id="timelineStatus"[^>]*role="status" aria-live="polite"/.test(html)) throw new Error("status region");
    if (!/data-timeline-view="manager"[^>]*aria-pressed="false"/.test(html)) throw new Error("view toggle");
    if (html.indexOf("/suite/hr/modules/08_timeline.js") === -1) throw new Error("module not loaded");
    if (html.indexOf("/suite/hr/hr-timeline.css") === -1) throw new Error("styles not loaded");
  });

  test("the timeline styles use tokens, 44 px targets and ship no horizontal scroll", () => {
    const css = read("botui/ui/suite/hr/hr-timeline.css").replace(/\/\*[\s\S]*?\*\//g, "");
    if (/#[0-9a-fA-F]{3,6}\b/.test(css) || /rgba?\(/.test(css)) throw new Error("ad-hoc colour");
    if (css.indexOf("min-height: 44px") === -1) throw new Error("touch targets");
    if (css.indexOf("@media (max-width: 700px)") === -1 || css.indexOf("@media (max-width: 430px)") === -1) {
      throw new Error("responsive breakpoints");
    }
    if (css.indexOf("min-width: 0") === -1 || css.indexOf("overflow-wrap") === -1) throw new Error("overflow guard");
    if (!/#panel-timeline \.section-header \{[^}]*flex-wrap: wrap/.test(css)) throw new Error("header does not wrap");
    if (/!important/.test(css)) throw new Error("important override");
  });

  test("the timeline stays within the 450-line budget", () => {
    ["botui/ui/suite/hr/modules/08_timeline.js",
      "botui/ui/suite/hr/modules/08_timeline_view.js",
      "botui/ui/suite/hr/hr-timeline.css"].forEach((file) => {
      const lines = read(file).split("\n").length;
      if (lines > 450) throw new Error(file + " has " + lines + " lines");
    });
  });

  await queue;
  console.log("\n" + results.pass + " passed, " + results.fail + " failed");
  if (results.fail > 0) process.exitCode = 1;
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
