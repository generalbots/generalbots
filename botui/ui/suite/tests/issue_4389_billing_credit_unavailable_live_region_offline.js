#!/usr/bin/env node
"use strict";
/* #4389 — unavailable imported-credit data must be announced accessibly. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const source = read("botui/ui/suite/billing/billing-credits.js");
const start = source.indexOf("function renderUnavailable()");
const end = source.indexOf("\n    app.state", start);
assert.ok(start >= 0 && end > start, "unavailable state renderer is present");
const unavailable = source.slice(start, end);
assert.match(unavailable, /billing-credits-unavailable/,
  "the localized unavailable message is retained");
assert.match(unavailable, /setAttribute\("role", "status"\)/,
  "the unavailable message is a status region");
assert.match(unavailable, /setAttribute\("aria-live", "polite"\)/,
  "the unavailable message is announced politely");
assert.match(read("botbook/src/07-user-interface/apps/billing.md"),
  /announces the unavailable state to assistive technology/);
console.log("issue 4389 Billing unavailable live region: PASS");
