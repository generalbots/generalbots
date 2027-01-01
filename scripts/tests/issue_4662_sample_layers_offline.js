#!/usr/bin/env node
"use strict";
/*
 * #4662 — offline representative layer checks for the common sample package,
 * the ten vertical overlays and the newest Meet, Automations, Workspace and
 * Tasks fixtures. Source/docs only: no database, browser, cargo or network.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
const overlays = read("botserver/crates/botsampledata/src/branch/overlays.rs");
const learn = read("botserver/crates/botsampledata/src/branch/learn.rs");
const cli = read("botserver/crates/botsampledata/src/branch/cli.rs");
const office = read("botserver/crates/botsampledata/src/branch/common/office.rs");
const sampleDoc = read("botbook/src/07-user-interface/apps/sample.md");
const driveDoc = read("botbook/src/07-user-interface/apps/drive.md");
const uat = read("UAT.md");

for (const blocked of ["mail", "campaigns", "social", "store", "vault"]) {
  assert.match(layers, new RegExp(`layer!\\("${blocked}", Blocked, "", &\\[\\]`),
    `${blocked} remains a blocked sample surface`);
  assert.match(inventory, new RegExp(`pack!\\("${blocked}", "", Blocked`),
    `${blocked} stays blocked in the inventory`);
}
assert.match(layers, /layer!\("automations", Common, "automations", AUTOMATION_TABLES/,
  "Automations is a common inactive metadata fixture");
assert.match(inventory, /name: "automations"[\s\S]*?planned_rows: 14/,
  "Automations owns 14 planned rows including the non-email delivery fixture");
assert.match(layers, /layer!\("meet", Common, "meet", MEET_TABLES/,
  "Meet owns the expanded fixture tables");
assert.match(inventory, /name: "meet"[\s\S]*?planned_rows: 28/,
  "Meet planned rows include the #4754 fixture and ready media/transcript");
assert.match(layers, /layer!\("workspace", Common, "workspace", &\["workspaces", "workspace_pages"\]/,
  "Workspace stays in the common package");
assert.match(layers, /layer!\("tasks", Overlay, "tasks", TASKS_TABLES/,
  "Tasks composes its sample task and redistribution fixture with the personal-productivity overlay");
assert.match(layers, /const TASKS_TABLES: &\[&str\] = &\[[\s\S]*?"people_time_off"/,
  "Tasks owns the redistribution candidate tables");
assert.match(inventory, /name: "tasks"[\s\S]*?planned_rows: 14/,
  "Tasks owns 14 planned rows including the redistribution fixture");

const overlayNames = [...overlays.matchAll(/name: "([^"]+)"/g)].map((m) => m[1]);
for (const name of ["documents", "spreadsheets", "presentations", "canvas-design",
  "data-database", "media", "personal-productivity", "research-news", "code-automation", "business"]) {
  assert.ok(overlayNames.includes(name), `vertical overlay ${name} is present`);
}
assert.strictEqual((overlays.match(/OverlaySpec \{/g) || []).length, 11,
  "ten overlays plus the struct definition: no eleventh vertical");
assert.match(overlays, /common::atomic/, "overlay activation is atomic");
assert.match(overlays, /store::purge_module/, "overlay disable removes only its ledger rows");
assert.ok(!overlays.includes("INSERT INTO"), "overlays never re-implement app seed writers");

assert.match(cli, /Common app pack \(industry-neutral baseline\):/,
  "preview separates common rows");
assert.match(cli, /UAT vertical overlays \(delta rows composed over the common pack\):/,
  "preview separates overlay rows");
assert.match(cli, /module\.tables\.join\(", "\)/, "preview names common tables");
assert.match(cli, /overlay\.tables\.join\(", "\)/, "preview names overlay tables");
assert.match(cli, /Refusing to seed branch .* without --yes/s,
  "preview/enable require explicit confirmation");

assert.match(office, /scope\.user_id != SAMPLE_USER_ID/,
  "Office object writes are limited to the sample user and branch");
assert.match(office, /let bucket = user_bucket\(scope\.user_id\)/,
  "Office fixture uses the personal bucket");
assert.match(office, /let file_path = object_key\(scope\.user_id, spec\.path\)/,
  "Office drive_files index rows use personal keys");
assert.match(office, /let path = object_key\(scope\.user_id, spec\.path\)[\s\S]*?drive_shares/,
  "Office shares use personal keys");
assert.match(office, /let path = object_key\(scope\.user_id, spec\.path\)[\s\S]*?drive_starred/,
  "Office stars use personal keys");

const moduleBlock = inventory.slice(
  inventory.indexOf("pub const MODULES"),
  inventory.indexOf("/// The common pack module")
);
const moduleSpecs = moduleBlock.split("ModuleSpec {").slice(1);
const learnRows = Number(
  learn.match(/pub\(super\) const PLANNED_ROWS: usize = (\d+);/)[1]
);
const commonRows = moduleSpecs.reduce((sum, block) => {
  const literal = block.match(/planned_rows:\s*(\d+)/);
  const value = literal ? Number(literal[1]) : learnRows;
  return sum + value;
}, 0);
const moduleCount = moduleSpecs.length;
const overlayCount = (overlays.slice(
  overlays.indexOf("pub const OVERLAYS"),
  overlays.indexOf("/// Look up a vertical overlay")
).match(/OverlaySpec \{/g) || []).length;
const overlayRows = [...overlays.matchAll(/planned_rows:\s*(\d+)/g)]
  .slice(0, overlayCount)
  .reduce((sum, match) => sum + Number(match[1]), 0);
const totalRows = commonRows + overlayRows;

assert.strictEqual(moduleCount, 35, "common module count matches the docs");
assert.strictEqual(commonRows, 330, "common planned row count matches the docs");
assert.strictEqual(overlayCount, 10, "ten overlays own one delta row each");
assert.strictEqual(overlayRows, 10, "overlay planned rows total ten");
assert.strictEqual(totalRows, 340, "common plus overlay planned rows");

assert.match(sampleDoc, new RegExp(`${commonRows} records across\\n${moduleCount} modules`),
  "sample docs record the current common pack counts");
assert.match(sampleDoc, new RegExp(`total to ${totalRows}`), "sample docs include all ten overlays");
assert.match(sampleDoc, new RegExp(`leaves ${totalRows - 1}`),
  "sample docs count documents overlay disable");
assert.match(sampleDoc, /enable retries only missing objects and preserves edits/,
  "sample docs document Office retry and edit preservation");
assert.match(driveDoc, /retains the uploaded bytes/,
  "Drive docs document disable byte retention");
assert.match(driveDoc, /Sample Office fixtures/, "Drive docs name the Office fixture");

assert.match(uat, new RegExp(`${commonRows} common entries in ${moduleCount} modules`),
  "UAT records the corrected common count");
assert.match(uat, new RegExp(`${totalRows} total`), "UAT records the corrected overlay total");
assert.match(uat, new RegExp(`all ${moduleCount + overlayCount} counts`),
  "UAT counts 35 modules plus 10 overlays");
assert.match(uat, /issue_4662_sample_layers_offline\.js/,
  "UAT cites this representative layer check");

console.log("issue 4662 sample layers and fixtures: PASS");
