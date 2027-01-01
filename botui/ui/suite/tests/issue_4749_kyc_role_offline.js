#!/usr/bin/env node
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let auth;
const context = {
  window: {},
  document: { readyState: "loading", addEventListener() {} },
  fetch: async url => ({ ok: url === "/api/auth/me", json: async () => auth })
};
for (const file of ["kyc-review-model.js", "kyc-review.js"]) {
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../kyc", file), "utf8"), context);
}
const review = context.window.GBKycReview;
const model = context.window.GBKycReviewModel;
assert.equal(model.reasonLabel("no_documents"), "No identity document on file");
context.window.gbT = key => key;
assert.equal(model.reasonLabel("case_under_review"), "xrm-kyc-reason-under-review");
assert.equal(model.reasonLabel("documents_pending_verification"), "xrm-kyc-reason-pending-documents");

(async () => {
  assert.equal(review.canDecide(), false);
  for (const [role, view, decide] of [
    ["Admin", true, true], ["SuperAdmin", true, true],
    ["reviewer", true, false], ["auditor", true, false],
    ["user", false, false], ["admin", true, true], ["", false, false]
  ]) {
    auth = { roles: ["user", role], is_anonymous: false };
    await review.recheckAccess(false);
    assert.equal(review.canViewEvidence(), view, role);
    assert.equal(review.canDecide(), decide, role);
  }
  auth = { roles: ["admin"], is_anonymous: true };
  await review.recheckAccess(false);
  assert.equal(review.canDecide(), false);
  console.log("issue 4749 KYC role and risk labels: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
