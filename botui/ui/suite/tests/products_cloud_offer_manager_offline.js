"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/products/products-cloud.js", "utf8");
const ids = {
    "cloud-product-id": { innerHTML: "" },
    "cloud-price-list-id": { innerHTML: "" },
    "products-cloud-offer-list": { innerHTML: "" },
    "products-cloud-status": { textContent: "" },
    "products-cloud-preview": { innerHTML: "", textContent: "" }
};
const listeners = {};
const root = {
    isConnected: true,
    addEventListener(type, fn) { listeners[type] = fn; },
    removeEventListener() {},
    contains() { return true; }
};
const requests = [];
const confirmations = [];
let confirmResult = false;
const offer = {
    offer_id: "offer-a", offer_code: "standard", public_name: "Standard",
    current_revision: 3, draft_version: "version-3", sku: "sku-a",
    period: "monthly", currency: "USD", state: "draft"
};
const window = {
    GBProductsWindow: { detectRoot: () => root, byId: (_root, id) => ids[id] },
    confirm(message) { confirmations.push(message); return confirmResult; },
    gbT(_key, fallback, params) {
        return Object.keys(params || {}).reduce((text, key) => text.replaceAll("{" + key + "}", params[key]), fallback);
    }
};
const document = { cookie: "csrf_token=offline-test-token", contains: () => true };
async function fetchMock(path, options) {
    const init = options || { method: "GET" };
    requests.push({ path, options: init });
    let data = {};
    if (path.startsWith("/api/products/items")) data = [];
    else if (path === "/api/products/price-lists") data = [];
    else if (path === "/api/products/cloud-offers") data = { offers: [offer] };
    else if (path === "/api/products/cloud-offers/offer-a") data = {
        offer_id: "offer-a", current_revision: 3, draft_version: "version-3",
        draft: { offer_code: "standard", public_name: "Standard", sku: "sku-a", product_id: "product-a",
            price_list_id: "list-a", price_list_item_id: "item-a", entitlement_plan: "standard", period: "monthly", currency: "USD" }
    };
    else if (path.endsWith("/preview")) {
        offer.draft_version = "version-4";
        data = { offer_code: "standard", public_name: "Standard", next_revision: 4,
            final_unit_amount_minor: 399, currency: "USD", draft_version: "version-4" };
    }
    else if (path.endsWith("/publish")) data = { revision: { revision: 4 } };
    return { ok: true, status: 200, text: async () => JSON.stringify(data) };
}
vm.runInNewContext(source, { window, document, fetch: fetchMock, console, Array, Number, String, JSON, Date, encodeURIComponent });
const tick = () => new Promise(resolve => setImmediate(resolve));
const click = async target => { listeners.click({ target }); await tick(); await tick(); };
const targetFor = selector => ({ closest: value => value === selector ? {} : null });
const actionButton = action => {
    const button = { dataset: { offerAction: action, offerId: "offer-a", revision: "3" } };
    return { closest: selector => selector === "[data-offer-action]" ? button : null };
};

(async () => {
    await click(targetFor(".products-tab[data-view='cloud']"));
    assert.match(ids["products-cloud-offer-list"].innerHTML, /Standard/);

    await click(actionButton("publish"));
    assert.equal(requests.filter(request => request.path.endsWith("/publish")).length, 0, "publish requires preview");
    assert.match(ids["products-cloud-status"].textContent, /Preview this saved revision/);

    await click(actionButton("edit"));
    await click(actionButton("preview"));
    assert.equal(requests.filter(request => request.path.endsWith("/preview")).length, 1);
    assert.equal(JSON.parse(requests.find(request => request.path.endsWith("/preview")).options.body).draft_version, "version-3");
    await click(targetFor("#cloud-preview-btn"));
    const selectedPreview = requests.filter(request => request.path.endsWith("/preview"))[1];
    assert.equal(JSON.parse(selectedPreview.options.body).draft_version, "version-4", "selected offer adopts preview's rotated version");
    await click(actionButton("publish"));
    assert.equal(requests.filter(request => request.path.endsWith("/publish")).length, 0, "cancelled publication sends no write");
    assert.match(confirmations.at(-1), /Standard as revision 4/);

    confirmResult = true;
    await click(actionButton("publish"));
    const published = requests.find(request => request.path.endsWith("/publish"));
    assert.ok(published, "confirmed publication sends write");
    assert.equal(published.options.credentials, "include");
    assert.equal(published.options.headers["X-CSRF-Token"], "offline-test-token");
    assert.deepEqual(JSON.parse(published.options.body), { offer_id: "offer-a", expected_revision: 3, draft_version: "version-4" });
    assert.equal(JSON.stringify(published.options.body).includes("branch"), false, "seller scope is server-derived");

    confirmResult = false;
    await click(actionButton("retire"));
    assert.equal(requests.filter(request => request.path.endsWith("/retire")).length, 0, "cancelled retirement sends no write");
    assert.match(confirmations.at(-1), /Retire Standard/);
    confirmResult = true;
    await click(actionButton("retire"));
    const retired = requests.find(request => request.path.endsWith("/retire"));
    assert.ok(retired, "confirmed retirement sends write");
    assert.equal(retired.options.headers["X-CSRF-Token"], "offline-test-token");
    assert.equal(JSON.parse(retired.options.body).offer_id, "offer-a");
    assert.equal(JSON.stringify(retired.options.body).includes("branch"), false, "retirement seller scope is server-derived");
    console.log("PASS preview-gated publish, explicit cancel/confirm, CSRF and server-derived seller scope");
})().catch(error => { console.error(error); process.exitCode = 1; });

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = fs.readFileSync(`botlib/locales/${locale}/products-cloud-offers.ftl`, "utf8");
    for (const key of ["products-cloud-preview-first", "products-cloud-publish-confirm", "products-cloud-retire-confirm"])
        assert.match(catalog, new RegExp(`^${key} = .+`, "m"), `${locale} contains ${key}`);
}
