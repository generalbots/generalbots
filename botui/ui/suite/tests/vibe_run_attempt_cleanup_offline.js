"use strict";

// Source-level regression for failed Vibe launch proxy cleanup. No VM, Cargo,
// provider, browser or external service is used.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../..");
const deploy = fs.readFileSync(path.join(root, "botserver/crates/botvibe/src/vm_incus/run_deploy.rs"), "utf8");
const rollback = fs.readFileSync(path.join(root, "botserver/crates/botvibe/src/vm_incus/run_rollback.rs"), "utf8");

assert.match(deploy, /proxy_created = self\s*\.attach_run_proxy_device\(name, host_port\)/);
assert.match(deploy, /cleanup_run_attempt\(name, &attempted, &deps, proxy_created, host_port\)/);
assert.match(deploy, /return Ok\(false\);[\s\S]*?Ok\(true\)/,
  "pre-existing proxies are not tagged as attempt-owned; a newly added proxy is");
assert.match(rollback, /if proxy_created\s*\{\s*self\.remove_run_proxy_device_if_matches\(name, host_port\);\s*\}/);
assert.match(deploy, /value == expected_listen[\s\S]*?value == "tcp:127\.0\.0\.1:3000"[\s\S]*?"remove"/,
  "cleanup removes a proxy only after both endpoint settings still match");

console.log("vibe_run_attempt_cleanup_offline: all checks passed");
