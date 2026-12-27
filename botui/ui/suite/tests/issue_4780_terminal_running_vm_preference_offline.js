#!/usr/bin/env node
"use strict";
/* #4780 — VM selection should prefer an actually running VM, not text containing “running”. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../terminal/modules/01_vm_picker.js"), "utf8");
assert.match(source, /String\(o\.status \|\| ''\)\.trim\(\)\.toLowerCase\(\) === 'running'/);
assert.doesNotMatch(source, /\/run\/i\.test\(o\.label/);

const running = source.match(/const running = list\.find\(function \(o\) \{[\s\S]*?\n            \}\);/);
const preferredAgent = source.match(/const preferredAgent = agent\.find\(function \(o\) \{[\s\S]*?\n            \}\);/);
assert.ok(running && preferredAgent, "running VM preference checks remain available");
const context = {};
vm.runInNewContext("this.findRunning = function (list) { " + running[0] + " return running; };" +
  "this.findPreferredAgent = function (agent) { " + preferredAgent[0] + " return preferredAgent; };", context);

const stopped = { container: "workspace", status: "stopped", label: "Workspace VM (not running)" };
const project = { container: "project-dev", status: "running", label: "Project · development (running)" };
assert.equal(context.findRunning([stopped, project]).container, "project-dev");
assert.equal(context.findPreferredAgent([stopped]), undefined);
assert.equal(context.findPreferredAgent([{ ...stopped, status: "RUNNING" }]).status, "RUNNING");

console.log("issue 4780 Terminal running VM preference: PASS");
