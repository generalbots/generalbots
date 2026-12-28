#!/usr/bin/env node
"use strict";
/* #4389 — provider-feed references must reach Billing credit review evidence. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const query = read("botserver/crates/botbilling/src/credit_review/queries.rs");
const model = read("botserver/crates/botbilling/src/credit_review/model.rs");

assert.match(query, /t\.source_reference/,
  "credit review projects the provider-feed source reference");
assert.match(model, /pub source_reference: Option<String>/,
  "credit rows retain the provider-feed source reference");
assert.match(model, /row\.source_reference\s*\.as_deref\(\)/,
  "safe payer evidence prefers the provider-feed source reference");
assert.match(model, /\.or\(row\.external_reference\.as_deref\(\)\)/,
  "legacy external references remain a fallback");
console.log("issue 4389 Billing source reference projection: PASS");
