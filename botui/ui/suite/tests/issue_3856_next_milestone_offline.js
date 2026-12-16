#!/usr/bin/env node
"use strict";

/*
 * #3856 — Project status “Next milestone” picked a regular task or an already
 * completed milestone. This drives the shipped project-status-panel module and
 * checks one selector shared by the panel and the scoped Chat handoff:
 *   1. only open milestones qualify (completed/done and 100% are excluded);
 *   2. a regular task is never promoted to a milestone;
 *   3. the nearest due date wins, undated milestones come after dated ones,
 *      and same-date ties break deterministically by id (then name);
 *   4. with no milestone the panel explains it instead of showing a task, and
 *      the panel link and the Chat target name the same item.
 *
 * Run: node botui/ui/suite/tests/issue_3856_next_milestone_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

let passed = 0;
let failed = 0;
const failures = [];

function step(label, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + (error && error.message ? " — " + error.message : ""));
    console.error("FAIL " + label + " — " + (error && (error.stack || error.message)));
  }
}

function makeSandbox(doc) {
  const sandbox = {
    console: { log: () => {}, error: () => {}, warn: () => {}, debug: () => {} },
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    parseInt,
    parseFloat,
    isNaN,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    document: doc,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.removeEventListener = () => {};
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/project/project-status-panel.js"), sandbox, {
    filename: "project-status-panel.js",
  });
  return sandbox;
}

function openProject(sandbox, project, tasks) {
  sandbox.currentProjectId = project.id;
  sandbox.currentProjectData = project;
  sandbox.currentTasks = tasks;
  sandbox.currentTasksLoaded = true;
  sandbox.projectIsLoaded = () => Boolean(
    sandbox.currentProjectId && sandbox.currentProjectData && sandbox.currentTasksLoaded &&
    String(sandbox.currentProjectData.id) === String(sandbox.currentProjectId)
  );
}

function buildDocument() {
  const doc = createDocument();
  const main = doc.createElement("main");
  main.className = "project-main";
  doc.body.appendChild(main);
  const views = doc.createElement("div");
  views.className = "project-views";
  main.appendChild(views);
  return doc;
}

function milestone(id, name, extra) {
  return Object.assign({
    id,
    name,
    is_milestone: true,
    status: "in_progress",
    percent_complete: 0,
    end_date: "2099-06-01",
    dependencies: [],
  }, extra || {});
}

function milestoneSection(doc) {
  const panel = doc.getElementById("project-status-panel");
  assert(panel, "the status panel did not render");
  return panel.querySelectorAll("section")[0];
}

function chatAction(doc) {
  const panel = doc.getElementById("project-status-panel");
  assert(panel, "the status panel did not render");
  const button = panel.querySelector("[data-blockers-chat]");
  assert(button, "the Chat action is missing");
  return button;
}

/* ── Fixtures from the issue report ───────────────────────────────────── */

const regular = {
  id: 1, name: "Write copy", is_milestone: false, percent_complete: 20,
  end_date: "2099-02-01", dependencies: [],
};
const done = {
  id: 2, name: "Approved", is_milestone: true, percent_complete: 100,
  end_date: "2099-01-01", dependencies: [],
};
const launch = {
  id: 3, name: "Launch", is_milestone: true, percent_complete: 0,
  end_date: "2099-02-01", dependencies: [],
};

/* ── One selector: only open milestones, nearest date, stable tie ─────── */

