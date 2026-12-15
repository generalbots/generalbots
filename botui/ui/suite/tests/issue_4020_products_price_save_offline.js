#!/usr/bin/env node
"use strict";
/*
 * #4020 — a delayed base-price save must only touch the product it was fired
 * for. A slow PUT for A completes while B's comparison owns the panel: A's card
 * takes the saved price, B keeps its price, unsaved draft, validation, focus and
 * panel status, and the confirmation stays bound to the reviewed product.
 * Runs in botui/tests/lib/mini_dom.js. No server, no network, no timers.
 * Run: node botui/ui/suite/tests/issue_4020_products_price_save_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const code = fs.readFileSync(path.join(SUITE, "products/products-compare.js"), "utf8");
const markup = fs.readFileSync(path.join(SUITE, "products/products.html"), "utf8");
const reviewMarkup = markup.match(/<aside id="products-compare"[\s\S]*?<\/aside>/)[0];

/* mini_dom only ships the DOM surface the modules read; these two helpers are
   the ones products-compare.js calls. */
MiniNode.prototype.append ||= function append(...nodes) {
  nodes.forEach((node) => this.appendChild(node));
};
MiniNode.prototype.replaceChildren ||= function replaceChildren(...nodes) {
  this.innerHTML = "";
  this.append(...nodes);
};

const money = (value, currency) => new Intl.NumberFormat(undefined, {
  style: "currency", currency, minimumFractionDigits: 2, maximumFractionDigits: 2,
}).format(Number(value));
const response = (status, body) => ({ ok: status >= 200 && status < 300, status, json: async () => body });
const settle = async () => {
  for (let i = 0; i < 4; i += 1) await new Promise((resolve) => setImmediate(resolve));
};
const CURRENCY = { A: "USD", B: "BRL" };

function card(id, price) {
  return '<article class="product-card" data-id="' + id + '" data-name="Product ' + id +
    '" data-sku="sku-' + id.toLowerCase() + '" data-category="Plans" data-price="' + price +
    '" data-currency="' + CURRENCY[id] + '" data-unit="month">' +
    '<span class="product-name">Product ' + id + '</span>' +
    '<span class="product-price">' + money(price, CURRENCY[id]) + '</span>' +
    '<button type="button" data-compare-product="' + id + '">Compare prices</button></article>';
}

function boot(prices = { A: 100, B: 100 }) {
  const document = createDocument();
  document.body.innerHTML = '<div id="products-grid">' + card("A", prices.A) + card("B", prices.B) +
    "</div>" + reviewMarkup;
  const requests = [];
  const refreshes = [];
  const errors = [];
  const fetch = (url, options) => {
    if (url === "/api/products/price-lists") return Promise.resolve(response(200, []));
    const id = String(url).split("/").pop();
    assert.equal(options.method, "PUT");
    assert.ok(Object.hasOwn(prices, id), "unexpected product write: " + id);
    const price = JSON.parse(options.body).price;
    return new Promise((resolve) => {
      requests.push({
        id,
        price,
        finish(status) {
          if (status === 200) prices[id] = price;
          resolve(response(status, { price: String(price) }));
        },
      });
    });
  };
  const sandbox = {
    document, fetch, Date, JSON, Intl, Math, Number, Object, Array, String, RegExp, Promise,
    console: { log() {}, warn() {}, error: (...args) => errors.push(args.map(String).join(" ")) },
    htmx: { ajax(...args) { refreshes.push(args); } },
  };
  sandbox.window = sandbox;
  vm.runInNewContext(code, sandbox, { filename: "products-compare.js" });
  const byId = (suffix) => document.getElementById("products-compare-" + suffix);
  const findCard = (id) => document.querySelector('.product-card[data-id="' + id + '"]');
  return {
    document, requests, refreshes, errors, prices, byId,
    card: findCard,
    priceText(id) { return findCard(id).querySelector(".product-price").textContent; },
    open(id) { document.querySelector('[data-compare-product="' + id + '"]').click(); },
    close() { byId("close").click(); },
    draft(value) {
      const input = byId("override-value");
      input.value = value;
      input.dispatchEvent({ type: "input", target: input });
      input.focus();
      return input;
    },
    apply() { byId("apply").click(); },
    changeDate(value) {
      const input = byId("date");
      input.value = value;
      input.dispatchEvent({ type: "change", target: input });
    },
  };
}

/* Delayed A save lands while B owns the panel: A's card only, B untouched. */
async function lateSuccessUnderAnotherProduct() {
  const app = boot();
  app.open("A");
  await settle();
  app.draft("25");
  app.apply();
  app.apply();
  assert.deepEqual(app.requests.map(({ id, price }) => [id, price]), [["A", 25]]);
  app.close();
  app.open("B");
  await settle();
  assert.equal(app.byId("item").textContent, "Product B");
  const input = app.draft("88");
  app.apply();
  const bStatus = app.byId("status").textContent;
  assert.match(bStatus, /Preview only/);
  assert.ok(bStatus.includes(money(88, "BRL")), "B's preview is in B's currency");
  assert.equal(app.byId("apply").textContent, "Confirm override");
  assert.equal(app.document.activeElement, input);

  app.requests[0].finish(200);
  await settle();

  assert.equal(app.card("A").dataset.price, "25", "A's card takes A's saved price");
  assert.equal(app.priceText("A"), money(25, "USD"), "A's card keeps A's currency");
  assert.equal(app.card("B").dataset.price, "100", "B's base price is untouched");
  assert.equal(app.priceText("B"), money(100, "BRL"), "B's card keeps B's price and currency");
  assert.equal(app.byId("item").textContent, "Product B");
  assert.equal(app.byId("override-value").value, "88", "B's unsaved draft is kept");
  assert.equal(app.document.activeElement, input, "B keeps focus");
  assert.equal(app.byId("status").textContent, bStatus, "B's confirmation is untouched");
  assert.equal(app.byId("status").dataset.tone, "warn");
  assert.equal(app.byId("apply").textContent, "Confirm override");
  assert.equal(app.byId("apply").disabled, false, "B can still save");
  assert.equal(app.refreshes.length, 0, "no grid swap over B's review");
  assert.equal(app.requests.length, 1, "only A wrote");

  /* B's own save still lands on B and leaves A alone. */
  app.apply();
  assert.deepEqual(app.requests.map(({ id, price }) => [id, price]), [["A", 25], ["B", 88]]);
  app.requests[1].finish(200);
  await settle();
  assert.equal(app.card("B").dataset.price, "88");
  assert.equal(app.priceText("B"), money(88, "BRL"));
  assert.equal(app.card("A").dataset.price, "25");
  assert.equal(app.byId("override-value").value, "");
  assert.equal(app.byId("status").dataset.tone, "success");
  assert.equal(app.refreshes.length, 1, "the owner's save refreshes the catalog once");
}

