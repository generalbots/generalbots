#!/usr/bin/env node
"use strict";

/*
 * #4058 — Vision history returned every stored image_url on each mount and
 * refresh, so opening the app re-transferred the whole scan payload. The list
 * endpoint is metadata-only now and a reviewer fetches one original only when
 * they open a row.
 *
 * This is a route/handler contract check: it runs without rustc, a browser,
 * a server, a database or the network.
 * Run: node botui/ui/suite/tests/issue_4058_vision_history_payload_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const ROUTES = path.join(ROOT, "botserver/crates/botvision/src/routes.rs");
const HANDLERS = path.join(ROOT, "botserver/crates/botvision/src/handlers.rs");

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function functionBody(source, name) {
  const start = source.indexOf("pub async fn " + name);
  assert.ok(start !== -1, "handler " + name + " exists");
  const next = source.indexOf("\npub async fn ", start + 1);
  return source.slice(start, next === -1 ? source.length : next);
}

const routes = fs.readFileSync(ROUTES, "utf8");
const handlers = fs.readFileSync(HANDLERS, "utf8");

// The workspace uses axum 0.7 path parameters (`:id`); `{id}` is a literal
// segment and never matches a request.
check(/"/.test(routes) && routes.includes('/api/vision/history/:id"'),
  "the detail route uses the axum `:id` syntax");
check(!/\.route\(".*\{[a-z_]+\}.*"/.test(routes),
  "no route uses the non-matching `{param}` syntax");

const list = functionBody(handlers, "list_history");
const detail = functionBody(handlers, "get_history_item");

check(!/"image_url"\s*:\s*r\.image_url/.test(list),
  "the history list does not serialise image_url");
check(/"image_url"\s*:\s*row\.image_url/.test(detail),
  "the single-record handler returns image_url only when a row is opened");
check(/FROM vision_analysis WHERE id = \$1 AND branch_id = \$2/.test(detail),
  "the detail lookup is scoped to the row id and branch");

console.log("issue_4058_vision_history_payload: " + passed + " checks passed");
