#!/usr/bin/env node
"use strict";
/* #4749 — confirming a missing-document row cannot make a case approvable. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const window = {};
vm.runInNewContext(read("botui/ui/suite/kyc/kyc-review-model.js"), { window });
const model = window.GBKycReviewModel;
const missingCase = { id: "case-1", status: "pending", documents: [] };
const missingItems = model.checksFor(missingCase, true);
const checkedAll = Object.fromEntries(missingItems.map((item) => [item.key, true]));
assert.strictEqual(model.canApproveChecklist(missingItems, checkedAll), false,
  "a checked missing-document row still blocks approval");

const documentedCase = { id: "case-2", status: "pending", documents: ["passport.pdf"] };
const documentedItems = model.checksFor(documentedCase, true);
const documentedChecks = Object.fromEntries(documentedItems.map((item) => [item.key, true]));
assert.strictEqual(model.canApproveChecklist(documentedItems, documentedChecks), true,
  "a documented case can proceed after all checklist confirmations");
assert.strictEqual(model.canApproveChecklist([], {}), false, "an empty checklist is never ready");
assert.match(read("botui/ui/suite/kyc/kyc-review.js"), /return M\.canApproveChecklist\(items, map\)/,
  "the review action uses the model guard");
assert.match(read("botbook/src/07-user-interface/apps/kyc.md"),
  /missing-document checklist row cannot substitute for evidence/);
console.log("issue 4749 KYC missing-document approval guard: PASS");
