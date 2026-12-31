#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline Drive shared-write bucket contract.
 *
 * The live two-user UAT showed a drop-box write without a bucket succeeded,
 * while passing the owner's explicit personal bucket was refused 403 before
 * the `drive_shares` write grant was consulted. The shared write handler must
 * accept the explicit owner bucket as a grant candidate, keep the grant lookup
 * as the authority, and reuse that bucket for the actual write.
 *
 * Source contract only: no server, browser, cargo or live UAT claim.
 *
 * Run: node scripts/tests/issue_2996_drive_share_bucket_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
let checks = 0;
function ok(condition, message) {
  assert(condition, `drive share bucket offline: ${message}`);
  checks += 1;
}
function tokens(text, wanted, prefix) {
  for (const token of wanted) ok(text.includes(token), `${prefix}: ${token}`);
}

const shareGuard = read(
  "botserver/crates/botdrive/src/drive_handlers/share_guard.rs"
);
tokens(
  shareGuard,
  [
    "fn shared_write_bucket(",
    "requested_owner: &str",
    "caller_id: &str",
    "FileScope::User",
    "FileScope::Bot",
    "user_scope::get_user_bucket(requested_owner)",
    "pub fn caller_may_write_shared(",
    "shared_write_accepts_the_explicit_owner_personal_bucket",
    "shared_write_without_bucket_still_targets_the_owner_bucket",
    "shared_write_treats_a_stale_caller_bucket_as_a_hint",
  ],
  "shared write bucket resolver"
);

const transfer = read(
  "botserver/crates/botdrive/src/drive_handlers/transfer.rs"
);
tokens(
  transfer,
  [
    "let mut shared_bucket = None;",
    "share_guard::shared_write_bucket(",
    "share_guard::caller_may_write_shared(",
    "shared_bucket = Some(owner_bucket);",
    "let bucket = match shared_bucket",
    "Some(bucket) => bucket,",
    "None => resolve_bucket(",
  ],
  "drop-box upload shared bucket"
);
const helperAt = transfer.indexOf("share_guard::shared_write_bucket(");
const matchAt = transfer.indexOf("let bucket = match shared_bucket");
ok(helperAt > 0 && matchAt > helperAt, "shared bucket resolved before the write bucket");
ok(
  !transfer.slice(helperAt, matchAt).includes("resolve_bucket("),
  "explicit owner bucket bypasses the tenant allow-list before the grant check"
);
ok(
  transfer.includes('"This share does not allow editing"'),
  "a missing write grant is still refused fail-closed"
);

const sharePaths = read(
  "botserver/crates/botdrive/src/drive_handlers/share_paths.rs"
);
tokens(
  sharePaths,
  [
    "fn sync_share_paths(",
    "fn remove_shares_for_path(",
    "relative_share_path_follows_a_file_rename",
    "delete_matches_full_and_relative_rows_and_folder_descendants",
  ],
  "share path rename/delete regression"
);

console.log(`issue 2996 drive share bucket offline: PASS checks=${checks}`);
