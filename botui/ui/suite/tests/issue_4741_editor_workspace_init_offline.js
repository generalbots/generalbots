#!/usr/bin/env node
"use strict";
/* #4741 — signed-in tenant branches can explicitly initialize an empty Editor workspace
 * without overwriting shared files or auto-seeding non-sample branches. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const fixtures = read("botserver/crates/boteditor/src/fixtures.rs");
const workspace = read("botserver/crates/boteditor/src/workspace.rs");
const handlers = read("botserver/crates/boteditor/src/handlers/search.rs");
const mod = read("botserver/crates/boteditor/src/handlers/mod.rs");
const routes = read("botserver/crates/boteditor/src/routes.rs");
const book = read("botbook/src/07-user-interface/apps/editor.md");

assert.match(fixtures, /ensure_branch_workspace/);
assert.match(fixtures, /gb-editor-workspace-v1/);
assert.match(fixtures, /if !root\.join\(SAMPLE_README_PATH\)\.exists\(\)/);
assert.match(fixtures, /seed_branch_records/);
assert.match(fixtures, /branch_id != SAMPLE_BRANCH_ID/, "sample auto-seed remains sample-only");
assert.match(workspace, /if scope\.sample/, "other branches still start empty until explicit init");
assert.match(handlers, /pub async fn init_workspace/);
assert.match(handlers, /workspace_scope_required/);
assert.match(handlers, /workspace_not_empty/);
assert.match(handlers, /ensure_branch_fixture/);
assert.match(mod, /init_workspace/);
assert.match(routes, /\/api\/editor\/workspace\/init", post\(handlers::init_workspace\)/);
assert.match(book, /POST \/api\/editor\/workspace\/init/);
console.log("issue 4741 Editor explicit workspace init: PASS");
