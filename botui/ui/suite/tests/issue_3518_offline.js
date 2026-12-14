#!/usr/bin/env node
"use strict";

/*
 * #3518 — offline contract for tax document validation and submission status.
 *
 * The tab draft must keep what the user typed in the document modals (the
 * forms live outside the tab panels), validation must name every missing field
 * before a request is sent, and the submission region must expose a state.
 *
 * Run: node botui/ui/suite/tests/issue_3518_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function node(extra) {
    return Object.assign({
        value: "", textContent: "", innerHTML: "", hidden: false, className: "", id: "",
        dataset: {}, children: [], type: "", style: {},
        classList: { add() {}, remove() {} },
        setAttribute() {}, removeAttribute() {}, getAttribute() { return null; },
        addEventListener() {}, focus() {}, scrollIntoView() {}, remove() {},
        appendChild(child) { this.children.push(child); return child; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        closest() { return null; }
    }, extra || {});
}

function boot() {
    const fields = {};
    const products = [];
    const panel = node();
    const container = node();
    Object.defineProperty(container, "lastChild", {
        get() { return this.children[this.children.length - 1]; }
    });
    container.removeChild = function (child) {
        this.children = this.children.filter((entry) => entry !== child);
        return child;
    };
    const docType = node();
    const period = node();
    const summary = node();
    const status = node();
    const nodes = {
        taxDocType: docType, taxPeriod: period,
        taxErrorSummary: summary, taxSubmitStatus: status,
        "panel-nfe": panel, nfeProdutos: container
    };
    ["nfe", "nfse", "cte"].forEach((tab) => { nodes["panel-" + tab] = tab === "nfe" ? panel : node(); });
    for (const id of [
        "nfeDestinatario", "nfeCfop", "nfeIcms", "nfeIpi", "nfePis", "nfeCofins",
        "nfseTomador", "nfseDescricao", "nfseValor", "nfseCodigoServico", "nfseIss",
        "cteRemetente", "cteDestinatario", "cteOrigem", "cteDestino", "ctePeso",
        "cteValorFrete", "cteModalidade"
    ]) {
        const field = node({ id });
        field.closest = () => null;
        nodes[id] = field;
        fields[id] = field;
    }
    const document = {
        getElementById(id) {
            if (!nodes[id]) {
                const field = node({ id: id });
                field.closest = () => null;
                nodes[id] = field;
                fields[id] = field;
            }
            return nodes[id];
        },
        querySelectorAll(selector) {
            if (selector === "#nfeProdutos .form-row") return container.children;
            return [];
        },
        querySelector() { return null; },
        createElement() { return node(); }
    };
    const sandbox = { document, console, Date };
    sandbox.window = sandbox;
    sandbox.gbT = (key, fallback) => String(fallback == null ? key : fallback);
    vm.runInNewContext(read("botui/ui/suite/tax/tax-validation.js"), sandbox, {
        filename: "tax-validation.js"
    });
    return { api: sandbox.GBTaxValidation, nodes, fields, container };
}

const { api, nodes, container } = boot();
assert(api, "tax-validation.js exposes GBTaxValidation");

// A draft names the modal fields of its own tab, not the panel tables.
nodes.nfeDestinatario.value = "ACME Ltda";
nodes.nfeCfop.value = "5102";
nodes.nfeIcms.value = "18";
const row = node({
    querySelector(selector) {
        if (selector === ".produto-desc") return node({ value: "Widget" });
        if (selector === ".produto-valor") return node({ value: "10.50" });
        return null;
    }
});
container.children.push(row);
const nfeDraft = api.snapshot("nfe");
assert.strictEqual(nfeDraft.nfeDestinatario, "ACME Ltda", "draft keeps the recipient");
assert.strictEqual(nfeDraft.nfeCfop, "5102", "draft keeps CFOP");
assert.strictEqual(nfeDraft.nfeIcms, "18", "draft keeps the ICMS rate");
assert.strictEqual(JSON.stringify(nfeDraft.__products), JSON.stringify([["Widget", "10.50"]]),
    "draft keeps product rows");
assert.strictEqual(api.snapshot("nfse").nfeDestinatario, undefined, "drafts do not leak across tabs");

// Restoring after a tab switch puts the values back, including product rows.
nodes.nfeDestinatario.value = "";
nodes.nfeCfop.value = "";
container.children = [];
api.restore("nfe", nfeDraft);
assert.strictEqual(nodes.nfeDestinatario.value, "ACME Ltda", "restore reinstates the recipient");
assert.strictEqual(nodes.nfeCfop.value, "5102", "restore reinstates CFOP");
assert.strictEqual(container.children.length, 1, "restore reinstates the product row");

// Validation runs before submission and names every missing field.
nodes.nfeDestinatario.value = "";
nodes.nfeCfop.value = "";
container.children = [];
const empty = api.validate("nfe");
const ids = empty.map((error) => error.fieldId);
assert(ids.includes("nfeDestinatario"), "empty recipient is rejected");
assert(ids.includes("nfeCfop"), "empty CFOP is rejected");
assert(empty.some((error) => error.code === "products"), "a product is required");
assert(empty.some((error) => error.fieldId === "nfeProdutosDesc"),
    "the product error points at the product field");
assert.strictEqual(api.validate("nfse").length > 0, true, "NFSe requires its fields");
assert.strictEqual(api.validate("cte").length > 0, true, "CT-e requires its fields");

nodes.nfeDestinatario.value = "ACME Ltda";
nodes.nfeCfop.value = "5102";
container.children = [row];
assert.strictEqual(api.validate("nfe").length, 0, "a complete NF-e passes");
assert.strictEqual(api.guard("nfe"), true, "guard lets a complete document through");
assert.strictEqual(api.guard("nfse"), false, "guard stops an incomplete document");
assert.strictEqual(nodes.taxErrorSummary.hidden, false, "the summary is shown on rejection");

// Submission states are distinguishable by data-state.
["checking", "submitting", "accepted", "rejected", "downloadable"].forEach((state) => {
    api.setState(state, "detail");
    assert.strictEqual(nodes.taxSubmitStatus.dataset.state, state, `${state} is a distinct state`);
});
api.setState("rejected", "detail");
assert(nodes.taxSubmitStatus.innerHTML.includes("Document rejected"), "the rejected state is labelled");

// SPED status stays truthful.
assert(api.spedUnavailableReason().includes("no route"), "SPED names the missing route");
assert(api.spedNoPeriods().includes("cannot generate"), "an empty SPED list cannot promise a file");
assert(api.spedRequestError(401).includes("sign in"), "an authorization error asks for sign-in");
assert(api.spedRequestError(500).includes("no working SPED list route"), "a server error names the route");

// Wiring: the page owns the regions and loads the modules in order.
const html = read("botui/ui/suite/tax/tax.html");
for (const id of ["taxDocType", "taxPeriod", "taxErrorSummary", "taxSubmitStatus", "spedNote"]) {
    assert(html.includes(`id="${id}"`), `tax.html owns ${id}`);
}
assert(html.indexOf("/suite/tax/tax-validation.js") < html.indexOf("/suite/tax/tax.js"),
    "validation loads before the app");

const app = read("botui/ui/suite/tax/tax.js");
assert(app.includes("function spedUnavailableReason()"),
    "the app defines the SPED reason it exposes");
assert(app.includes("spedUnavailableReason: spedUnavailableReason"),
    "the exposed SPED helper resolves to that definition");

console.log("issue_3518_offline: all checks passed");
