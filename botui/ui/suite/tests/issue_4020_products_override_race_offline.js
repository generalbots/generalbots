"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const suite = path.resolve(__dirname, "..");
const code = fs.readFileSync(path.join(suite, "products/products-compare.js"), "utf8");
const markup = fs.readFileSync(path.join(suite, "products/products.html"), "utf8");
const review = markup.match(/<aside id="products-compare"[\s\S]*?<\/aside>/)[0];
const currency = { A: "USD", B: "BRL" };

MiniNode.prototype.append ||= function (...nodes) {
    nodes.forEach((node) => this.appendChild(node));
};
MiniNode.prototype.replaceChildren ||= function (...nodes) {
    this.innerHTML = "";
    this.append(...nodes);
};

function response(status, body) {
    return { ok: status === 200, status, json: async () => body };
}

function boot(prices = { A: 100, B: 100 }) {
    const document = createDocument();
    const requests = [];
    const refreshes = [];
    document.body.innerHTML = '<div id="products-grid">' +
        Object.entries(prices).map(([id, price]) =>
            '<article class="product-card" data-id="' + id + '" data-name="Product ' + id +
            '" data-price="' + price + '" data-currency="' + currency[id] + '">' +
            '<span class="product-price"></span><button data-compare-product="' + id + '">Compare</button></article>'
        ).join("") + "</div>" + review;
    const fetch = (url, options) => {
        if (url === "/api/products/price-lists") return Promise.resolve(response(200, []));
        const id = url.split("/").at(-1);
        assert.equal(options.method, "PUT");
        assert.ok(Object.hasOwn(prices, id));
        return new Promise((resolve) => {
            const price = JSON.parse(options.body).price;
            requests.push({
                id,
                price,
                finish(status) {
                    if (status === 200) prices[id] = price;
                    resolve(response(status, { price }));
                }
            });
        });
    };
    const sandbox = { document, fetch, console: { warn() {}, error() {} },
        htmx: { ajax(...args) { refreshes.push(args); } } };
    sandbox.window = sandbox;
    vm.runInNewContext(code, sandbox, { filename: "products-compare.js" });
    const byId = (suffix) => document.getElementById("products-compare-" + suffix);
    return {
        document, requests, refreshes, prices, byId,
        card(id) { return document.querySelector('.product-card[data-id="' + id + '"]'); },
        open(id) { document.querySelector('[data-compare-product="' + id + '"]').click(); },
        close() { byId("close").click(); },
        draft(value) {
            const input = byId("override-value");
            input.value = value;
            input.dispatchEvent({ type: "input", target: input });
            input.focus();
        },
        apply() { byId("apply").click(); }
    };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));
const money = (value, code) => new Intl.NumberFormat(undefined, {
    style: "currency", currency: code, minimumFractionDigits: 2, maximumFractionDigits: 2
}).format(value);

async function switchProduct(status) {
    const app = boot();
    app.open("A");
    await settle();
    app.draft("25");
    app.apply();
    app.apply();
    assert.deepEqual(app.requests.map(({ id, price }) => [id, price]), [["A", 25]]);
    app.close();
    app.open("B");
    app.draft("88");
    app.apply();
    const before = app.byId("status").textContent;
    assert.match(before, /Preview only/);
    assert.ok(before.includes(money(88, "BRL")));
    const focus = app.document.activeElement;
    app.requests[0].finish(status);
    await settle();
    assert.equal(app.byId("item").textContent, "Product B");
    assert.equal(app.byId("override-value").value, "88");
    assert.equal(app.document.activeElement, focus);
    assert.equal(app.byId("status").textContent, before);
    assert.equal(app.byId("apply").textContent, "Confirm override");
    assert.equal(app.card("B").dataset.price, "100");
    assert.equal(app.card("A").dataset.price, status === 200 ? "25" : "100");
    assert.equal(app.requests.length, 1);
    assert.equal(app.refreshes.length, 0);
    if (status === 200) {
        assert.equal(app.card("A").querySelector(".product-price").textContent, money(25, "USD"));
        const reloaded = boot(app.prices);
        reloaded.open("A");
        await settle();
        assert.ok(reloaded.byId("facts").textContent.includes(money(25, "USD")));
    }
}

async function sameProductNewDraft() {
    const app = boot();
    app.open("A");
    await settle();
    app.draft("25");
    app.apply();
    app.apply();
    app.close();
    app.open("A");
    app.draft("90");
    assert.equal(app.byId("apply").disabled, true);
    app.requests[0].finish(200);
    await settle();
    assert.equal(app.byId("override-value").value, "90");
    assert.equal(app.byId("status").textContent, "");
    assert.equal(app.byId("apply").disabled, false);
    assert.ok(app.byId("facts").textContent.includes(money(25, "USD")));
    app.apply();
    const date = app.byId("date");
    date.value = "2027-01-15";
    date.dispatchEvent({ type: "change", target: date });
    app.apply();
    assert.equal(app.requests.length, 1, "changing the date invalidates the previous confirmation");
    app.apply();
    assert.equal(app.requests[1].price, 90);
    date.value = "2027-01-16";
    date.dispatchEvent({ type: "change", target: date });
    app.requests[1].finish(200);
    await settle();
    assert.equal(app.byId("date").value, "2027-01-16");
    assert.equal(app.byId("override-value").value, "90");
    assert.equal(app.byId("status").textContent, "");
    assert.equal(app.card("A").dataset.price, "90");
}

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
    assert.equal(app.byId("status").dataset.tone, "");
    assert.equal(app.document.getElementById("products-compare").hidden, true);
    assert.equal(app.document.activeElement, focus);
}

(async () => {
    await switchProduct(200);
    await switchProduct(500);
    await sameProductNewDraft();
    await closedReviewOnlyUpdatesTheCatalog();
    console.log("Products override race regressions passed");
})().catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
