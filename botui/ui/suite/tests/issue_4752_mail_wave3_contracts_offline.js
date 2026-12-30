#!/usr/bin/env node
"use strict";
/* #4752 wave3 — offline source contracts for missing-row statuses, default
 * signature fallback parity and fixture primary preservation. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const has = (source, token, label) => assert.ok(source.includes(token), label);

const htmx = read("botserver/crates/botemail/src/handlers/htmx/list_emails_htmx.rs");
has(htmx, "Result<Option<LoadedMessage>, String>", "content lookup returns Option");
assert.ok(!htmx.includes('.ok_or_else(|| "Email not found".to_string())'),
  "missing content is not mapped to EmailError 500");
has(htmx, "Ok(None) => {\n            return Ok((\n                StatusCode::NOT_FOUND", "missing content returns 404");
has(htmx, "Ok(Ok(0)) => (\n            StatusCode::NOT_FOUND", "second delete returns 404");

const signatureRead = read("botserver/crates/botemail/src/handlers/signature_read.rs");
const signatureList = read("botserver/crates/botemail/src/signature_list.rs");
has(signatureRead, "load_default_signature(&pool, user_id)", "default uses shared loader");
has(signatureList, "pub(crate) fn load_default_signature", "default loader exists");
has(signatureList, "BASE_SIGNATURE_SELECT", "list fallback columns exist");
has(signatureList, "BASE_SIGNATURE_BY_ID_SELECT", "detail fallback columns exist");
has(signatureList, "load_signature_by_id", "detail uses shared fallback");
has(signatureRead, "Failed to load default signature", "default query errors are logged");
has(signatureRead, "StatusCode::INTERNAL_SERVER_ERROR", "default DB failure stays 500");
assert.ok(!signatureRead.includes("let query = format!(\n        \"{SIGNATURE_SELECT}"),
  "default endpoint no longer bypasses the fallback loader");

const fixtureSeed = read("botserver/crates/botemail/src/fixture_seed.rs");
assert.ok(!fixtureSeed.includes("UPDATE user_email_accounts SET is_primary = false"),
  "fixture seed never demotes an owner's real primary mailbox");
has(fixtureSeed, "fixture_is_primary = other_primary.is_none() && oldest_real.is_none()",
  "fixture is primary only without a real mailbox");
has(fixtureSeed, "Fixture real primary restore failed", "legacy demotion restores the real primary");
const accounts = read("botserver/crates/botemail/src/handlers/accounts.rs");
has(accounts, "Failed to restore primary account", "account deactivation restores an active primary");
has(accounts, "candidate.is_active = true", "restore picks an active account");
console.log("issue 4752 mail wave3 contracts: PASS");
