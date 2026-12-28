#!/usr/bin/env node
"use strict";

/* #4267 — keep native MPP reader wiring and its release fixture policy visible. */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (relative) => fs.readFileSync(path.join(ROOT, relative), "utf8");

const dispatch = read("botserver/crates/botproject/src/import/import.rs");
const importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
const notices = read("botserver/crates/botproject/THIRD-PARTY-NOTICES.md");
const fixtureDir = path.join(ROOT, "botserver/crates/botproject/tests/fixtures/mpp");

assert.match(dispatch, /ImportFormat::MsProjectMpp\s*=>\s*self\.import_ms_project_mpp/);
assert.match(importer, /alterion_mpp_parser::read_from/);
assert.match(importer, /CFB_SIGNATURE/);
assert.match(notices, /immutable checked-in release input/);
assert.match(notices, /no Node\.js\/npm fixture generator/);
assert.deepStrictEqual(
  fs.readdirSync(fixtureDir).filter((name) => /\.(?:js|ts|cjs|mjs|cmd)$/i.test(name)),
  [],
  "release MPP fixtures must not contain a generator",
);

console.log("issue 4267 MPP reader release blockers: PASS");
