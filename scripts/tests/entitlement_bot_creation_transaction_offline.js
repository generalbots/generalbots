"use strict";

const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const root = path.resolve(__dirname, "../..");
const read = file => fs.readFileSync(path.join(root, file), "utf8");

test("default bot entitlement check and insert share one transaction", () => {
  const source = read("botserver/src/main_module/drive_monitors/start_drive_monitors.rs");
  const start = source.indexOf("let default_bot_result = {");
  const end = source.indexOf("#[cfg(not(feature = \"billing\"))]", start);
  const billingPath = source.slice(start, end);

  assert.ok(start >= 0 && end > start, "billing transaction block is present");
  assert.match(billingPath, /conn\.transaction::<\(\), botbilling::entitlements::EntitlementError, _>\(\|tx\|/);
  assert.match(billingPath, /FOR UPDATE/);
  assert.match(billingPath, /if !existing_active\s*\{\s*botbilling::entitlements::assert_org_entitlement_tx\(\s*tx,/);
  assert.match(billingPath, /\.execute\(tx\)/);
  assert.doesNotMatch(billingPath, /\.execute\(&mut conn\)/);
});

test("Drive discovered bot entitlement check covers insert and conflict recovery", () => {
  const source = read("botserver/src/main_module/drive_monitors/ensure_tenant_and_org.rs");
  const start = source.lastIndexOf("#[cfg(feature = \"billing\")]\n    {");
  const end = source.indexOf("#[cfg(not(feature = \"billing\"))]", start);
  const billingPath = source.slice(start, end);

  assert.ok(start >= 0 && end > start, "billing transaction block is present");
  assert.match(billingPath, /conn\.transaction::<\(\), botbilling::entitlements::EntitlementError, _>\(\|tx\|/);
  assert.match(source, /if let Some\(existing_id\)[\s\S]*?lock_org_entitlement_tx\(\s*tx,[\s\S]*?if !active\s*\{\s*botbilling::entitlements::assert_org_entitlement_tx\(\s*tx,/);
  assert.ok(source.slice(source.indexOf("if inserted == 0")).includes("WHERE slug = $1 AND org_id = $2 AND branch_id = $3"));
  assert.match(source, /WHERE id = \$1 AND org_id = \$2 AND branch_id = \$3/);
  assert.match(source, /ON CONFLICT \(slug\) DO NOTHING/);
  assert.doesNotMatch(source, /UPDATE bots[^;]*WHERE name = '\{name\}'/);
  assert.doesNotMatch(source, /ON CONFLICT \(slug\) DO UPDATE SET[^;]*org_id =/);
  assert.match(source, /WHERE \(lower\(slug\) = lower\(\$1\) OR lower\(name\) = lower\(\$1\)\) \\\s*AND org_id = \$2 AND branch_id = \$3/);
  assert.match(source, /bind::<diesel::sql_types::Text, _>\(bot_name\)[\s\S]*?bind::<diesel::sql_types::Uuid, _>\(org_id\)[\s\S]*?bind::<diesel::sql_types::Uuid, _>\(branch_id\)/);
});
