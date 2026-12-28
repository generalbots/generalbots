#!/usr/bin/env node
"use strict";
/* #4785 — translation 401/403 failures stay localized and do not leak API text. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../translation/modules/05_actions.js"),
  "utf8"
);
const start = source.indexOf("  function messageForCode(");
const end = source.indexOf("\n\n  A.actions =", start);
assert.ok(start >= 0 && end > start, "translation error handling remains available");

const context = {
  A: {
    t(key) { return `localized:${key}`; },
    state: {},
    setStatus(message, kind) { this.status = { message, kind }; }
  },
  document: { getElementById() { return null; } }
};
vm.runInNewContext(
  source.slice(start, end) +
    "\nthis.messageForCode = messageForCode; this.fail = fail;",
  context
);

assert.equal(
  context.messageForCode("translation_failed", 403),
  "localized:translation-error-access-denied",
  "403 uses the localized access-denied message"
);
assert.equal(
  context.messageForCode("translation_failed", 401),
  "localized:translation-error-access-denied",
  "401 uses the localized access-denied message"
);
context.fail({ status: 403, code: "", message: "internal authorization detail" });
assert.deepEqual(context.A.status, {
  message: "localized:translation-error-access-denied",
  kind: "error"
}, "permission failures do not append raw server text");
assert.equal(
  context.messageForCode("translation_provider_unavailable", 500),
  "localized:translation-error-no-provider",
  "typed provider errors keep their existing localized message"
);

console.log("issue 4785 Translation access-denied errors: PASS");
