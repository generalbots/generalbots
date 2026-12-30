#!/usr/bin/env node
"use strict";
/* #4755 — a malformed CSRF cookie must not strand an inline form in Saving. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

for (const file of ["minutes-inline.js", "minutes.js", "minutes-actions.js"]) {
  const source = fs.readFileSync(path.join(__dirname, "../minutes", file), "utf8");
  const match = source.match(/function csrfToken\(\) \{[\s\S]*?\n    \}/);
  assert.ok(match, file + " keeps csrfToken available");

  const context = {
    doc: { cookie: "csrf_token=valid%20token" },
    document: { cookie: "csrf_token=valid%20token" },
    window: {},
  };
  vm.runInNewContext(match[0] + "\nthis.csrfToken = csrfToken;", context);
  assert.equal(context.csrfToken(), "valid token", file + " decodes a valid token");

  context.doc.cookie = "other=1; csrf_token=%E0%A4%A";
  context.document.cookie = context.doc.cookie;
  assert.doesNotThrow(() => context.csrfToken(), file + " handles malformed encoding");
  assert.equal(context.csrfToken(), "", file + " treats malformed encoding as absent");
  context.doc.cookie = "other=1";
  context.document.cookie = context.doc.cookie;
  assert.equal(context.csrfToken(), "", file + " handles an absent token");
}

console.log("issue 4755 Minutes malformed CSRF cookie: PASS");
