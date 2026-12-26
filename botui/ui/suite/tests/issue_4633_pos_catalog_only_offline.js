#!/usr/bin/env node
"use strict";

/*
 * #4633 — POS must load only the branch catalog from /api/pos/products. The
 * local hardcoded sample mode and synthetic sample-1/SAMPLE-1 products are
 * removed; branch sample data is seeded/cleared through botsampledata and
 * sample SKU rows stay visible but cannot be sold.
 * Run: node botui/ui/suite/tests/issue_4633_pos_catalog_only_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/pos/pos.html");
const pos = read("botui/ui/suite/pos/pos.js");
const checkout = read("botui/ui/suite/pos/pos-checkout.js");
const recovery = read("botui/ui/suite/pos/pos-recovery.js");
const customer = read("botui/ui/suite/pos/pos-customer.js");
const validation = read("botserver/crates/botpos/src/validation.rs");
const handlers = read("botserver/crates/botpos/src/handlers.rs");
const catalog = read("botserver/crates/botpos/src/catalog.rs");
const productMap = read("botserver/crates/botpos/src/product_map.rs");
const branchMod = read("botserver/crates/botsampledata/src/branch/mod.rs");
const branchSeed = read("botserver/crates/botsampledata/src/branch/seed.rs");

// --- Source contracts -------------------------------------------------------
for (const [name, source] of [["pos.html", html], ["pos.js", pos], ["pos-recovery.js", recovery], ["pos-customer.js", customer]]) {
  for (const forbidden of ["toggleSampleMode", "sampleMode", "sampleBackup", "pos-sample-toggle", "pos-sample-banner", "pos-sample-state", "SAMPLE-1", "SAMPLE-2", "sample-1", "sample-2"]) {
    assert.ok(!source.includes(forbidden), `${name} must not contain ${forbidden}`);
  }
}
assert.match(pos, /\/api\/pos\/products/);
assert.match(pos, /cache: 'no-store'/);
assert.match(recovery, /var VERSION = 2;/);
assert.match(recovery, /data\.version !== VERSION/);
assert.ok(!recovery.includes('mode === "sample"'), "undo history has no sample mode");
assert.match(checkout, /pos-sample-item/);
assert.match(validation, /const SAMPLE_SKU_PREFIX: &str = "gb-sample-";/);
assert.match(validation, /pub\(crate\) fn is_sample_sku/);
assert.match(validation, /is_sample_sku\(Some\(&pos\.sku\)\)/);
assert.match(validation, /is_sample_sku\(product\.sku\.as_deref\(\)\)/);

// The catalog API marks botsampledata rows as display-only; POS cards render
// that flag and both scan and add-to-cart refuse them before any order POST.
assert.match(handlers, /pub sample: bool,/);
assert.match(catalog, /let sample = is_sample_sku\(Some\(&row\.sku\)\)/);
assert.match(catalog, /row\.product_id\.is_some_and\(\|id\| sample_product_ids\.contains\(&id\)\)/);
assert.match(catalog, /let sample = is_sample_sku\(product\.sku\.as_deref\(\)\);/);
assert.ok(!productMap.includes("sample:"), "botpos ProductView stays compatible with retail");
assert.match(branchMod, /pub const MARKER: &str = "gb-sample";/);
assert.match(branchSeed, /format!\("\{MARKER\}-\{suffix\}-\{code\}"\)/);

// --- Locale contracts -------------------------------------------------------
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const required = ["pos-empty-setup", "pos-empty-filter", "pos-empty-error", "pos-retry", "pos-product-sample", "pos-conflict-sample"];
const enLines = read("botlib/locales/en/ui-app-workflows.ftl");
const valueOf = (catalogText, key) => {
  const match = catalogText.match(new RegExp("^" + key + " = (.+)$", "m"));
  return match ? match[1] : "";
};
const enEmpty = valueOf(enLines, "pos-empty-setup");
for (const locale of locales) {
  const text = read(`botlib/locales/${locale}/ui-app-workflows.ftl`);
  for (const key of required) {
    assert.ok(text.includes(`${key} = `), `${locale} has ${key}`);
  }
  assert.ok(!/^pos-sample-/m.test(text), `${locale} removed obsolete POS sample mode keys`);
  if (locale !== "en") {
    assert.notStrictEqual(valueOf(text, "pos-empty-setup"), enEmpty, `${locale} localizes the empty POS catalog`);
  }
}

// --- Runtime: empty catalog, sample seed and sample clear -------------------
const elements = new Map();
function makeElement(id) {
  let text = "";
  const node = {
    id,
    innerHTML: "",
    value: "",
    disabled: false,
    hidden: false,
    attrs: {},
    style: { setProperty() {} },
    classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
    setAttribute(key, value) { this.attrs[key] = String(value); },
    getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null; },
    removeAttribute(key) { delete this.attrs[key]; },
    addEventListener() {},
    querySelector() { return null; },
    querySelectorAll() { return []; },
    appendChild() {},
    focus() {},
    select() {},
    contains() { return false; },
    getBoundingClientRect() { return { top: 0, bottom: 0, width: 0, height: 0 }; },
  };
  Object.defineProperty(node, "textContent", {
    get() { return text; },
    set(value) {
      text = String(value == null ? "" : value);
      node.innerHTML = text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    },
  });
  return node;
}
for (const id of ["pos-grid", "pos-categories", "pos-live-status", "pos-confirm", "pos-receipt", "cart-count", "cart-items", "cart-subtotal", "cart-tax", "cart-total", "posSearch", "posTaxRate", "pos-undo", "pos-clear"]) {
  elements.set(id, makeElement(id));
}
const root = makeElement("root");
const document = {
  readyState: "loading",
  cookie: "",
  body: root,
  documentElement: { classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } } },
  getElementById(id) { return elements.get(id) || null; },
  querySelector() { return root; },
  querySelectorAll() { return []; },
  createElement() { return makeElement(""); },
  addEventListener() {},
};
const storage = () => {
  const data = {};
  return {
    getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem(key, value) { data[key] = String(value); },
    removeItem(key) { delete data[key]; },
  };
};
const fetchCalls = [];
let responses = [];
const context = {
  console,
  document,
  localStorage: storage(),
  sessionStorage: storage(),
  setTimeout(fn) { fn(); return 1; },
  clearTimeout() {},
  fetch(url, options) {
    fetchCalls.push({ url, options: options || {} });
    const body = responses.shift();
    if (body === undefined) throw new Error(`unexpected fetch ${url}`);
    return Promise.resolve({ ok: true, status: 200, json: async () => body });
  },
};
context.window = context;
context.window.addEventListener = function () {};
vm.runInNewContext(pos, context, { filename: "pos.js" });
vm.runInNewContext(checkout, context, { filename: "pos-checkout.js" });
vm.runInNewContext(recovery, context, { filename: "pos-recovery.js" });
const app = context.window.PosApp;
assert.ok(app && typeof app.loadProducts === "function", "PosApp loaded with catalog helpers");

function resetState() {
  app.state = {
    products: [], cart: [], paymentMethod: "cash", categories: [], activeCategory: "all",
    submitting: false, taxRate: 0, catalogState: "loading", pendingOrder: null,
    receiptFor: null, checkoutReference: null,
  };
  elements.get("posSearch").value = "";
  elements.get("pos-grid").innerHTML = "";
  elements.get("pos-categories").innerHTML = "";
  elements.get("pos-live-status").textContent = "";
  elements.get("pos-confirm").disabled = true;
  elements.get("cart-items").innerHTML = "";
}
async function loadCatalog(rows) {
  responses.push(rows);
  await app.loadProducts();
}

const sampleRows = [
  { id: "11111111-1111-5111-8111-111111111111", sku: "gb-sample-70000003-LATTE", name: "Sample Latte", price: "4.50", stock: 40, category: "sample", active: true, availability: "available", sample: true },
  { id: "22222222-2222-5222-8222-222222222222", sku: "gb-sample-70000003-CROISSANT", name: "Sample Croissant", price: "3.25", stock: 25, category: "sample", active: true, availability: "available", sample: true },
  { id: "33333333-3333-5333-8333-333333333333", sku: "REAL-1", name: "Real Product", price: "5.00", stock: 3, category: "general", active: true, availability: "available", sample: false },
];

(async () => {
  // Empty branch catalog: no sample controls, no synthetic products.
  resetState();
  await loadCatalog([]);
  assert.strictEqual(app.state.catalogState, "ready");
  assert.strictEqual(fetchCalls[fetchCalls.length - 1].url, "/api/pos/products");
  assert.strictEqual(fetchCalls[fetchCalls.length - 1].options.cache, "no-store");
  assert.ok(elements.get("pos-grid").innerHTML.includes("No products are configured for this branch"), "empty catalog message is rendered");
  assert.strictEqual(elements.get("pos-grid").innerHTML.includes("Sample Latte"), false, "empty catalog has no seeded sample rows");
  assert.strictEqual(app.state.products.length, 0);
  assert.strictEqual(elements.get("pos-confirm").disabled, true);

  // Sample seed from botsampledata: rows appear as ordinary catalog entries,
  // but sample rows are display-only and refused before checkout.
  resetState();
  await loadCatalog(sampleRows);
  const seededGrid = elements.get("pos-grid").innerHTML;
  assert.ok(seededGrid.includes("Sample Latte") && seededGrid.includes("Sample Croissant"), "seeded sample products appear");
  assert.ok(seededGrid.includes("Real Product"), "real catalog rows stay visible beside samples");
  assert.ok(seededGrid.includes('data-product-sample="true"'), "sample rows carry the sample marker");
  assert.strictEqual(app.state.products.length, 3);
  const sampleProduct = app.state.products.find((item) => item.sku.startsWith("gb-sample-"));
  const realProduct = app.state.products.find((item) => item.sku === "REAL-1");
  assert.strictEqual(app.hasStock(sampleProduct), false, "sample product is not sellable");
  assert.strictEqual(app.hasStock(realProduct), true, "real product stays sellable");
  app.addToCart(sampleProduct.id);
  assert.strictEqual(app.state.cart.length, 0, "sample product cannot enter the cart");
  assert.ok(elements.get("pos-live-status").textContent.toLowerCase().includes("sample data"), "sample refusal is explained");
  app.addToCart(realProduct.id);
  assert.strictEqual(app.state.cart.length, 1, "real product still enters the cart");
  app.state.cart = [];

  // Sample clear: the next catalog reload removes only the sample rows.
  responses.push([sampleRows[2]]);
  await app.loadProducts();
  const clearedGrid = elements.get("pos-grid").innerHTML;
  assert.ok(!clearedGrid.includes("Sample Latte") && !clearedGrid.includes("data-product-sample"), "cleared sample products disappear on reload");
  assert.ok(clearedGrid.includes("Real Product"), "real catalog stays after sample clear");
  assert.strictEqual(app.state.products.length, 1);

  responses.push([]);
  await app.loadProducts();
  assert.ok(elements.get("pos-grid").innerHTML.includes("No products are configured for this branch"), "clearing the whole catalog returns to the empty state");

  // A legacy local-sample cart entry is discarded; no synthetic sale returns.
  context.window.sessionStorage.setItem("gb-pos-cart-recovery", JSON.stringify({
    version: 1,
    cart: [{ id: "sample-1", name: "Sample product 1", price: 9.9, qty: 1 }],
  }));
  resetState();
  app.restoreCart();
  assert.strictEqual(app.state.cart.length, 0, "legacy local-sample recovery entry is discarded");

  console.log("issue 4633 POS catalog-only, empty/sample-seed/sample-clear and sample SKU guard: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
