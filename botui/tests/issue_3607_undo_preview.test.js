"use strict";

/*
 * #3607 — preview exactly what Undo will change after a peer edit.
 *
 * The shipped `collab-undo-preview.js` is pure planning code. These checks
 * cover the shipped clean/redo/gone/foreign plans, recovery copies and command
 * labels, exercise conflict classification directly, and prove the aggregate
 * plan stores a conflict in its plural bucket without throwing.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/collab-undo-preview.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

const stored = {};
const sandbox = {
  window: null,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Number,
};
sandbox.window = sandbox;
sandbox.localStorage = {
  setItem: (key, value) => { stored[key] = value; },
};
sandbox.gbT = (key, fallback, params) => {
  let text = fallback || key;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
      text = text.split("{$" + name + "}").join(String(params[name]));
    });
  }
  return text;
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "collab-undo-preview.js" });

const preview = sandbox.GBUndoPreview;
check(!!preview && typeof preview.buildPlan === "function", "module exposes GBUndoPreview.buildPlan");

const describe = (key) => ({
  p1: { label: "Paragraph 1", destination: "Brief" },
  p2: { label: "Paragraph 2", destination: "Brief" },
  slide3: { label: "Title placeholder", destination: "Slide 3" },
}[key] || { label: key });

function engineFor(known, reads, actor) {
  return {
    known: known || {},
    opts: {
      read: (key) => (Object.prototype.hasOwnProperty.call(reads || {}, key) ? reads[key] : undefined),
    },
    actor: () => actor || "local",
  };
}

const record = {
  label: "Edited intro",
  author: "local",
  timestamp: 1700000000000,
  changes: [{ key: "p1", before: "Hello", after: "Hello world" }],
};

check(preview.emptyPlan("undo").reason === "empty", "an empty plan is explicit");
check(preview.emptyPlan("redo").direction === "redo", "an empty redo keeps its direction");

// A clean, restorable change names the action and the destination.
let plan = preview.buildPlan(engineFor({}, { p1: "Hello world" }), record, "undo", describe, "local");
check(plan.ok === true && plan.reason === "ready", "a clean change is ready to undo");
check(plan.restorable.length === 1 && plan.conflicts.length === 0, "a clean change is restorable");
check(preview.actionText(plan) === "Edited intro", "the current action is named");
check(preview.destinationText(plan) === "Paragraph 1 on Brief", "the destination names the paragraph and document");
check(preview.buttonLabel(plan, "undo") === "Undo Edited intro — Paragraph 1 on Brief",
  "the Undo control carries the action and destination");
check(preview.buttonLabel(plan, "redo").indexOf("Redo Edited intro") === 0, "the Redo control uses the same context");
check(preview.stateLine(plan.items[0]) === "Paragraph 1 can be restored.", "a restorable row says so");

// A peer changed one target after this edit: classification must mark the
// target as a conflict and attribute it, never as a restorable value.
const twoChanges = {
  label: "Edited two paragraphs",
  changes: [
    { key: "p1", before: "Hello", after: "Hello world" },
    { key: "p2", before: "Bye", after: "Goodbye" },
  ],
};
// The aggregate plan must place a conflict in `conflicts` (plural bucket)
// without throwing, and keep it out of the restorable set (#3607).
plan = preview.buildPlan(
  engineFor({ p1: { actor: "peer" } }, { p1: "Peer rewrite", p2: "Goodbye" }),
  twoChanges,
  "undo",
  describe,
  "local"
);
check(plan.conflicts.length === 1 && plan.conflicts[0].key === "p1",
  "a conflicting target is bucketed under conflicts");
check(plan.restorable.length === 1 && plan.restorable[0].key === "p2",
  "the untouched target stays restorable");
check(plan.needsReview === true && plan.reason === "partial", "a conflict makes the plan require review");
check(plan.ok === true, "a partially restorable plan is still actionable");
check(preview.recount(plan).conflicts.length === 1, "recount keeps conflicts in the plural bucket");

let peerItem = preview.classify(
  engineFor({ p1: { actor: "peer" } }, { p1: "Peer rewrite" }),
  twoChanges.changes[0],
  "undo",
  describe,
  "local"
);
check(peerItem.state === "conflict" && peerItem.actor === "peer", "a peer-edited target is classified as a conflict");
check(/changed by peer/.test(preview.stateLine(peerItem)), "the conflict explains who changed the target");

// The peer overwrote the same target and the stored value now differs.
let changedItem = preview.classify(
  engineFor({}, { p1: "Peer typed something else" }),
  record.changes[0],
  "undo",
  describe,
  "local"
);
check(changedItem.state === "conflict", "a changed current value cannot be classified as a silent restore");

// Overlap is also detected by the explicit re-read/probe path.
let probedItem = preview.classify(
  engineFor({}, {}),
  record.changes[0],
  "undo",
  describe,
  "local",
  () => ({ current: "Hello world", state: "conflict", actor: "peer" })
);
check(probedItem.state === "conflict" && probedItem.actor === "peer", "an overlapping re-read is a conflict");

// The intended target is gone: the plan must offer a recovery copy instead.
const goneDescribe = () => ({ label: "Paragraph 1", destination: "Brief", status: "gone" });
plan = preview.buildPlan(engineFor({}, { p1: "Hello world" }), record, "undo", goneDescribe, "local");
check(plan.gone.length === 1 && plan.restorable.length === 0, "a removed target is reported as gone");
check(plan.reason === "blocked" && plan.ok === false, "a gone target cannot claim a successful undo");
check(preview.stateLine(plan.gone[0]) === "Paragraph 1 no longer exists.", "the gone row names the lost target");
const saved = preview.saveRecovery(plan, "sheet");
check(saved.ok === true, "a recovery copy is produced for a gone target");
const recovery = JSON.parse(saved.json);
check(recovery.app === "sheet" && recovery.items[0].state === "gone", "the recovery copy records the gone target");
check(recovery.items[0].key === "p1" && recovery.items[0].expected === "Hello world",
  "the recovery copy keeps the original value for comparison");
check(Object.keys(stored).some((key) => key.indexOf("gb-undo-recovery:") === 0),
  "the recovery copy is stored durably when a download is unavailable");

// A foreign target belongs to another view, not to this document.
plan = preview.buildPlan(
  engineFor({}, { p1: "Hello world" }),
  record,
  "undo",
  () => ({ label: "Paragraph 1", status: "foreign" }),
  "local"
);
check(plan.foreign.length === 1, "a target outside the current view is classified as foreign");
check(/open its view/.test(preview.stateLine(plan.foreign[0])), "the foreign row says where to undo");

// Redo uses the before/after pair in the other direction.
plan = preview.buildPlan(engineFor({}, { p1: "Hello" }), record, "redo", describe, "local");
check(plan.direction === "redo" && plan.items[0].next === "Hello world", "redo plans the re-applied value");
check(preview.destinationText(plan).indexOf("Paragraph 1") !== -1, "redo keeps the destination context");

// Several targets are summarized, not silently collapsed.
plan = preview.buildPlan(engineFor({}, { p1: "Hello world", p2: "Goodbye" }), twoChanges, "undo", describe, "local");
check(plan.restorable.length === 2, "both targets are listed");
check(/\+1 more/.test(preview.destinationText(plan)), "the destination says one more target is involved");

// Toolbar decoration is the same label a keyboard or touch command reads.
const button = {
  attributes: {},
  setAttribute(name, value) { this.attributes[name] = String(value); },
};
preview.decorate(button, plan, "undo");
check(button.attributes["aria-label"] === preview.buttonLabel(plan, "undo"), "toolbar label matches the command label");
check(button.attributes.title === button.attributes["aria-label"], "tooltip uses the same text");
check(button.attributes["data-undo-state"] === "ready", "the control exposes the plan state");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
