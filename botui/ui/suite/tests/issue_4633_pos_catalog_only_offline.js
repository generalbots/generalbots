#!/usr/bin/env node
"use strict";

/*
 * #4633 — POS must load only the branch catalog from /api/pos/products. The
 * local hardcoded sample mode and synthetic sample-1/SAMPLE-1 products are
 * removed; branch sample data is seeded/cleared through botsampledata and
 * sample SKU rows are refused by checkout.
 * Run: node botui/ui/suite/tests/issue_4633_pos_catalog_only_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/pos/pos.html");
const pos = read("botui/ui/suite/pos/pos.js");
const recovery = read("botui/ui/suite/pos/pos-recovery.js");
const customer = read("botui/ui/suite/pos/pos-customer.js");
const checkout = read("botui/ui/suite/pos/pos-checkout.js");
const validation = read("botserver/crates/botpos/src/validation.rs");

for (const [name, source] of [["pos.html", html], ["pos.js", pos], ["pos-recovery.js", recovery], ["pos-customer.js", customer]]) {
  for (const forbidden of ["toggleSampleMode", "sampleMode", "sampleBackup", "pos-sample-toggle", "pos-sample-banner", "pos-sample-state", "SAMPLE-1", "SAMPLE-2", "sample-1", "sample-2"]) {
    assert.ok(!source.includes(forbidden), `${name} must not contain ${forbidden}`);
  }
}

assert.match(pos, /\/api\/pos\/products/);
assert.match(recovery, /var VERSION = 2;/);
assert.match(recovery, /data\.version !== VERSION/);
assert.ok(!recovery.includes("mode === \"sample\""), "undo history has no sample mode");
assert.match(checkout, /pos-sample-item/);
assert.match(validation, /const SAMPLE_SKU_PREFIX: &str = "gb-sample-";/);
assert.match(validation, /is_sample_sku\(Some\(&pos\.sku\)\)/);
assert.match(validation, /is_sample_sku\(product\.sku\.as_deref\(\)\)/);

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/ui-app-workflows.ftl`);
  assert.ok(catalog.includes("pos-conflict-sample = "), `${locale} has pos-conflict-sample`);
  assert.ok(!/^pos-sample-/m.test(catalog), `${locale} removed obsolete POS sample mode keys`);
}

console.log("issue 4633 POS catalog-only and sample SKU guard: PASS");
