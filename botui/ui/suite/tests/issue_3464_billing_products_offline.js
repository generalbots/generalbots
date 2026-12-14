#!/usr/bin/env node
"use strict";
/*
 * #3464 — offline runtime checks for the Billing and Products suite apps.
 * Billing: the invoice view, a failed invoice/payments service with a retry
 * that renders no partial or duplicate invoice, the payment history, its
 * filter and the empty state. Products: the catalog card drives the price
 * review, two lists render effective prices and overlap, category+status
 * filters build the catalog URL, search is wired to the HTMX endpoint, and a
 * failed price-list load keeps the base price usable, shows an inline error
 * with a Retry control and re-fetches the lists without duplicating requests.
 * Runs in botui/tests/lib/mini_dom.js. No server, no network.
 * Run: node botui/ui/suite/tests/issue_3464_billing_products_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");
const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.log("FAIL: " + label);
}
function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function run(context, source, filename) {
  vm.runInContext(source, context, { filename });
}
function response(status, body) {
  return { ok: status >= 200 && status < 300, status, json: async () => body };
}
function settle(rounds = 4) {
  let chain = Promise.resolve();
  for (let i = 0; i < rounds; i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}
function boot(document, extras) {
  const sandbox = Object.assign({
    window: null, document, console, Date, JSON, Intl, Math, Number, Object, Array,
    String, RegExp, Promise, URLSearchParams, setTimeout: () => 0, clearTimeout: () => {},
  }, extras || {});
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}
/* mini_dom is intentionally narrow: the three DOM methods the shipped modules
   use (append, replaceChildren, outerHTML) are provided here. */
if (!MiniNode.prototype.append) {
  MiniNode.prototype.append = function append(...nodes) {
    nodes.forEach((node) => {
      this.appendChild(typeof node === "string" ? this.ownerDocument.createTextNode(node) : node);
    });
  };
}
if (!MiniNode.prototype.replaceChildren) {
  MiniNode.prototype.replaceChildren = function replaceChildren(...nodes) {
    this.children.forEach((child) => { child.parentNode = null; });
    this.children = [];
    this._text = null;
    this._innerHTML = null;
    this.append(...nodes);
  };
}
if (!Object.getOwnPropertyDescriptor(MiniNode.prototype, "outerHTML")) {
  Object.defineProperty(MiniNode.prototype, "outerHTML", {
    get() { return this.innerHTML; },
    set(html) {
      const parent = this.parentNode;
      if (!parent) return;
      const holder = this.ownerDocument.createElement("template");
      holder.innerHTML = String(html);
      const index = parent.children.indexOf(this);
      if (index === -1) return;
      const nodes = holder.children.slice();
      nodes.forEach((node) => { node.parentNode = parent; });
      parent.children.splice(index, 1, ...nodes);
      this.parentNode = null;
      parent._text = null;
    },
  });
}

