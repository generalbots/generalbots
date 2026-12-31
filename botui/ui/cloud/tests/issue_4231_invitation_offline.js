"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const home = require("../js/cloud-home-first-bot.js");
const quote = require("../js/cloud-quote.js");
const { offerForHome, dismissalKey, enhance } = require("../js/cloud-home-offer.js");
const offer = { seller_branch_id: "seller", offer_code: "shared", revision: 3,
  unit_amount_minor: 399, currency: "USD", interval: "monthly" };
const data = { projection: "products_published_revisions", offers: [offer] };

test("Home compares without a checkout link, hardcoded price or trial promise", () => {
  const html = home.renderHome({ plan: "free", bots: [{ id: "a", name: "A" }] });
  assert.match(html, /Compare Standard/);
  assert.match(html, /Stay on Free/);
  assert.doesNotMatch(html, /checkout|14-day|3\.99/);
});

test("only a single published Standard revision can provide a monthly price", () => {
  assert.equal(offerForHome(quote, data), offer);
  assert.equal(offerForHome(quote, { offers: [offer] }), null);
  for (const change of [{ revision: 0 }, { currency: "" }, { interval: "yearly" },
    { unit_amount_minor: -1 }, { seller_branch_id: "" }]) {
    assert.equal(offerForHome(quote, { ...data, offers: [{ ...offer, ...change }] }), null);
  }
  assert.equal(offerForHome(quote, { ...data, offers: [offer, { ...offer, seller_branch_id: "x" }] }), null);
});

test("dismissal stays scoped to account, organization, seller and revision", () => {
  const key = dismissalKey("a", "o", offer);
  assert.equal(dismissalKey(null, "o", offer), null);
  assert.notEqual(key, dismissalKey("b", "o", offer));
  assert.notEqual(key, dismissalKey("a", "other", offer));
  assert.notEqual(key, dismissalKey("a", "o", { ...offer, revision: 4 }));
  assert.notEqual(key, dismissalKey("a", "o", { ...offer, seller_branch_id: "other" }));
});

test("Stay before price resolution restores focus and remembers only that offer", async () => {
  let click, focused = false, removed = false;
  const saved = new Map();
  global.GBCloudQuote = quote;
  global.localStorage = { setItem: (key, value) => saved.set(key, value) };
  try {
    const node = {
      querySelector: () => ({ addEventListener: (_, fn) => { click = fn; } }),
      parentNode: { querySelector: () => ({ focus: () => { focused = true; } }) },
      remove: () => { removed = true; }
    };
    enhance(node, "o", async url => url.endsWith("/me") ? { user_id: "a" } : data);
    click();
    await new Promise(setImmediate);
    assert.ok(removed && focused);
    assert.equal(saved.get(dismissalKey("a", "o", offer)), "1");
  } finally {
    delete global.GBCloudQuote;
    delete global.localStorage;
  }
});
