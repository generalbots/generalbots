#!/usr/bin/env node
"use strict";
/* #4761 — Paper save callbacks are invalidated when user or branch changes. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/paper/modules/01_paper_core.js"), "utf8");
const start = source.indexOf("    function paperOwnerToken() {");
const end = source.indexOf("\n\n    let slashTrigger", start);
assert.ok(start >= 0 && end > start, "Paper save ownership token remains isolated");
let scope = "org-a|branch-a";
const context = {
  window: {
    GBSession: { credentialVersion: () => 4 },
    __GB_SESSION__: { user_id: "user-a", bot_id: "bot-a" },
    GBSessionIsolation: { currentScope: () => scope },
  },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.paperOwnerToken = paperOwnerToken;", context);
const original = context.paperOwnerToken();
scope = "org-a|branch-b";
assert.notEqual(context.paperOwnerToken(), original, "branch changes invalidate a pending save callback");
scope = "org-a|branch-a";
context.window.__GB_SESSION__.user_id = "user-b";
assert.notEqual(context.paperOwnerToken(), original, "account changes invalidate a pending save callback");
assert.match(source, /if \(saveOwner !== paperOwnerToken\(\)\) return;/g);
assert.equal((source.match(/if \(saveOwner !== paperOwnerToken\(\)\) return;/g) || []).length, 2,
  "both success and failure paths check the captured owner");
console.log("issue 4761 paper save scope guard: PASS");