function selectorContract() {
  const doc = createDocument();
  const sandbox = makeSandbox(doc);
  const select = (tasks) => sandbox.ProjectStatusPanel.nextMilestone(tasks);

  step("selector: a regular task alone is not a milestone", () => {
    assert.strictEqual(select([regular]), null);
  });

  step("selector: a completed milestone alone is not a candidate", () => {
    assert.strictEqual(select([done]), null);
  });

  step("selector: completed and 100% milestones are skipped in favour of Launch", () => {
    const byPercent = select([done, launch]);
    assert(byPercent && String(byPercent.id) === "3", byPercent && byPercent.name);
    const byStatus = milestone("m-done", "Done by status", {
      status: "done", percent_complete: 40, end_date: "2099-01-01",
    });
    const completed = milestone("m-completed", "Done by flag", {
      status: "completed", percent_complete: 5, end_date: "2099-01-01",
    });
    const picked = select([byStatus, completed, launch]);
    assert(picked && String(picked.id) === "3", picked && picked.name);
  });

  step("selector: the launch control is still selected", () => {
    const picked = select([launch]);
    assert(picked && String(picked.id) === "3", picked && picked.name);
  });

  step("selector: the nearest due date wins regardless of input order", () => {
    const later = milestone("m-later", "Later", { end_date: "2099-12-01" });
    const nearer = milestone("m-nearer", "Nearer", { end_date: "2099-05-01" });
    assert.strictEqual(select([later, nearer]).id, "m-nearer");
    assert.strictEqual(select([nearer, later]).id, "m-nearer");
    assert.deepStrictEqual([later.id, nearer.id], ["m-later", "m-nearer"], "the input order must not mutate");
  });

  step("selector: a past-due milestone is not upcoming", () => {
    const past = milestone("m-past", "Past", {
      percent_complete: 10, end_date: "2000-01-01",
    });
    assert.strictEqual(select([past]), null);
    assert.strictEqual(String(select([past, launch]).id), "3");
  });

  step("selector: an undated milestone follows every dated one", () => {
    const undated = milestone("m-undated", "Undated", { end_date: "" });
    const dated = milestone("m-dated", "Dated", { end_date: "2099-06-01" });
    assert.strictEqual(select([undated, dated]).id, "m-dated");
    assert.strictEqual(select([undated]).id, "m-undated", "an undated open milestone still counts");
  });

  step("selector: same-date ties break by id, then name", () => {
    const tiedB = milestone("m-b", "Alpha", { end_date: "2099-03-01" });
    const tiedA = milestone("m-a", "Zeta", { end_date: "2099-03-01" });
    assert.strictEqual(select([tiedB, tiedA]).id, "m-a");
    const sameIdB = milestone("m-same", "Beta", { end_date: "2099-03-01" });
    const sameIdA = milestone("m-same", "Alpha", { end_date: "2099-03-01" });
    assert.strictEqual(select([sameIdB, sameIdA]).name, "Alpha");
  });

  step("selector: a regular task never outranks a milestone", () => {
    const earlyTask = {
      id: "t-early", name: "Write copy", is_milestone: false, percent_complete: 20,
      end_date: "2099-01-01", dependencies: [],
    };
    const picked = select([earlyTask, launch]);
    assert(picked && String(picked.id) === "3", picked && picked.name);
  });
}

/* ── The panel link and the Chat target agree ─────────────────────────── */

function panelAndChatAgree() {
  const doc = buildDocument();
  const sandbox = makeSandbox(doc);
  const opened = [];
  const handoffs = [];
  sandbox.showTaskDetail = (id) => opened.push(String(id));
  sandbox.GBEntityChat = {
    handoff(source, context, question, options) {
      handoffs.push({ source, context, question, options });
      return { ok: true };
    },
  };
  openProject(sandbox, { id: "p1", name: "Beta", status: "active" }, [done, launch]);
  sandbox.ProjectStatusPanel.render();

  const section = milestoneSection(doc);
  const link = section.querySelector("[data-project-task]");

  step("panel: [done, launch] shows Launch, not the completed milestone", () => {
    assert(section.textContent.indexOf("Launch") >= 0, section.textContent);
    assert(section.textContent.indexOf("Approved") < 0, section.textContent);
    assert(link, "the milestone link is missing");
    assert.strictEqual(link.getAttribute("data-project-task"), "3");
    assert(chatAction(doc).textContent.indexOf("Launch") >= 0, chatAction(doc).textContent);
    assert(chatAction(doc).textContent.indexOf("Approved") < 0, chatAction(doc).textContent);
  });

  step("panel: the milestone link opens the same item the Chat action names", () => {
    link.click();
    assert.deepStrictEqual(opened, ["3"]);
    chatAction(doc).click();
    assert.strictEqual(handoffs.length, 1, "the Chat action did not stage a draft");
    assert.strictEqual(handoffs[0].options.scope.milestoneId, "3");
    assert(handoffs[0].context.indexOf("Launch") >= 0, handoffs[0].context);
  });

  const emptyDoc = buildDocument();
  const emptySandbox = makeSandbox(emptyDoc);
  openProject(emptySandbox, { id: "p2", name: "Gamma", status: "active" }, [regular]);
  emptySandbox.ProjectStatusPanel.render();

  step("panel: no milestone explains it instead of showing the regular task", () => {
    const emptySection = milestoneSection(emptyDoc);
    assert(emptySection.textContent.indexOf("No upcoming milestone.") >= 0, emptySection.textContent);
    assert(emptySection.textContent.indexOf("Write copy") < 0, emptySection.textContent);
    assert.strictEqual(emptySection.querySelector("[data-project-task]"), null);
    assert(chatAction(emptyDoc).textContent.indexOf("Write copy") < 0, chatAction(emptyDoc).textContent);
  });
}

/* ── Runner ───────────────────────────────────────────────────────────── */

selectorContract();
panelAndChatAgree();

console.log("\n" + passed + " passed, " + failed + " failed");
if (failures.length) {
  console.error("\nFailures:\n- " + failures.join("\n- "));
  process.exit(1);
}
