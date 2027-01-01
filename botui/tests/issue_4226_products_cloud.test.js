"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { createDocument } = require("./lib/mini_dom");
const asset = name => fs.readFileSync(__dirname + "/../ui/suite/products/" + name, "utf8");
const settle = async () => {
    for (let index = 0; index < 4; index += 1) {
        await new Promise(resolve => setImmediate(resolve));
    }
};

function editor(options = {}) {
    const conflict = options.conflict === true;
    const rotatePreview = options.rotatePreview === true;
    const document = createDocument();
    document.body.innerHTML = asset("products.html");
    const get = id => document.getElementById(id);
    const form = get("products-cloud-offer-form");
    form.reportValidity = () => true;
    const posts = [];
    let revision = 0;
    let version = "";
    async function fetch(path, init) {
        const method = (init && init.method) || "GET";
        let data = { offers: [] };
        if (method === "POST") {
            const body = JSON.parse(init.body);
            posts.push({ path, body });
            if (path.endsWith("/publish")) {
                if (conflict) {
                    return { ok: false, status: 409, text: async () => JSON.stringify({
                        code: "offer_conflict", expected_revision: revision, current_revision: revision
                    }) };
                }
                revision += 1;
                data = { revision: { revision } };
            } else if (path.endsWith("/preview")) {
                if (rotatePreview) version = "preview-version";
                else version = body.draft_version || "first";
                data = {
                    offer_code: "offer-code",
                    public_name: "public-name",
                    public_benefits: ["Chat, voice", "<script>"],
                    final_unit_amount_minor: 399,
                    currency: "USD",
                    period: "monthly",
                    tax_basis: "exclusive",
                    next_revision: revision + 1,
                    selling_branch_id: "seller-branch",
                    draft_version: version,
                    overlaps: []
                };
            } else {
                if (!version) version = "first";
                data = { offer_id: "offer", current_revision: revision, draft_version: version };
            }
        }
        return { ok: true, status: 200, text: async () => JSON.stringify(data) };
    }
    vm.runInNewContext(asset("products-cloud.js"), {
        document,
        window: { confirm: () => true },
        fetch
    });
    for (const id of ["offer-code", "public-name", "sku", "product-id", "price-list-id",
        "price-list-item-id", "entitlement-plan"]) get("cloud-" + id).value = id;
    get("cloud-public-benefits").value = "Chat, voice\n<script>";
    const save = async () => {
        form.dispatchEvent({ type: "submit", preventDefault() {} });
        await settle();
    };
    return { get, posts, save };
}

test("preview preserves benefit lines, escapes markup and clears stale previews", async () => {
    const { get, posts, save } = editor();
    await save();
    assert.deepEqual(posts[0].body.public_benefits, ["Chat, voice", "<script>"]);
    assert.equal(get("cloud-offer-id").value, "offer");
    assert.equal(get("cloud-expected-revision").value, "0");
    get("cloud-preview-btn").click();
    await settle();
    assert.deepEqual(posts[1], {
        path: "/api/products/cloud-offers/preview",
        body: { offer_id: "offer", expected_revision: 0, draft_version: "first" }
    });
    const preview = get("products-cloud-preview");
    assert.match(preview.textContent, /3[.,]99/);
    assert.match(preview.textContent, /Chat, voice/);
    assert.equal(preview.querySelector("script"), null);
    get("cloud-sku").dispatchEvent({ type: "input" });
    assert.equal(preview.textContent, "");
    get("cloud-publish-btn").click();
    await settle();
    assert.equal(posts.length, 2);
    assert.match(get("products-cloud-status").textContent, /Save the draft before publishing/);
    get("cloud-preview-btn").click();
    await settle();
    assert.equal(posts.length, 2);
    assert.match(get("products-cloud-status").textContent, /Save the draft before previewing/);
});

test("publish consumes the nested API revision and sends it on the next save", async () => {
    const { get, posts, save } = editor({ rotatePreview: true });
    await save();
    get("cloud-preview-btn").click();
    await settle();
    assert.deepEqual(posts[1].body, {
        offer_id: "offer", expected_revision: 0, draft_version: "first"
    });
    assert.match(get("products-cloud-status").textContent, /Offer preview updated/);
    get("cloud-publish-btn").click();
    await settle();
    assert.equal(posts[2].path, "/api/products/cloud-offers/publish");
    assert.deepEqual(posts[2].body, {
        offer_id: "offer", expected_revision: 0, draft_version: "preview-version"
    });
    assert.match(get("products-cloud-status").textContent, /revision 1/);
    assert.equal(get("cloud-expected-revision").value, "1");
    await save();
    assert.equal(posts[3].body.expected_revision, 1);
    assert.equal(posts[3].body.draft_version, "preview-version");
});

test("concurrent draft conflict keeps the form and explains how to review the source", async () => {
    const { get, posts, save } = editor({ conflict: true });
    await save();
    get("cloud-preview-btn").click();
    await settle();
    assert.equal(posts[1].path, "/api/products/cloud-offers/preview");
    get("cloud-publish-btn").click();
    await settle();
    assert.equal(posts.filter(post => post.path.endsWith("/publish")).length, 1);
    assert.match(get("products-cloud-status").textContent, /Reload the offer/);
    assert.equal(get("cloud-expected-revision").value, "0");
    assert.equal(get("cloud-public-name").value, "public-name");
});
