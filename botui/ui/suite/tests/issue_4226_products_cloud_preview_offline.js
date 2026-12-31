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