/* ── Billing ─────────────────────────────────────────────────────────────── */
const INVOICES = {
  "inv-1": { id: "inv-1", invoice_number: "INV-001", customer_name: "Acme Corp", status: "sent",
    total: "100.00", amount_paid: "30.00", amount_due: "70.00", currency: "USD", updated_at: "2026-12-14T10:00:00Z" },
  "inv-2": { id: "inv-2", invoice_number: "INV-002", customer_name: "Beta Ltd", status: "overdue",
    total: "40.00", amount_paid: "5.00", amount_due: "35.00", currency: "USD", updated_at: "2026-12-13T09:00:00Z" },
  "inv-3": { id: "inv-3", invoice_number: "INV-003", customer_name: "Empty Co", status: "paid",
    total: "0.00", amount_paid: "0.00", amount_due: "0.00", currency: "USD", updated_at: "2026-12-12T08:00:00Z" },
};
const PAYMENTS = [
  { id: "pay-1", invoice_id: "inv-1", payment_number: "P-100", amount: "10.00", currency: "USD", payment_method: "bank", status: "completed", paid_at: "2026-12-01T10:00:00Z" },
  { id: "pay-2", invoice_id: "inv-1", payment_number: "P-101", amount: "20.00", currency: "USD", payment_method: "card", status: "pending", paid_at: "2026-12-02T11:00:00Z" },
  { id: "pay-3", invoice_id: "inv-2", payment_number: "P-999", amount: "5.00", currency: "USD", payment_method: "cash", status: "completed", paid_at: "2026-12-03T12:00:00Z" },
];
const INVOICE_ROWS = [
  '<tr class="invoice-row" data-id="inv-1"><td>INV-001</td><td>Acme Corp</td><td><button type="button" class="btn-sm invoice-review">Review balance</button></td></tr>',
  '<tr class="invoice-row" data-id="inv-2"><td>INV-002</td><td>Beta Ltd</td><td><button type="button" class="btn-sm invoice-review">Review balance</button></td></tr>',
  '<tr class="invoice-row" data-id="inv-3"><td>INV-003</td><td>Empty Co</td><td><button type="button" class="btn-sm invoice-review">Review balance</button></td></tr>',
].join("");
function billingFetch(calls, state) {
  return async function fetchBilling(url, options) {
    const target = String(url);
    const method = (options && options.method) || "GET";
    calls.push({ url: target, method });
    if (target.startsWith("/api/billing/invoices/")) {
      const id = decodeURIComponent(target.slice("/api/billing/invoices/".length));
      if (state.invoiceFailures[id]) {
        state.invoiceFailures[id] -= 1;
        return response(503, { error: "invoice service down" });
      }
      return response(200, state.invoices[id] || { error: "missing" });
    }
    if (target === "/api/billing/payments?limit=200") {
      if (state.paymentsFailures > 0) {
        state.paymentsFailures -= 1;
        return response(500, { error: "payments service down" });
      }
      return response(200, state.payments);
    }
    if (target === "/api/billing/payments" && method === "POST") {
      state.posts += 1;
      return response(500, { error: "write not expected" });
    }
    return response(404, { error: "unexpected " + target });
  };
}
function bootBilling() {
  const document = createDocument();
  document.body.innerHTML = '<div class="billing-container"><div id="billingSummarySlot"></div><div id="billingInvoicesSlot"></div></div>';
  const sandbox = boot(document, { console: { log: console.log, warn() {}, error() {} } });
  run(sandbox, read("billing/billing-templates.js"), "billing-templates.js");
  document.getElementById("invoices-table-body").innerHTML = INVOICE_ROWS;
  run(sandbox, read("billing/billing-balance.js"), "billing-balance.js");
  return { document, sandbox };
}
async function billingSuite() {
  const { document, sandbox } = bootBilling();
  const calls = [];
  const state = { invoices: INVOICES, payments: PAYMENTS, invoiceFailures: { "inv-1": 1 }, paymentsFailures: 0, posts: 0 };
  sandbox.fetch = billingFetch(calls, state);
  const panel = document.getElementById("billing-balance-panel");
  check(!!panel && panel.hidden === true, "billing: the balance panel is created hidden in the invoices view");
  check(!!document.getElementById("billing-invoices-view"), "billing: billing-templates.js materialises the invoices view");
  const tableBody = document.getElementById("invoices-table-body");
  check(!!tableBody && tableBody.getAttribute("hx-get") === "/api/ui/billing/invoices" && tableBody.getAttribute("hx-trigger") === "load",
    "billing: the invoice list is loaded from /api/ui/billing/invoices on load");
  check(document.querySelectorAll("tr.invoice-row").length === 3, "billing: the invoice table holds the shipped rows");
  const row = (id) => document.querySelector('tr[data-id="' + id + '"]');
  const review = (id) => row(id).querySelector(".invoice-review");
  const status = document.getElementById("billing-balance-status");
  const facts = document.getElementById("billing-balance-facts");
  const history = document.getElementById("billing-balance-payments");
  /* Failed service first: nothing partial may be rendered. */
  review("inv-1").click();
  await settle();
  check(status.textContent === "The balance could not be loaded. Try again." && status.dataset.tone === "error",
    "billing: a failed invoice service reports the retryable error");
  check(panel.hidden === true && facts.children.length === 0, "billing: a failed invoice load renders no partial invoice");
  check(calls.filter((call) => call.url === "/api/billing/invoices/inv-1").length === 1,
    "billing: one invoice request per attempt (no retry storm)");
  check(calls.filter((call) => call.method === "POST").length === 0, "billing: loading never writes");
  /* Retry after the service recovers. */
  review("inv-1").click();
  await settle();
  check(panel.hidden === false, "billing: retrying opens the balance review");
  check(facts.children.length === 7, "billing: the invoice facts render once (number, customer, status, total, applied, balance, currency)");
  const factsText = facts.textContent;
  check(factsText.includes("INV-001") && factsText.includes("Acme Corp") && factsText.includes("sent") &&
    factsText.includes("100.00") && factsText.includes("30.00") && factsText.includes("70.00") && factsText.includes("USD"),
    "billing: the facts show the invoice amounts and currency");
  check(history.children.length === 2, "billing: only payments for this invoice are listed");
  check(history.textContent.includes("P-100") && history.textContent.includes("P-101") && !history.textContent.includes("P-999"),
    "billing: a payment from another invoice is excluded");
  check(status.textContent === "" && !status.dataset.tone, "billing: a successful retry clears the error");
  check(document.querySelectorAll("tr.invoice-row").length === 3, "billing: the retry does not duplicate invoice rows");
  /* Reopening refreshes in place instead of appending a second invoice. */
  review("inv-1").click();
  await settle();
  check(facts.children.length === 7 && history.children.length === 2 && document.querySelectorAll("tr.invoice-row").length === 3,
    "billing: reopening refreshes facts and payments without duplicating them");
  /* Payment filter and its empty state. */
  const filter = document.getElementById("billing-payment-filter");
  filter.value = "completed";
  filter.dispatchEvent({ type: "change", target: filter });
  check(history.children.length === 1 && history.textContent.includes("P-100") && !history.textContent.includes("P-101"),
    "billing: the payment filter narrows to completed payments");
  filter.value = "failed";
  filter.dispatchEvent({ type: "change", target: filter });
  check(history.children.length === 1 && history.children[0].className === "billing-balance-empty" &&
    history.textContent === "No payments match this invoice yet.", "billing: an empty filter result renders the empty state");
  filter.value = "all";
  filter.dispatchEvent({ type: "change", target: filter });
  check(history.children.length === 2, "billing: clearing the filter restores every payment");
  /* An invoice with no payments at all. */
  review("inv-3").click();
  await settle();
  check(panel.hidden === false && document.getElementById("billing-payment-filter").value === "all" &&
    history.children.length === 1 && history.textContent === "No payments match this invoice yet.",
    "billing: an invoice without payments renders the empty state");
  check(facts.textContent.includes("INV-003"), "billing: the empty invoice's facts are shown");
  /* Failed payments service: no partial invoice, then retry. */
  state.paymentsFailures = 1;
  review("inv-2").click();
  await settle();
  check(status.textContent === "The balance could not be loaded. Try again." && status.dataset.tone === "error",
    "billing: a failed payments service reports the same retryable error");
  check(!facts.textContent.includes("INV-002"), "billing: a failed payments request leaves no partial invoice behind");
  review("inv-2").click();
  await settle();
  check(facts.textContent.includes("INV-002") && history.textContent.includes("P-999"),
    "billing: retrying after the payments service recovers loads the invoice");
  check(document.querySelectorAll("tr.invoice-row").length === 3 && state.posts === 0 &&
    calls.filter((call) => call.method === "POST").length === 0,
    "billing: retries never duplicate invoices and never write");
  /* #3464 asked to "load plans", but billing ships invoices, payments, quotes,
     inventory, GL and procurement — assert the shipped invoices/payments path. */
  const billingSources = ["billing/billing.html", "billing/billing-templates.js", "billing/billing-balance.js"].map(read).join("\n");
  check(/\/api\/ui\/billing\/invoices/.test(billingSources) &&
    /\/api\/billing\/payments/.test(billingSources) &&
    !/\/api\/(ui\/)?billing\/plans/.test(billingSources),
    "billing: the primary invoices/payments interaction is wired and no plans view ships");
}

