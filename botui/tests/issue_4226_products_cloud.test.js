"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { createDocument } = require("./lib/mini_dom");
const asset = name => fs.readFileSync(__dirname + "/../ui/suite/products/" + name, "utf8");
const settle = () => new Promise(resolve => setImmediate(resolve));

function editor(conflict = false) {
    const document = createDocument();
    document.body.innerHTML = asset("products.html");
    const get = id => document.getElementById(id);
    const form = get("products-cloud-offer-form");
    form.reportValidity = () => true;
    const posts = [];
    async function fetch(path, init) {
        let data = { offers: [] };
        if (init.method === "POST") {
            posts.push({ path, body: JSON.parse(init.body) });
            if (conflict && path.endsWith("/publish")) {
                return { ok: false, status: 409, text: async () => JSON.stringify({
                    code: "offer_conflict", expected_revision: 0, current_revision: 0
                }) };
            }
            if (path.endsWith("/publish")) data = { revision: { revision: 1 } };
            else if (path.endsWith("/preview")) {
                data = { public_benefits: ["Chat, voice", "<script>"], final_unit_amount_minor: 399, currency: "USD" };
            } else data = { offer_id: "offer", current_revision: 0, draft_version: "first" };
        }
        return { ok: true, status: 200, text: async () => JSON.stringify(data) };
    }
    vm.runInNewContext(asset("products-cloud.js"), { document, window: {}, fetch });
    for (const id of ["offer-code", "public-name", "sku", "product-id", "price-list-id",
        "price-list-item-id", "entitlement-plan"]) get("cloud-" + id).value = id;
    get("cloud-public-benefits").value = "Chat, voice\n<script>";
    const save = async () => {
        form.dispatchEvent({ type: "submit", preventDefault() {} });
        await settle();
    };
    return { get, posts, save };
}

test("preview preserves benefit lines, escapes markup and posts the saved version", async () => {
    const { get, posts, save } = editor();
    await save();
    assert.deepEqual(posts[0].body.public_benefits, ["Chat, voice", "<script>"]);
    get("cloud-preview-btn").click();
    await settle();
    assert.deepEqual(posts[1], { path: "/api/products/cloud-offers/preview",
        body: { offer_id: "offer", expected_revision: 0, draft_version: "first" } });
    const preview = get("products-cloud-preview");
    assert.match(preview.textContent, /399 USD/);
    assert.match(preview.textContent, /Chat, voice/);
    assert.equal(preview.querySelector("script"), null);
    get("cloud-sku").dispatchEvent({ type: "input" });
    assert.equal(preview.textContent, "");
    get("cloud-publish-btn").click();
    get("cloud-preview-btn").click();
    await settle();
    assert.equal(posts.length, 2);
});

test("publish consumes the nested API revision and sends it on the next save", async () => {
    const { get, posts, save } = editor();
    await save();
    get("cloud-publish-btn").click();
    await settle();
    assert.deepEqual(posts[1].body, { offer_id: "offer", expected_revision: 0, draft_version: "first" });
    assert.match(get("products-cloud-status").textContent, /revision 1/);
    await save();
    assert.equal(posts[2].body.expected_revision, 1);
    assert.equal(posts[2].body.draft_version, "first");
});

test("concurrent draft conflict keeps the form and explains how to review the source", async () => {
    const { get, save } = editor(true);
    await save();
    get("cloud-publish-btn").click();
    await settle();
    assert.match(get("products-cloud-status").textContent, /Reload the offer/);
    assert.equal(get("cloud-expected-revision").value, "0");
    assert.equal(get("cloud-public-name").value, "public-name");
});
