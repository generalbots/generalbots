#!/usr/bin/env node
"use strict";

/* #4729 — the quote endpoint accepts JSON, so the form must not submit an
 * HTMX form-encoded body with field names the API does not understand. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../..");

const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/billing/partials/quote-form.html"),
  "utf8"
);

assert.match(source, /<form id="quote-form" class="invoice-form">/);
assert.doesNotMatch(source, /hx-post="\/api\/billing\/quotes"/);
assert.match(source, /fetch\('\/api\/billing\/quotes',\s*\{[\s\S]*method: 'POST'/);
assert.match(source, /'Content-Type': 'application\/json'/);
assert.match(source, /customer_id:\s*account\.value/);
assert.match(source, /customer_name:\s*selected \? selected\.textContent\.trim\(\) : null/);
assert.match(source, /action:\s*event\.submitter && event\.submitter\.value === 'send' \? 'send' : 'draft'/);
assert.match(source, /items:\s*items/);
assert.match(source, /target: '#quotes-table-body'/);
assert.match(source, /id="quote-form-status"[^>]*role="status"[^>]*aria-live="polite"/);
assert.match(source, /if \(submitting\) return;/);

for (const match of source.matchAll(/<script>([\s\S]*?)<\/script>/g)) {
  assert.doesNotThrow(() => new vm.Script(match[1]), "quote form script is valid JavaScript");
}

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = fs.readFileSync(
    path.join(root, "botlib/locales", locale, "ui-business.ftl"),
    "utf8"
  );
  for (const key of ["billing-quote-required", "billing-quote-saving", "billing-quote-save-failed"]) {
    assert.match(catalog, new RegExp(`^${key}\\s*=`, "m"), `${locale} has ${key}`);
  }
}

const quoteApi = fs.readFileSync(
  path.join(root, "botserver/crates/botbilling/src/api/record_payment.rs"),
  "utf8"
);
assert.match(quoteApi, /let action = req\.action\.as_deref\(\)\.unwrap_or\("draft"\);/);
assert.match(quoteApi, /action must be draft or send/);
assert.match(quoteApi, /let status = if action == "send" \{ "sent" \} else \{ "draft" \};/);
assert.match(quoteApi, /sent_at: \(action == "send"\)\.then_some\(now\)/);

console.log("issue 4729 Billing quote JSON submission offline: PASS");
