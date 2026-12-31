#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline Drive lifecycle regression guard.
 *
 * Static source contract for the Drive cleanup defects observed in the live
 * two-user UAT: rename must move share rows (full key and UI-relative paths),
 * delete must remove those rows, and deleting an empty folder marker must
 * remove the trailing-slash marker through the public API and the UI trash
 * flow. No server, browser, cargo or live UAT claim is involved.
 *
 * Run: node scripts/tests/issue_2996_drive_cleanup_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
let checks = 0;
function ok(condition, message) {
  assert(condition, `drive cleanup offline: ${message}`);
  checks += 1;
}
function tokens(text, wanted, prefix) {
  for (const token of wanted) ok(text.includes(token), `${prefix}: ${token}`);
}

const sharePaths = read(
  "botserver/crates/botdrive/src/drive_handlers/share_paths.rs"
);
tokens(
  sharePaths,
  [
    "fn share_path_candidates",
    "fn share_path_matches",
    "fn rewrite_share_path",
    "fn sync_share_paths",
    "fn remove_shares_for_path",
    "scope_prefix.trim_matches('/')",
    "normalize_path(key)",
    "users/",
    "UPDATE drive_shares SET bucket = $1, path = $2 WHERE id::text = $3",
    "DELETE FROM drive_shares WHERE id::text = $1",
    "relative_share_path_follows_a_file_rename",
    "folder_rename_rewrites_the_folder_row_and_descendants",
    "delete_matches_full_and_relative_rows_and_folder_descendants",
  ],
  "share path bookkeeping"
);

const move = read(
  "botserver/crates/botdrive/src/drive_handlers/move_file.rs"
);
tokens(
  move,
  [
    "sync_share_paths(",
    "&from_key,",
    "&to_key,",
    "&prefix,",
    "true,",
    "false,",
  ],
  "move/rename share sync"
);
ok(
  !move.includes("sync_share_paths(&state, &src_bucket, &dest_bucket, &from_key, &to_key)"),
  "rename no longer calls the key-only share update"
);

const listFiles = read(
  "botserver/crates/botdrive/src/drive_handlers/list_files.rs"
);
tokens(
  listFiles,
  [
    "delete_folder_entry(",
    "remove_shares_for_path(",
    "&prefix,",
    "invalidate_quota();",
  ],
  "permanent delete cleanup"
);
const folderDelete = read(
  "botserver/crates/botdrive/src/drive_handlers/folder_delete.rs"
);
tokens(
  folderDelete,
  [
    "folder_marker(key)",
    "parent_prefix(key)",
    "list_objects_with_metadata(bucket, Some(&marker))",
    "drive.delete_object(bucket, object_key)",
    "remove_shares_for_path(state, bucket, key, scope_prefix, true)",
    "empty_folder_marker_is_the_delete_target",
    "folder_delete_targets_include_marker_and_children_without_duplicates",
  ],
  "empty folder marker delete"
);

const listTrash = read(
  "botserver/crates/botdrive/src/drive_handlers/list_trash.rs"
);
tokens(
  listTrash,
  [
    "remove_shares_for_path(&state, &bucket, &key, &prefix, false)",
    "remove_shares_for_path(&state, &bucket, &key, &prefix, true)",
    "row.original_path",
    "row.user_id",
  ],
  "trash move/purge cleanup"
);
const trashEmpty = read(
  "botserver/crates/botdrive/src/drive_handlers/trash_empty.rs"
);
tokens(
  trashEmpty,
  ["remove_shares_for_path(", "row.original_path", "row.is_dir"],
  "empty trash cleanup"
);

const uiActions = read("botui/ui/suite/drive/modules/98_actions.js");
tokens(
  uiActions,
  [
    'apiRequest("/trash/move"',
    "body: JSON.stringify({ bucket: bucket || driveBucketForPath(path), path: path, scope: currentScope })",
    "async function deleteItem",
  ],
  "Drive UI delete path"
);
const uiFolder = read("botui/ui/suite/drive/modules/05_files.js");
tokens(
  uiFolder,
  ['apiRequest("/createFolder"', "path: currentPath", "name: String(name).trim()"],
  "Drive UI folder create"
);

console.log(`issue 2996 drive cleanup offline: PASS checks=${checks}`);
