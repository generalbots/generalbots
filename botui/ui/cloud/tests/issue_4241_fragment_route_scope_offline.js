"use strict";
/* #4241 — public fragment routing stays limited to offer/template contracts. */
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const source = fs.readFileSync(path.resolve(__dirname, "../../../src/ui_server/cloud.rs"), "utf8");
const policyStart = source.indexOf("pub fn cloud_fragment_policy");
const policyEnd = source.indexOf("pub async fn redirect_to_login", policyStart);
assert.ok(policyStart >= 0 && policyEnd > policyStart, "Cloud fragment policy is present");
const policy = source.slice(policyStart, policyEnd);

test("Cloud does not proxy an unrestricted public fragment namespace", () => {
  assert.match(policy, /rest == "offers"/);
  assert.match(policy, /rest\.starts_with\("offers\/"\)/);
  assert.match(policy, /rest == "templates"/);
  assert.match(policy, /rest\.starts_with\("templates\/"\)/);
  assert.ok(policy.includes('rest == "public/offers"'));
  assert.ok(policy.includes('rest == "public/templates"'));
  assert.doesNotMatch(policy, /rest\.starts_with\("public\/"\)/);
});
