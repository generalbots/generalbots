#!/usr/bin/env node
"use strict";

/* #4265/#4266 — Project UI must advertise native MPP save only when a
 * verified writer is available, and refresh that gate for each loaded project. */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const state = read("botui/ui/suite/project/project-state_a.js");
const importer = read("botui/ui/suite/project/project-import.js");
const html = read("botui/ui/suite/project/project.html");
const capability = read("botui/ui/suite/js/project-mpp-capability.js");

assert.match(capability, /read:\s*true/);
assert.match(capability, /write:\s*false/);
assert.match(importer, /mpp\.write === true && mpp\.write_verified === true/,
  "native save requires a separately verified writer capability");
assert.match(importer, /mppCap\.write !== true \|\| mppCap\.write_verified !== true/,
  "direct native save must enforce the same writer gate as the menu");
assert.match(html, /id="project-export-mpp-menu-btn" hidden disabled/);
assert.match(state, /if \(mppExportBtn && !enabled\)[\s\S]*?mppExportBtn\.hidden = true;/,
  "an unloaded or switched project must not leave a stale native-save action visible");
assert.match(state, /setProjectActionsEnabled\(true\);[\s\S]{0,400}refreshProjectExportMppAction\(\);/,
  "the capability is refreshed after each project finishes loading on desktop and mobile");
assert.match(importer, /var projectMppCapabilityRefreshSeq = 0;/,
  "same-project capability refreshes must have an ordering token");
assert.match(importer, /refreshSeq !== projectMppCapabilityRefreshSeq/,
  "late capability successes and failures must not overwrite the newest refresh");

console.log("issue 4266 Project MPP save UI offline: PASS");