/* A delayed failure must not overwrite B's validation error or focus. */
async function lateFailureKeepsBValidation() {
  const app = boot();
  app.open("A");
  await settle();
  app.draft("25");
  app.apply();
  app.apply();
  app.close();
  app.open("B");
  await settle();
  const input = app.draft("-5");
  app.apply();
  assert.equal(app.byId("status").textContent, "Enter a valid override price.");
  assert.equal(app.byId("status").dataset.tone, "error");
  assert.equal(app.document.activeElement, input);

  app.requests[0].finish(500);
  await settle();

  assert.equal(app.card("A").dataset.price, "100", "a failed save leaves A's price");
  assert.equal(app.card("B").dataset.price, "100");
  assert.equal(app.priceText("B"), money(100, "BRL"));
  assert.equal(app.byId("override-value").value, "-5");
  assert.equal(app.document.activeElement, input);
  assert.equal(app.byId("status").textContent, "Enter a valid override price.");
  assert.equal(app.byId("status").dataset.tone, "error");
  assert.equal(app.byId("apply").disabled, false);
  assert.equal(app.refreshes.length, 0);
  assert.ok(app.errors.some((line) => line.includes("price override failed")));
}

/* Closing the review while A saves: only the catalog card updates. */
async function closedReviewOnlyUpdatesTheCatalog() {
  const app = boot();
  app.open("A");
  await settle();
  app.draft("25");
  app.apply();
  app.apply();
  app.close();
  const focus = app.document.activeElement;
  app.requests[0].finish(200);
  await settle();
  assert.equal(app.card("A").dataset.price, "25");
  assert.equal(app.priceText("A"), money(25, "USD"));
  assert.equal(app.byId("status").textContent, "");
  assert.ok(!app.byId("status").dataset.tone);
  assert.equal(app.document.activeElement, focus, "closing keeps its focus target");
  assert.equal(app.refreshes.length, 0);
}

/* Reopening A with a newer draft (and another date) keeps that confirmation. */
async function reopenedReviewKeepsNewerDraft() {
  const app = boot();
  app.open("A");
  await settle();
  app.draft("30");
  app.apply();
  app.apply();
  app.close();
  app.open("A");
  await settle();
  assert.equal(app.byId("apply").disabled, true, "A's save still owns Apply");
  app.draft("35");
  app.changeDate("2027-02-01");
  assert.equal(app.byId("apply").disabled, true, "A's save still owns Apply");
  assert.equal(app.byId("status").textContent, "");

  app.requests[0].finish(200);
  await settle();

  assert.equal(app.card("A").dataset.price, "30", "the older save updates the card");
  assert.ok(app.byId("facts").textContent.includes(money(30, "USD")), "the base price refreshes");
  assert.equal(app.byId("override-value").value, "35", "the newer draft is kept");
  assert.equal(app.byId("date").value, "2027-02-01", "the newer date is kept");
  assert.equal(app.byId("status").textContent, "", "the older save does not announce");
  assert.notEqual(app.byId("status").dataset.tone, "success");
  assert.equal(app.byId("apply").textContent, "Apply override");
  assert.equal(app.byId("apply").disabled, false);

  app.apply();
  assert.equal(app.byId("apply").textContent, "Confirm override", "the newer draft confirms itself");
  app.apply();
  assert.deepEqual(app.requests.map(({ id, price }) => [id, price]), [["A", 30], ["A", 35]]);
  app.requests[1].finish(200);
  await settle();
  assert.equal(app.card("A").dataset.price, "35");
  assert.equal(app.byId("override-value").value, "");
  assert.equal(app.byId("status").dataset.tone, "success");
  assert.equal(app.refreshes.length, 1);
}

/* Reload the fixture from a mocked catalog: prices and currency stay correct. */
async function reloadedFixtureFormatsPrices() {
  const app = boot({ A: 25, B: 100 });
  app.open("A");
  await settle();
  assert.ok(app.byId("facts").textContent.includes(money(25, "USD")));
  assert.equal(app.priceText("A"), money(25, "USD"));
  assert.equal(app.priceText("B"), money(100, "BRL"));
  app.close();
  assert.equal(app.document.activeElement, app.document.querySelector('[data-compare-product="A"]'));
}

(async function main() {
  await lateSuccessUnderAnotherProduct();
  await lateFailureKeepsBValidation();
  await closedReviewOnlyUpdatesTheCatalog();
  await reopenedReviewKeepsNewerDraft();
  await reloadedFixtureFormatsPrices();
  console.log("Products delayed price-save regressions passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
