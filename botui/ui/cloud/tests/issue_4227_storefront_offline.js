#!/usr/bin/env node
"use strict";
/* #4227 — storefront API mount, public allow-list and signup directory wiring.
 * Run: node botui/ui/cloud/tests/issue_4227_storefront_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const Storefront = require("../js/storefront-context.js");
const Signup = require("../../login/js/signup-storefront.js");

function makeElement(tag, doc) {
  const el = {
    tagName: String(tag || "div").toUpperCase(),
    ownerDocument: doc,
    id: "",
    className: "",
    attributes: {},
    children: [],
    parentNode: null,
    hidden: false,
    value: "",
    checked: false,
    _text: "",
    _listeners: {},
    get firstChild() { return this.children[0] || null; },
    get textContent() { return this._text; },
    set textContent(value) { this._text = String(value); this.children = []; },
    classList: { toggle(name, on) { this._owner._toggle(name, on); } },
    _toggle(name, on) {
      const parts = (" " + this.className + " ").split(/\s+/).filter(Boolean);
      const next = parts.filter((part) => part !== name);
      if (on) next.push(name);
      this.className = next.join(" ");
    },
    setAttribute(key, value) {
      this.attributes[key] = String(value);
      if (key === "id") { this.id = String(value); this.ownerDocument._ids[this.id] = this; }
      if (key === "value") this.value = String(value);
      if (key === "checked") this.checked = true;
      if (key === "hidden") this.hidden = true;
    },
    getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null; },
    removeAttribute(key) {
      delete this.attributes[key];
      if (key === "hidden") this.hidden = false;
    },
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; },
    removeChild(child) {
      const index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    addEventListener(type, handler) {
      this._listeners[type] = this._listeners[type] || [];
      this._listeners[type].push(handler);
    },
    dispatch(type) {
      let result;
      (this._listeners[type] || []).forEach((handler) => { result = handler({ target: this, preventDefault() {} }); });
      return result;
    }
  };
  el.classList._owner = el;
  return el;
}

function makeDocument() {
  const doc = { _ids: {}, createElement(tag) { return makeElement(tag, doc); }, getElementById(id) { return doc._ids[id] || null; } };
  const ids = ["signup-storefront", "signup-seller", "signup-storefront-offers", "signup-storefront-status"];
  ids.forEach((id) => {
    const el = makeElement(id === "signup-seller" ? "select" : "div", doc);
    el.setAttribute("id", id);
    if (id === "signup-storefront") el.hidden = true;
  });
  return doc;
}

function makeWindow(search) {
  const location = { pathname: "/signup", search: search || "", hash: "" };
  return {
    location,
    history: {
      replaceState(_state, _title, target) {
        const parsed = new URL(target, "https://login.generalbots.org");
        location.pathname = parsed.pathname;
        location.search = parsed.search;
        location.hash = parsed.hash;
      }
    },
    GBStorefrontContext: Storefront
  };
}

function fakeResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    text: () => Promise.resolve(JSON.stringify(body)),
    json: () => Promise.resolve(body)
  });
}

const PROVIDERS = [
  { handle: "alpha", trading_name: "Alpha Host", seller_terms_url: "https://alpha.example/terms", support_channel: "https://alpha.example/support" },
  { handle: "beta", trading_name: "Beta Host", seller_terms_url: "https://beta.example/terms", support_channel: "" }
];
const OFFERS = {
  alpha: [{ provider_handle: "alpha", offer_handle: "standard-monthly", display_name: "Standard", price_cents: 699, currency: "usd", billing_period: "monthly", revision: 3 }],
  beta: [{ provider_handle: "beta", offer_handle: "starter-free", display_name: "Starter", price_cents: 0, currency: "usd", billing_period: "monthly", revision: 1 }]
};

function makeFetch(options) {
  const calls = [];
  const opts = options || {};
  function fetcher(url, init) {
    calls.push({ url, method: (init && init.method) || "GET", body: init && init.body });
    if (url.indexOf("/api/cloud/storefront/providers") === 0) {
      return fakeResponse(200, { providers: PROVIDERS, multi_seller: true, single_provider_handle: null });
    }
    if (url.indexOf("/api/cloud/storefront/offers") === 0) {
      const parsed = new URL(url, "https://login.generalbots.org");
      const provider = parsed.searchParams.get("provider");
      const offer = parsed.searchParams.get("offer");
      if (opts.unavailableOffer && offer === opts.unavailableOffer) {
        return fakeResponse(409, { error: "offer_unavailable", message: "That offer is not available from the selected seller. Choose another offer." });
      }
      const rows = OFFERS[provider] || [];
      const selected = rows.filter((row) => row.offer_handle === offer)[0] || null;
      return fakeResponse(200, { status: "ok", provider: PROVIDERS.filter((p) => p.handle === provider)[0], offers: rows, selected_offer: selected });
    }
    if (url === "/api/cloud/storefront/context" && init && init.method === "POST") {
      const payload = JSON.parse(init.body);
      return fakeResponse(200, {
        status: "ok",
        selection: {
          provider_handle: payload.provider,
          offer_handle: payload.offer || null,
          offer_revision: 3,
          locale: payload.locale || "en",
          currency: "USD",
          term: "monthly",
          price_basis: "USD/monthly",
          approved_destination: "/signup?provider=" + payload.provider,
          requires_review: false
        },
        transition: { requires_review: false },
        single_provider: false
      });
    }
    return fakeResponse(404, { error: "not_found" });
  }
  fetcher.calls = calls;
  return fetcher;
}

function tick() {
  return new Promise((resolve) => setImmediate(resolve));
}

async function main() {
  // Pure helpers.
  assert.strictEqual(Signup.formatPrice({ price_cents: 399, currency: "usd", billing_period: "monthly" }), "USD 3.99/monthly");
  assert.strictEqual(Signup.formatPrice({ price_cents: 399, currency: "jpy", billing_period: "monthly" }), "JPY 399/monthly");
  assert.strictEqual(Signup.formatPrice({ price_cents: 399, currency: "KWD", billing_period: "monthly" }), "KWD 0.399/monthly");
  assert.strictEqual(Signup.buildOffersUrl("Alpha-Host", "standard-monthly", "pt-BR"),
    "/api/cloud/storefront/offers?provider=alpha-host&locale=pt-br&offer=standard-monthly");
  const query = Signup.selectionQuery("?template=sales/crm.gbai&provider=old&offer=old&locale=en", {
    provider: "alpha", offer: "standard-monthly", locale: "en"
  });
  assert.ok(query.indexOf("template=sales%2Fcrm.gbai") !== -1, "unrelated public query survives");
  assert.ok(query.indexOf("provider=alpha") !== -1);
  assert.ok(query.indexOf("offer=standard-monthly") !== -1);
  assert.ok(query.indexOf("old") === -1);
  assert.strictEqual(Signup.publicOfferToChoice({ handle: "alpha", trading_name: "Alpha" }, {
    provider_handle: "beta", offer_handle: "standard-monthly"
  }), null, "a response for another seller is rejected");

  // Source wiring: handlers mounted, public/RBAC/CSRF allow-lists, UI includes.
  const apiMod = read("botserver/crates/botcloud/src/api/mod.rs");
  const publicRoutes = read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs");
  const rbacRoutes = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
  const csrfConfig = read("botserver/src/main_module/server/run_axum_server_csrf_config.rs");
  const signupHtml = read("botui/ui/login/signup.html");
  const signupReview = read("botui/ui/login/js/signup-review.js");
  const cloudAuth = read("botui/ui/login/js/cloud-auth.js");
  const signupApi = read("botserver/crates/botcloud/src/api/signup.rs");
  const allocation = read("botserver/crates/botcloud/src/resume/allocation.rs");
  const storefrontContext = read("botserver/crates/botcloud/src/storefront_context.rs");
  assert.ok(storefrontContext.indexOf("pub fn revalidate_stored_selection") !== -1, "stored selection can be revalidated at allocation");
  assert.ok(signupApi.indexOf("selection_from_headers_for_signup") !== -1, "signup validates the browser-bound seller and offer selection");
  assert.ok(signupApi.indexOf("storefront_selection_id") !== -1, "signup attempt stores the validated selection id");
  assert.ok(allocation.indexOf("revalidate_stored_selection") !== -1, "deferred allocation rechecks the selection before creating the customer relationship");
  assert.ok(allocation.indexOf("consume_selection") !== -1, "deferred allocation consumes the selection once");
  for (const route of [
    "/api/cloud/storefront/providers",
    "/api/cloud/storefront/offers",
    "/api/cloud/storefront/resolve",
    "/api/cloud/storefront/context",
    "/api/cloud/storefront/context/clear",
    "/api/cloud/storefront/handoff"
  ]) {
    assert.ok(apiMod.indexOf(route) !== -1, "api router mounts " + route);
    assert.ok(publicRoutes.indexOf(route) !== -1, "public route list covers " + route);
    assert.ok(rbacRoutes.indexOf(route) !== -1, "RBAC route catalogue covers " + route);
  }
  assert.ok(csrfConfig.indexOf("/api/cloud/storefront/context") !== -1);
  assert.ok(signupHtml.indexOf("/cloud/js/storefront-context.js") !== -1);
  assert.ok(signupHtml.indexOf("/js/signup-storefront.js") !== -1);
  assert.ok(signupHtml.indexOf("id=\"signup-storefront\"") !== -1);
  assert.ok(signupHtml.indexOf("id=\"signup-seller\"") !== -1);
  assert.ok(signupReview.indexOf("!selectedByQuery && !queryProvider") !== -1, "storefront offer links are not legacy-unavailable");
  assert.ok(signupReview.indexOf("applyStorefrontSeller") !== -1);
  assert.ok(cloudAuth.indexOf("window.GB_SIGNUP_SELECTION") !== -1);
  const providerSettings = read("botserver/crates/botcloud/src/provider_workspace/settings.rs");
  assert.ok(providerSettings.indexOf("build_share_link(") !== -1, "provider onboarding builds the canonical /signup share link");
  for (const page of ["dashboard.html", "plans.html", "offers.html", "store.html", "checkout.html"]) {
    assert.ok(read("botui/ui/cloud/" + page).indexOf("/cloud/js/storefront-context.js") !== -1, page + " loads storefront controller");
  }

  // Partner link: seller + offer resolve, selection cookie request is issued.
  const doc = makeDocument();
  const win = makeWindow("?provider=alpha&offer=standard-monthly&locale=en");
  const fetchPartner = makeFetch();
  await Signup.initSignupStorefront(doc, win, { fetch: fetchPartner });
  await tick(); await tick();
  assert.strictEqual(doc.getElementById("signup-storefront").hidden, false, "directory becomes visible");
  assert.strictEqual(doc.getElementById("signup-seller").value, "alpha");
  assert.strictEqual(doc.getElementById("signup-storefront-status").textContent,
    "Hosted by Alpha Host · Standard · USD 6.99/monthly");
  assert.ok(win.GB_SIGNUP_SELECTION, "selection is available to signup submit");
  assert.strictEqual(win.GB_SIGNUP_SELECTION.provider, "alpha");
  assert.strictEqual(win.GB_SIGNUP_SELECTION.offer, "standard-monthly");
  assert.strictEqual(win.GB_SIGNUP_SELECTION.amountMinor, 699);
  assert.ok(win.location.search.indexOf("provider=alpha") !== -1);
  assert.ok(win.location.search.indexOf("offer=standard-monthly") !== -1);
  assert.ok(fetchPartner.calls.some((call) => call.method === "POST" && call.url === "/api/cloud/storefront/context"),
    "browser-bound context selection is posted");
  for (const [destination, expected] of [
    ["/cloud/plans?plan=standard&token=private", "/cloud/plans?plan=standard"],
    ["//outside.example/store", undefined],
    ["/store/../admin", undefined]
  ]) {
    const target = makeWindow("?provider=alpha&offer=standard-monthly&return_to=" + encodeURIComponent(destination));
    const request = makeFetch();
    await Signup.initSignupStorefront(makeDocument(), target, { fetch: request });
    await tick();
    const post = request.calls.find((call) => call.url === "/api/cloud/storefront/context");
    assert.strictEqual(JSON.parse(post.body).return_to, expected);
  }
  const offerInputs = doc.getElementById("signup-storefront-offers").children[0].children.filter((el) => el.tagName === "INPUT");
  assert.strictEqual(offerInputs.length, 1);
  assert.strictEqual(offerInputs[0].checked, true);

  // Neutral multi-seller: no silent seller choice; changing seller loads its offers.
  const neutralDoc = makeDocument();
  const neutralWin = makeWindow("");
  const fetchNeutral = makeFetch();
  await Signup.initSignupStorefront(neutralDoc, neutralWin, { fetch: fetchNeutral });
  const seller = neutralDoc.getElementById("signup-seller");
  assert.strictEqual(seller.value, "", "neutral signup does not pick a seller");
  assert.strictEqual(neutralDoc.getElementById("signup-storefront-status").textContent,
    "Choose a host to see published offers.");
  assert.ok(!fetchNeutral.calls.some((call) => call.url.indexOf("/offers") !== -1), "no offers fetched before a seller is chosen");
  seller.value = "beta";
  seller.dispatch("change");
  await tick(); await tick();
  assert.ok(fetchNeutral.calls.some((call) => call.url.indexOf("provider=beta") !== -1));
  const betaLabel = neutralDoc.getElementById("signup-storefront-offers").children[0];
  const betaInput = betaLabel.children[0];
  betaInput.checked = true;
  betaInput.dispatch("change");
  await tick(); await tick();
  assert.strictEqual(neutralWin.GB_SIGNUP_SELECTION.provider, "beta");
  assert.strictEqual(neutralWin.GB_SIGNUP_SELECTION.offer, "starter-free");

  // Obsolete partner offer: typed error, never falls back to another seller.
  const staleDoc = makeDocument();
  const staleWin = makeWindow("?provider=alpha&offer=retired-offer");
  const fetchStale = makeFetch({ unavailableOffer: "retired-offer" });
  await Signup.initSignupStorefront(staleDoc, staleWin, { fetch: fetchStale });
  assert.strictEqual(staleWin.GB_SIGNUP_SELECTION, null, "unavailable offer cannot be submitted");
  assert.ok(staleDoc.getElementById("signup-storefront-status").className.indexOf("is-error") !== -1);
  assert.ok(fetchStale.calls.every((call) => call.url.indexOf("provider=beta") === -1), "no silent seller switch");
  const staleOffers = staleDoc.getElementById("signup-storefront-offers").children[0].children.filter((el) => el.tagName === "INPUT");
  assert.strictEqual(staleOffers.length, 1, "the chosen seller's remaining offers stay selectable");
  assert.ok(staleOffers[0].value === "standard-monthly", "a retired pinned offer falls back to the same seller's current offers");
  staleOffers[0].checked = true;
  staleOffers[0].dispatch("change");
  await tick(); await tick();
  assert.strictEqual(staleWin.GB_SIGNUP_SELECTION.provider, "alpha");
  assert.strictEqual(staleWin.GB_SIGNUP_SELECTION.offer, "standard-monthly");

  // Unknown partner seller: never silently chooses another public seller.
  const missingDoc = makeDocument();
  const missingWin = makeWindow("?provider=ghost");
  const fetchMissing = makeFetch();
  await Signup.initSignupStorefront(missingDoc, missingWin, { fetch: fetchMissing });
  assert.strictEqual(missingWin.GB_SIGNUP_SELECTION, null);
  assert.strictEqual(missingDoc.getElementById("signup-seller").value, "");
  assert.ok(missingDoc.getElementById("signup-storefront-status").className.indexOf("is-error") !== -1);
  assert.ok(!fetchMissing.calls.some((call) => call.url.indexOf("/offers") !== -1));

  // One published offer revision model across public offers, storefront,
  // quote resolution and provider workspace.
  const storefrontRust = read("botserver/crates/botcloud/src/storefront_context.rs");
  const offersDb = read("botserver/crates/botproducts/src/cloud_offers_db.rs");
  const providerProducts = read("botserver/crates/botcloud/src/provider_workspace/products.rs");
  assert.ok(!storefrontRust.includes("FROM saas_provider_offers"),
    "storefront reads the shared Products published revisions instead of the legacy provider offer table");
  assert.ok(storefrontRust.includes("published_catalog_offers"),
    "storefront loads published Products revisions with offer identity");
  assert.ok(offersDb.includes("published_catalog_offers") && offersDb.includes("published_offers_for_seller"),
    "Products persistence exposes the shared published revision readers");
  assert.ok(providerProducts.includes("published_offers_for_seller"),
    "provider workspace reads the same published Products revision model");

  console.log("issue_4227_storefront_offline: all checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
