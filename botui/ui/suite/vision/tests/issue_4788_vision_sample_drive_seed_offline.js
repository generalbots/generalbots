#!/usr/bin/env node
"use strict";

/* #4788 — the deterministic Vision Drive fixture must be wired into boot and
 * use the same user bucket/key contract as scope=user listings. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
const read = (relative) => fs.readFileSync(path.join(root, relative), "utf8");
const sample = read("botserver/crates/botvision/src/sample.rs");
const boot = read("botserver/src/main_body.rs");

assert.match(sample, /pub fn sample_drive_bucket\(\) -> String/);
assert.match(sample, /format!\("user-\{SAMPLE_USER_ID\}"\)/,
  "the fixture uses the botdrive user bucket shape");
assert.match(sample, /format!\("users\/\{SAMPLE_USER_ID\}\/vision\/\{file_name\}"\)/,
  "the fixture uses the botdrive user-scope key prefix");
assert.match(sample, /pub fn sample_documents\(\) -> \[SampleDocument; 3\]/,
  "the fixture remains two images plus one PDF");
assert.match(boot,
  /#\[cfg\(feature = "vision"\)\][\s\S]*?botvision::sample::seed_drive_documents\(/,
  "sample boot invokes the Vision Drive seed when Vision is enabled");

console.log("issue 4788 Vision sample Drive seed: PASS");
