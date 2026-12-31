"use strict";

/* Source-only regression guard for XRM window-local view loaders/disposal. */
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
function read(relative) {
  return fs.readFileSync(path.join(root, relative), "utf8");
}

const workspace = read("botui/ui/suite/xrm/xrm-workspace.js");
for (const [view, loader] of [
  ["automation", "loadXrmAutomation"],
  ["tasks", "loadXrmTasks"],
  ["campaigns", "openXrmCampaign"],
  ["programs", "loadXrmProgrammes"],
  ["intel", "loadXrmIntel"],
  ["historical", "loadXrmHistorical"],
]) {
  const call = workspace.match(new RegExp("view === ['\"]" + view + "['\"][^\\n]*" + loader + "[^\\n]*"));
  if (!call || !call[0].includes("root")) throw new Error(view + " loader must receive owning root");
}
if (!workspace.includes("root.__xrmDispose")) throw new Error("workspace disposal hook missing");
if (!workspace.includes("if (!root.isConnected)")) throw new Error("detached-root disposal guard missing");
if (!workspace.includes("pending?.abort()")) throw new Error("search request disposal must abort pending work");

const automation = read("botui/ui/suite/xrm/xrm-automation.js");
if (!automation.includes("function (scopeRoot)")) throw new Error("automation loader must accept owning root");
if (!automation.includes("scopeRoot.querySelector(\"#xrm-automation-view\")")) throw new Error("automation must resolve view under owning root");
if (!automation.includes("root.__xrmAutomationController.abort()")) throw new Error("automation request must abort on disposal");

const tasks = read("botui/ui/suite/xrm/xrm-tasks.js");
if (!tasks.includes("function(root)")) throw new Error("task loader must accept owning root");
if (!tasks.includes("container.querySelector(\"#xrm-tasks-view\")")) throw new Error("task view must be injected under owning root");
if (!tasks.includes("var states = new WeakMap()")) throw new Error("task state must be isolated per root");
if (!tasks.includes("generation !== state.generation || !root.isConnected")) throw new Error("stale task responses must not paint detached/old windows");

console.log("PASS: XRM view loaders are root-scoped and detached roots dispose pending work");