/* ── Products ────────────────────────────────────────────────────────────── */
const PRODUCT_CARD = [
  '<div class="product-card" data-id="p-1" data-name="Cloud Plan" data-sku="cloud-plan" data-price="25.00"',
  ' data-currency="USD" data-unit="month" data-category="Subscription">',
  '<div class="product-header"><span class="product-name">Cloud Plan</span><span class="product-sku">cloud-plan</span></div>',
  '<div class="product-body"><p class="product-desc">Managed cloud</p><div class="product-meta">',
  '<span class="product-category">Subscription</span><span class="product-price">$25.00</span>',
  '<span class="product-stock">Stock: Unlimited</span><span class="status-active">Active</span></div></div>',
  '<div class="product-actions"><button class="btn-sm btn-compare" type="button" data-compare-product="p-1">Compare prices</button></div>',
  '</div>',
].join("");
const PRODUCTS_ASIDE = [
  '<aside id="products-compare" hidden><p id="products-compare-item"></p>',
  '<div id="products-compare-facts"></div>',
  '<div id="products-compare-list-error" hidden><p id="products-compare-list-error-text" role="status" aria-live="polite">',
  'Price lists could not be loaded. The base price still works — retry to load the lists.</p>',
  '<button type="button" id="products-compare-retry" data-retry-price-lists="1">Retry</button></div>',
  '<input type="date" id="products-compare-date">',
  '<select id="products-compare-list-a"></select><select id="products-compare-list-b"></select>',
  '<div id="products-compare-result"></div><input type="number" id="products-compare-override-value">',
  '<button type="button" id="products-compare-apply">Apply override</button><p id="products-compare-preview"></p>',
  '<button type="button" id="products-compare-close">x</button><button type="button" id="products-compare-chat">Ask in Chat</button>',
  '<div id="products-chat-host" hidden></div><p id="products-compare-status"></p></aside>',
].join("");
const PRICE_LISTS = [
  { id: "l1", name: "Launch", currency: "USD", discount_percent: 10, valid_from: "2020-01-01", valid_until: "2099-12-31" },
  { id: "l2", name: "Standard", currency: "USD", discount_percent: 0, valid_from: "2020-01-01", valid_until: null },
];
function productsFetch(calls, state) {
  return async function fetchProducts(url, options) {
    const target = String(url);
    const method = (options && options.method) || "GET";
    calls.push({ url: target, method });
    if (target === "/api/products/price-lists") {
      if (state.listFailures > 0) {
        state.listFailures -= 1;
        return response(503, { error: "lists down" });
      }
      return response(200, state.lists);
    }
    if (target.startsWith("/api/products/items/") && method === "PUT") {
      state.puts += 1;
      if (state.putFailures > 0) {
        state.putFailures -= 1;
        return response(500, { error: "product service down" });
      }
      state.saved = JSON.parse(options.body).price;
      return response(200, { price: state.saved });
    }
    return response(404, { error: "unexpected " + target });
  };
}
function bootProducts(fetchHandler) {
  const document = createDocument();
  document.body.innerHTML = '<div id="products-grid">' + PRODUCT_CARD + '</div>' + PRODUCTS_ASIDE;
  const warnings = [];
  const sandbox = boot(document, {
    fetch: fetchHandler,
    console: { log: console.log, warn(...args) { warnings.push(args.map(String).join(" ")); }, error() {} },
  });
  run(sandbox, read("products/products-compare.js"), "products-compare.js");
  return { document, warnings };
}
async function productsCatalogSuite() {
  const calls = [];
  const state = { lists: PRICE_LISTS, listFailures: 0, putFailures: 1, puts: 0, saved: null };
  const { document } = bootProducts(productsFetch(calls, state));
  document.querySelector('[data-compare-product="p-1"]').click();
  await settle();
  check(document.getElementById("products-compare").hidden === false, "products: Compare prices opens the price review");
  check(document.getElementById("products-compare-item").textContent === "Cloud Plan",
    "products: the review names the catalog product");
  const facts = document.getElementById("products-compare-facts");
  const factsText = facts.textContent;
  check(facts.children.length === 5 && factsText.includes("cloud-plan") && factsText.includes("Subscription") &&
    factsText.includes("25.00") && factsText.includes("USD") && factsText.includes("month"),
    "products: the catalog card supplies SKU, category, base price, currency and unit");
  check(/^\d{4}-\d{2}-\d{2}$/.test(document.getElementById("products-compare-date").value),
    "products: the review starts on today's price date");
  const listA = document.getElementById("products-compare-list-a");
  const listB = document.getElementById("products-compare-list-b");
  check(listA.children.length === 3 && listB.children.length === 3 && listA.value === "l1" && listB.value === "l2",
    "products: both selects offer the base price plus the loaded price lists");
  const result = document.getElementById("products-compare-result");
  check(result.querySelectorAll(".products-compare-result-row").length === 2, "products: both price lists render an effective-price row");
  check(result.textContent.includes("22.50") && result.textContent.includes("25.00") && result.textContent.includes("2.50"),
    "products: the 10% list and the difference are calculated");
  check(result.textContent.includes("These lists overlap"), "products: overlapping validity is called out");
  check(calls.filter((call) => call.url === "/api/products/price-lists").length === 1,
    "products: the price lists load once per review");
  /* Preview-only first click, then a failed save, then a real retry. */
  const input = document.getElementById("products-compare-override-value");
  const apply = document.getElementById("products-compare-apply");
  const preview = document.getElementById("products-compare-preview");
  const status = document.getElementById("products-compare-status");
  const card = document.querySelector('.product-card[data-id="p-1"]');
  input.value = "30";
  input.dispatchEvent({ type: "input", target: input });
  check(preview.textContent.includes("25.00") && preview.textContent.includes("30.00") && preview.textContent.includes("5.00"),
    "products: the override preview shows base, next and difference");
  apply.click();
  await settle();
  check(state.puts === 0 && apply.textContent === "Confirm override" && status.dataset.tone === "warn" &&
    status.textContent.includes("Preview only"), "products: the first Apply only previews the override");
  apply.click();
  await settle();
  check(state.puts === 1 && status.dataset.tone === "error" &&
    status.textContent === "The override was not saved. Your edits are still here.",
    "products: a failed save reports that the edits are kept");
  check(input.value === "30" && card.getAttribute("data-price") === "25.00" && apply.disabled === false,
    "products: a failed save keeps the typed price, the catalog price and an enabled retry");
  apply.click();
  await settle();
  check(state.puts === 2 && state.saved === 30, "products: retrying after the service recovers saves once more");
  check(card.getAttribute("data-price") === "30" && card.querySelector(".product-price").textContent.includes("30.00"),
    "products: the saved override updates the catalog card");
  check(input.value === "" && apply.textContent === "Apply override" && status.dataset.tone === "success" &&
    status.textContent === "The new base price is saved. The catalog shows the refreshed price.",
    "products: a successful retry clears the form and reports the save");
  check(calls.filter((call) => call.method === "PUT").length === 2, "products: only the explicit retry writes, never a duplicate save");
}
async function productsListFailureSuite() {
  const calls = [];
  const state = { lists: PRICE_LISTS, listFailures: 1, putFailures: 0, puts: 0, saved: null };
  const { document, warnings } = bootProducts(productsFetch(calls, state));
  const compare = document.querySelector('[data-compare-product="p-1"]');
  compare.click();
  await settle();
  const listA = document.getElementById("products-compare-list-a");
  const listB = document.getElementById("products-compare-list-b");
  const error = document.getElementById("products-compare-list-error");
  const retry = document.getElementById("products-compare-retry");
  check(document.getElementById("products-compare").hidden === false, "products: a failed price-list load still opens the review");
  check(warnings.some((line) => line.includes("price lists unavailable")), "products: the failed price-list load is logged");
  check(!!error && error.hidden === false, "products: a failed price-list load shows an inline error");
  check(!!error && error.textContent.includes("Price lists could not be loaded") &&
    error.textContent.includes("base price"), "products: the inline error explains the base price still works");
  check(!!retry && retry.textContent === "Retry" && retry.disabled === false,
    "products: the inline error offers an enabled Retry control");
  check(listA.children.length === 1 && listB.children.length === 1 &&
    listA.value === "" && listB.value === "",
    "products: a failed price-list load falls back to the base-price option");
  check(calls.filter((call) => call.url === "/api/products/price-lists").length === 1,
    "products: the failed list request is attempted once");
  check(document.getElementById("products-compare-result").textContent.includes("25.00") &&
    document.querySelectorAll(".products-compare-result-row").length === 2,
    "products: the base price still renders both comparison rows");
  /* Repeated clicks while one retry is in flight share the same request. */
  retry.click();
  retry.click();
  await settle();
  check(calls.filter((call) => call.url === "/api/products/price-lists").length === 2,
    "products: repeated retry clicks issue one request, not a storm");
  check(error.hidden === true && retry.disabled === false,
    "products: a successful retry clears the inline error");
  check(listA.children.length === 3 && listB.children.length === 3 &&
    listA.value === "l1" && listB.value === "l2",
    "products: the retried lists fill both selects");
  check(document.getElementById("products-compare-result").textContent.includes("22.50"),
    "products: the retried lists produce the comparison");
  /* A retry after success never refetches, and the review is not duplicated. */
  retry.click();
  await settle();
  check(calls.filter((call) => call.url === "/api/products/price-lists").length === 2,
    "products: retrying a loaded review does not refetch the lists");
  check(document.querySelectorAll("#products-compare-list-error").length === 1 &&
    document.querySelectorAll(".products-compare-result-row").length === 2,
    "products: repeated retries do not duplicate the error or the comparison");
  compare.click();
  await settle();
  check(calls.filter((call) => call.url === "/api/products/price-lists").length === 2,
    "products: reopening a loaded review does not refetch the lists");
}
function bootCatalogFilter(productsHtml) {
  const document = createDocument();
  document.body.innerHTML = [
    '<div class="list-filters"><select name="category"><option value="all">All</option>',
    '<option value="software">Software</option><option value="hardware">Hardware</option></select>',
    '<select name="status"><option value="active">Active</option><option value="all">All</option>',
    '<option value="inactive">Inactive</option></select></div>',
    '<div id="products-grid"></div><div id="products-toast" role="status" aria-live="polite"></div>',
  ].join("");
  document.getElementById("products-toast").style.display = "none";
  const calls = [];
  const sandbox = boot(document, {
    htmx: { ajax(method, url, options) { calls.push({ method, url, options }); return Promise.resolve(); } },
  });
  const scripts = Array.from(productsHtml.matchAll(/<script>([\s\S]*?)<\/script>/g)).map((hit) => hit[1]);
  run(sandbox, scripts.find((script) => script.includes("loadProductFilter")), "products.html#inline-catalog");
  return { document, calls };
}
function productsFilterSuite(productsHtml) {
  const { document, calls } = bootCatalogFilter(productsHtml);
  const category = document.querySelector('.list-filters select[name="category"]');
  const status = document.querySelector('.list-filters select[name="status"]');
  category.value = "software";
  category.dispatchEvent({ type: "change", target: category });
  check(calls.length === 1 && calls[0].url === "/api/ui/products/items?category=software" &&
    calls[0].options.target === "#products-grid" && calls[0].options.swap === "innerHTML",
    "products: the category filter reloads the catalog grid");
  status.value = "inactive";
  status.dispatchEvent({ type: "change", target: status });
  check(calls[1].url === "/api/ui/products/items?category=software&status=inactive",
    "products: category and status filters combine into one query");
  category.value = "all";
  category.dispatchEvent({ type: "change", target: category });
  check(calls[2].url === "/api/ui/products/items?status=inactive",
    "products: 'All categories' removes the category restriction");
  status.value = "all";
  status.dispatchEvent({ type: "change", target: status });
  check(calls[3].url === "/api/ui/products/items", "products: clearing both filters requests the unfiltered catalog");
  const search = productsHtml.match(/<input\b[^>]*hx-get="\/api\/ui\/products\/search"[^>]*>/);
  check(!!search && /hx-trigger="keyup changed delay:300ms"/.test(search[0]) &&
    /hx-target="#products-search-results"/.test(search[0]),
    "products: search is wired to /api/ui/products/search with a debounced target");
  check(/id="products-search-results"[^>]*aria-live="polite"/.test(productsHtml),
    "products: search results are announced in a live region");
  check(/id="products-grid"[^>]*hx-get="\/api\/ui\/products\/items"[^>]*hx-trigger="load"/.test(productsHtml),
    "products: the catalog loads from /api/ui/products/items on load");
  document.body.dispatchEvent({
    type: "htmx:responseError",
    detail: { xhr: { status: 500, responseText: '{"message":"Catalog service unavailable"}' } },
  });
  const toast = document.getElementById("products-toast");
  check(toast.style.display === "block" && toast.textContent === "Catalog service unavailable" && toast.dataset.tone === "error",
    "products: a catalog service error surfaces as an error toast");
  document.body.dispatchEvent({ type: "htmx:sendError", detail: {} });
  check(toast.textContent === "Network error. Please try again." && toast.dataset.tone === "error",
    "products: a network error surfaces a retryable message");
  category.value = "hardware";
  category.dispatchEvent({ type: "change", target: category });
  check(calls.length === 5 && calls[4].url === "/api/ui/products/items?category=hardware",
    "products: filtering still retries the catalog after an error");
}

/* ── Main ────────────────────────────────────────────────────────────────── */
(async function main() {
  const productsHtml = read("products/products.html");
  await billingSuite();
  await productsCatalogSuite();
  await productsListFailureSuite();
  productsFilterSuite(productsHtml);
  console.log(passed + " passed, " + failed + " failed");
  if (failed) process.exit(1);
})();