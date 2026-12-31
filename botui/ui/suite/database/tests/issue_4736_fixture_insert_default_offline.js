"use strict";

/* #4736 — the deterministic sample table must allow admin row inserts
   without the caller supplying the UUID primary key. */

const fs = require("fs");
const path = require("path");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const fixture = JSON.parse(fs.readFileSync(
  path.join(ROOT, "botserver/crates/botdatabase/fixtures/database_mvp_4736.json"), "utf8"));
const source = fs.readFileSync(
  path.join(ROOT, "botserver/crates/botdatabase/src/fixture.rs"), "utf8");

const id = fixture.columns.find((column) => column.name === "id");
assert.ok(id, "fixture has id column");
assert.ok(/DEFAULT\s+gen_random_uuid\(\)/i.test(id.type),
  "sample table id must have a generated UUID default");
assert.ok(source.includes("ALTER TABLE {table} ALTER COLUMN id SET DEFAULT gen_random_uuid()"),
  "fixture rerun must backfill the id default on existing sample tables");

console.log("issue 4736 database fixture insert default: PASS");
