#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const html = fs.readFileSync(path.join(ROOT, "botui/ui/cloud/offers.html"), "utf8");
const script = html.match(/<script>\s*([\s\S]*?)<\/script>/g).filter(s => s.includes("cloud-offers-load-error"));
assert.strictEqual(script.length, 1, "page has one offers controller script");
const code = script[0].replace(/^<script>\s*/, "").replace(/<\/script>$/, "");
const Quote = require("../js/cloud-quote.js");
const settle = () => new Promise(resolve => setImmediate(resolve));

async function load({ response, quote = Quote, fetchError = false }) {
  const listeners = {};
  const grid = {
    innerHTML: "", contains: () => true,
    addEventListener(name, callback) { listeners[name] = callback; }
  };
  const window = { GBCloudQuote: quote, location: { href: "" } };
  const context = {
    window, document: { getElementById: id => id === "offers-grid" ? grid : null },
    gbT: (_key, fallback) => fallback,
    fetch: async () => {
      if (fetchError) throw new Error("offline");
      return { ok: true, headers: { get: () => "application/json" }, json: async () => response };
    }
  };
  vm.runInNewContext(code, context);
  await settle();
  return { grid, window, listeners };
}

(async () => {
  const money = require("../js/cloud-quote.js").formatMoney;
  assert.match(money(399, "JPY"), /399/);
  assert.match(money(399, "KWD"), /0[.,]399/);
  assert.match(money(399, "USD"), /3[.,]99/);
  assert.equal(money(null, "USD"), "—");
  assert.equal(money(199, "XYZ"), "—");
  const duplicateOffers = [
    { offer_code: "standard", sku: "shared", seller_branch_id: "seller-a", revision: 3,
      unit_amount_minor: 399, currency: "USD", interval: "monthly", public_name: "Seller A" },
    { offer_code: "standard", sku: "shared", seller_branch_id: "seller-b", revision: 8,
      unit_amount_minor: 699, currency: "USD", interval: "monthly", public_name: "Seller B" }
  ];
  const tied = duplicateOffers.map(offer => ({ ...offer, revision: 1 }));
  assert.strictEqual(Quote.findPublishedOffer(tied, "standard", 1), null);
  assert.strictEqual(Quote.findPublishedOffer(tied, "standard", 1, "seller-b"), tied[1]);
  assert.strictEqual(Quote.findPublishedOffer(tied, "standard", 1, "seller-c"), null);
  assert.strictEqual(Quote.findPublishedOffer(tied, "standard", 2, "seller-a"), null);
  const page = await load({ response: { projection: "products_published_revisions", offers: duplicateOffers } });
  assert(page.grid.innerHTML.includes("Seller A") && page.grid.innerHTML.includes("Seller B"), "both seller revisions render");
  assert(!page.grid.innerHTML.includes("onclick="), "buttons have no inline handlers");
  assert(html.includes('id="offers-grid" aria-live="polite"'));
  assert(html.includes("minmax(min(100%, 300px), 1fr)"), "cards fit narrow zoomed containers");
  duplicateOffers.forEach((_, index) => {
    assert(page.grid.innerHTML.includes(`aria-describedby="offer-name-${index} offer-price-${index}"`));
    assert(page.grid.innerHTML.includes(`id="offer-name-${index}"`));
    assert(page.grid.innerHTML.includes(`id="offer-price-${index}"`));
  });
  const target = { getAttribute: name => name === "data-offer-index" ? "1" : null };
  page.listeners.click({ target: { closest: () => target } });
  assert.strictEqual(page.window.location.href, Quote.quoteCheckoutUrl(duplicateOffers[1]),
    "selected duplicate SKU routes with the exact seller and revision");
  assert(page.window.location.href.includes("seller=seller-b") && page.window.location.href.includes("revision=8"));

  const empty = await load({ response: { projection: "products_published_revisions", offers: [] } });
  assert(empty.grid.innerHTML.includes("No published offers are available right now."), "empty state is distinct");
  const failed = await load({ fetchError: true });
  assert(failed.grid.innerHTML.includes("Offers could not be loaded"), "request failure is distinct from empty");
  const noHelper = await load({ response: { projection: "products_published_revisions", offers: duplicateOffers }, quote: null });
  assert(noHelper.grid.innerHTML.includes("Offers could not be loaded"), "missing quote helper fails closed");
  assert(!noHelper.grid.innerHTML.includes("$3.99") && !noHelper.grid.innerHTML.includes("$6.99"), "no synthetic price renders without quote helper");

  for (const locale of ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"]) {
    const catalog = fs.readFileSync(path.join(ROOT, `botlib/locales/${locale}/cloud.ftl`), "utf8");
    for (const key of ["cloud-offers-empty", "cloud-offers-load-error", "cloud-offers-subscribe"]) {
      assert(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} has ${key}`);
    }
  }
  const cloudUi = fs.readFileSync(path.join(ROOT, "botserver/crates/botcloud/src/cloud_ui.rs"), "utf8");
  assert.ok(cloudUi.includes("format_minor(offer.price_cents"), "signup offer fragment formats minor units by currency");
  assert.ok(!/offer\.price_cents as f64 \/ 100\.0/.test(cloudUi), "signup offers do not assume two decimal places");
  console.log("issue_4226_offers: all checks passed");
})().catch(error => { console.error(error); process.exitCode = 1; });
