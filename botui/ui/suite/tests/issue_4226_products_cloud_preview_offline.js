#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/products/products-cloud.js"), "utf8");
const html = fs.readFileSync(path.join(root, "botui/ui/suite/products/products.html"), "utf8");

assert.match(source, /const benefits = Array\.isArray\(data\.public_benefits\)/,
  "preview accepts public benefits from the server result");
assert.match(source, /esc\(benefits\.join\(" · "\)/,
  "preview escapes public copy before rendering it");
assert.match(source, /products-cloud-period.*data\.period/,
  "preview identifies the billing interval");
assert.match(source, /products-cloud-final-price/);
const formatterSource = source.match(/function formatMinorAmount\(amount, currency\) \{[\s\S]*?\n    \}/);
assert.ok(formatterSource, "preview converts minor units into a customer-readable price");
const formatMinorAmount = new Function(`${formatterSource[0]}; return formatMinorAmount;`)();
assert.strictEqual(formatMinorAmount(399, "USD"), new Intl.NumberFormat(undefined, { style: "currency", currency: "USD" }).format(3.99));
assert.strictEqual(formatMinorAmount(399, "JPY"), new Intl.NumberFormat(undefined, { style: "currency", currency: "JPY" }).format(399));
assert.strictEqual(formatMinorAmount(3999, "KWD"), new Intl.NumberFormat(undefined, { style: "currency", currency: "KWD" }).format(3.999));
assert.strictEqual(formatMinorAmount(null, "USD"), "—");
assert.strictEqual(formatMinorAmount("invalid", "USD"), "invalid USD", "invalid server amounts remain visible without unsafe numeric coercion");
const amountSource = source.match(/function toMinorAmount\(amount, currency\) \{[\s\S]*?\n    \}/);
assert.ok(amountSource, "offer saving validates list prices at currency precision");
const toMinorAmount = new Function(`${amountSource[0]}; return toMinorAmount;`)();
assert.strictEqual(toMinorAmount("12.34", "USD"), 1234, "two-decimal price converts to minor units");
assert.strictEqual(toMinorAmount("12", "JPY"), 12, "zero-decimal currency keeps whole units");
assert.strictEqual(toMinorAmount("12.345", "KWD"), 12345, "three-decimal currency preserves mills");
assert.strictEqual(toMinorAmount("12.345", "USD"), null, "excess precision is rejected instead of rounded");
assert.strictEqual(toMinorAmount("0", "USD"), 0, "free offers remain valid");
assert.strictEqual(toMinorAmount("12.3400", "USD"), 1234);
assert.strictEqual(toMinorAmount("-1", "USD"), null, "negative price is rejected");
assert.strictEqual(toMinorAmount("1e2", "USD"), null, "exponential notation is rejected");
assert.match(source, /priceList\.currency[^\n]*draft\.currency/);
assert.match(source, /toMinorAmount\(priceItem\.price, draft\.currency\) == null/);
assert.match(source, /Final price"\)\) \+ ': ' \+ esc\(formatMinorAmount\(/,
  "preview no longer labels a raw minor-unit integer as the final customer price");
assert.ok(source.includes("const publishedRevision = result.data.revision.revision;"));
assert.ok(source.includes("state.expected = publishedRevision;"));
assert.ok(source.includes("{ revision: publishedRevision }"));
assert.ok(source.includes("/api/products/items?seller_catalog=true&is_active=true"));
assert.ok(html.indexOf('GBAppLifecycle.begin("products")') < html.indexOf('window.GBProductsApp.mount()'));
assert.match(html, /id="products-cloud-preview"[^>]*role="status"[^>]*aria-live="polite"/);

const locales = ["en", "pt-BR", "it", "ru", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "products-cloud-offers.ftl"), "utf8");
  assert.match(catalog, /^products-cloud-none\s*=/m, `${locale} has the empty benefits fallback`);
}

console.log("issue 4226 Products Cloud preview offline: PASS");
