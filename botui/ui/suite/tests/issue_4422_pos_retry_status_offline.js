#!/usr/bin/env node
"use strict";

/*
 * #4422 — after a lost response the cashier clicks "Check status and retry".
 * When the status lookup finds the recorded sale, markSold clears the cart.
 * confirmOrder must stop there instead of falling through to POST an empty
 * cart and replacing the receipt with "Enter a whole positive quantity...".
 * Run: node botui/ui/suite/tests/issue_4422_pos_retry_status_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const posSource = read("botui/ui/suite/pos/pos.js");
assert.ok(posSource.includes("if (this.state.pendingOrder || !this.state.cart.length) return;"),
  "confirmOrder stops when status recovery clears the cart");

const ctx = {
  console,
  setTimeout(fn) { fn(); return 1; },
  clearTimeout() {},
  window: null,
  document: {
    getElementById() { return null; },
    querySelector() { return null; },
    createElement() {
      const el = { _text: "", innerHTML: "" };
      Object.defineProperty(el, "textContent", {
        get() { return this._text; },
        set(v) { this._text = String(v); this.innerHTML = this._text; },
      });
      return el;
    },
  },
};
ctx.window = ctx;
vm.runInNewContext(posSource, ctx, { filename: "pos.js" });
const app = ctx.window.PosApp;
assert.ok(app, "PosApp loaded");

function resetApp(overrides) {
  app.state = Object.assign({
    products: [], cart: [{ id: "p1", name: "Item", price: 10, qty: 1 }],
    paymentMethod: "cash", categories: [], activeCategory: "all", submitting: false,
    taxRate: 0, catalogState: "ready", pendingOrder: { order: { client_reference: "ref-1" }, at: 1 },
    receiptFor: null, checkoutReference: "ref-1",
  }, overrides || {});
  app.renderCart = function () { this.state.submitting = false; };
  app.loadProducts = function () {};
  app.buildOrder = function () { return { items: this.state.cart.map(i => ({ product_id: i.id, quantity: i.qty })) }; };
  app.announce = function (text, kind) { this.__lastAnnounce = { text, kind }; };
  app.handleCheckoutError = async function (error) { this.__error = error; };
  app.persistCart = function () {};
  app.isDraftOrder = function () { return false; };
  app.receiptFor = null;
}

(async () => {
  // Case 1: pending order resolves to a recorded sale -> markSold clears cart.
  resetApp();
  let apiCalls = 0;
  app.api = async function () { apiCalls += 1; const e = new Error("empty cart"); e.status = 400; e.code = "pos-invalid-quantity"; throw e; };
  app.checkSaleStatus = async function () { this.state.pendingOrder = null; this.markSold("order-1", {}); };
  await app.confirmOrder();
  assert.strictEqual(apiCalls, 0, "no POST after recovery; empty-cart fallthrough removed");
  assert.strictEqual(app.state.receiptFor, "order-1", "recovered receipt remains shown");
  assert.ok(!app.__error, "no bogus quantity error is produced");
  assert.ok(!/whole positive quantity/i.test(String((app.__lastAnnounce || {}).text || "")),
    "live status does not show the stale quantity error");

  // Case 2: status lookup finds no sale -> pending cleared, cart kept, POST runs once.
  resetApp();
  let posts = 0;
  app.api = async function () { posts += 1; return { id: "order-2", status: "completed", client_reference: "ref-1" }; };
  app.checkSaleStatus = async function () { this.state.pendingOrder = null; };
  await app.confirmOrder();
  assert.strictEqual(posts, 1, "normal retry after not-found still posts the preserved cart");
  assert.strictEqual(app.state.receiptFor, "order-2", "new sale receipt is stored");

  // Case 3: status says still pending -> no POST.
  resetApp();
  let pendingPosts = 0;
  app.api = async function () { pendingPosts += 1; throw new Error("should not submit"); };
  app.checkSaleStatus = async function () { /* pendingOrder remains */ };
  await app.confirmOrder();
  assert.strictEqual(pendingPosts, 0, "still-pending order blocks another POST");

  console.log("issue 4422 POS retry recovery empty-cart fallthrough: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
