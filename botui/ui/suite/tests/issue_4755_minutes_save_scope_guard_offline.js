#!/usr/bin/env node
"use strict";
/* #4755 — standalone form responses belong to the captured session scope. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/minutes/minutes.js"), "utf8");
const start = source.indexOf("    function owner() {");
const end = source.indexOf("\n\n    window.openMinModal", start);
assert.ok(start >= 0 && end > start, "Minutes form ownership check remains isolated");
let scope = "org-a|branch-a";
const context = {
  window: {
    GBSession: { credentialVersion: () => 7 },
    __GB_SESSION__: { user_id: "user-1", bot_id: "bot-1" },
    GBSessionIsolation: { currentScope: () => scope },
  },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.owner = owner;", context);
const beforeSwitch = context.owner();
scope = "org-a|branch-b";
assert.notEqual(context.owner(), beforeSwitch, "branch changes invalidate a pending form-save response");
context.window.GBSessionIsolation.currentScope = () => "org-a|branch-a";
assert.equal(context.owner(), beforeSwitch, "the unchanged user and scope keep the same owner token");
console.log("issue 4755 minutes save scope guard: PASS");
