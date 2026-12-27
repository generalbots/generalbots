#!/usr/bin/env node
"use strict";
/* #4755 — a malformed CSRF cookie must not strand an inline form in Saving. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../minutes/minutes-inline.js"), "utf8");
const start = source.indexOf("    function csrfToken() {");
const end = source.indexOf("\n    function owner()", start);
assert.ok(start >= 0 && end > start, "csrfToken remains available");

const context = { doc: { cookie: "csrf_token=valid%20token" } };
vm.runInNewContext(source.slice(start, end) + "\nthis.csrfToken = csrfToken;", context);
assert.equal(context.csrfToken(), "valid token");
context.doc.cookie = "other=1; csrf_token=%E0%A4%A";
assert.doesNotThrow(() => context.csrfToken());
assert.equal(context.csrfToken(), "");
context.doc.cookie = "other=1";
assert.equal(context.csrfToken(), "");

console.log("issue 4755 Minutes malformed CSRF cookie: PASS");
