#!/usr/bin/env node
"use strict";

/*
 * #3953 — Products · New Product sits outside the catalog window and the
 * compact search row overflows.
 *
 * The pixel bounds at 550px / 768px / 374px are UAT-only: measure them over
 * CDP with Chrome or Firefox and Python (no Playwright). What this offline
 * contract pins is the shipped fix:
 *
 *   1. the catalog is its own inline-size container and the shipped
 *      @container rules stack the header, wrap the tabs and the search/action
 *      group, and turn the summary into an auto-fit grid;
 *   2. the compact header keeps 44px targets for every mode tab and primary
 *      create action, including Services and Price Lists;
 *   3. the search result panel is clamped to the catalog width instead of a
 *      fixed 350px at right: 150px, and nothing hides the overflow;
 *   4. New Product / New Service / New Price List keep a visible localized
 *      text label, and those keys exist in all ten locale catalogs;
 *   5. running the shipped inline script proves one activation per click and
 *      that Cancel returns focus to the control that opened the form.
 *
 * No server, browser, network or cargo is used.
 * Run: node botui/ui/suite/tests/issue_3953_products_catalog_window_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../../");
const SUITE = path.resolve(__dirname, "..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function read(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function norm(text) {
    return String(text).replace(/\s+/g, " ").trim();
}

function stripComments(source) {
    return String(source).replace(/\/\*[\s\S]*?\*\//g, "");
}

/* Top-level selector/body pairs (nested at-rules included as one entry). */
function blocks(source) {
    const clean = stripComments(source);
    const out = [];
    let index = 0;
    while (index < clean.length) {
        const open = clean.indexOf("{", index);
        if (open === -1) break;
        let depth = 1;
        let close = open + 1;
        for (; close < clean.length; close += 1) {
            if (clean[close] === "{") depth += 1;
            else if (clean[close] === "}") {
                depth -= 1;
                if (depth === 0) break;
            }
        }
        out.push({ selector: norm(clean.slice(index, open)), body: clean.slice(open + 1, close) });
        index = close + 1;
    }
    return out;
}

function flatten(source) {
    const out = [];
    for (const block of blocks(source)) {
        if (block.selector.charAt(0) === "@") out.push(...flatten(block.body));
        else out.push(block);
    }
    return out;
}

function selectorParts(selector) {
    return String(selector).split(",").map(norm).filter(Boolean);
}

/* Bodies of every rule whose selector list contains this exact compound. */
function bodies(rules, selector) {
    const wanted = norm(selector);
    return rules
        .filter((rule) => selectorParts(rule.selector).indexOf(wanted) !== -1)
        .map((rule) => norm(rule.body));
}

function atContainerBodies(source, name) {
    const clean = stripComments(source);
    const out = [];
    let index = 0;
    while ((index = clean.indexOf("@container", index)) !== -1) {
        const open = clean.indexOf("{", index);
        if (open === -1) break;
        let depth = 1;
        let close = open + 1;
        for (; close < clean.length; close += 1) {
            if (clean[close] === "{") depth += 1;
            else if (clean[close] === "}") {
                depth -= 1;
                if (depth === 0) break;
            }
        }
        const header = norm(clean.slice(index, open));
        if (header.indexOf(name) !== -1) out.push({ header, body: clean.slice(open + 1, close) });
        index = close + 1;
    }
    return out;
}

function declares(body, pattern) {
    return pattern.test(body);
}

function localeHasKey(key) {
    return LOCALES.every((locale) => {
        const dir = path.join(ROOT, "botlib/locales", locale);
        if (!fs.existsSync(dir)) return false;
        return fs.readdirSync(dir)
            .filter((file) => file.endsWith(".ftl"))
            .some((file) => new RegExp("^" + key + "\\s*=", "m")
                .test(fs.readFileSync(path.join(dir, file), "utf8")));
    });
}

/* ── 1. catalog is its own inline-size container ─────────────────────────── */
const catalog = read("products/products-catalog.css");
const responsive = read("products/products-responsive.css");
const html = read("products/products.html");
const catalogRules = flatten(catalog);

const containerRule = bodies(catalogRules, ".products-container").join(";");
check(declares(containerRule, /container:\s*catalog\s*\/\s*inline-size/),
    "the catalog declares its own inline-size container", containerRule);

const query = atContainerBodies(catalog, "catalog");
check(query.length > 0, "the shipped CSS has a @container catalog block");
const queryRules = query.flatMap((item) => blocks(item.body));
check(query.some((item) => /max-width:\s*860px/.test(item.header)),
    "the compact breakpoint is the 860px container width", query.map((item) => item.header));

/* ── 2. header, search and actions stack inside the narrow window ────────── */
const header = bodies(queryRules, ".products-container .products-header").join(";")
    + ";" + bodies(queryRules, ".products-container .products-header-left").join(";");
check(declares(header, /flex-direction:\s*column/),
    "mode selection leaves the title line in a narrow window", header);
check(declares(header, /align-items:\s*stretch/),
    "the stacked header stretches to the catalog width", header);

const headerRight = bodies(queryRules, ".products-container .products-header-right").join(";");
check(declares(headerRight, /flex-wrap:\s*wrap/),
    "search and creation can wrap instead of overflowing", headerRight);

const search = bodies(queryRules, ".products-container .products-search").join(";");
check(declares(search, /flex:\s*1 1 12rem/), "the compact search grows from a 12rem basis", search);
check(declares(search, /min-(?:width|inline-size):\s*0/),
    "the compact search can shrink below the old 280px floor", search);

const searchInput = bodies(queryRules, ".products-container .products-search input").join(";");
check(declares(searchInput, /min-width:\s*0/), "the compact input can shrink inside the field", searchInput);

const tabs = bodies(queryRules, ".products-container .products-tabs").join(";");
check(declares(tabs, /flex-wrap:\s*wrap/), "the three mode tabs wrap", tabs);

const summary = bodies(queryRules, ".products-container .products-summary").join(";");
check(declares(summary, /display:\s*grid/), "summary cards become a grid at compact width", summary);
check(declares(summary, /auto-fit/), "summary cards auto-fit the available width", summary);
const summaryCard = bodies(queryRules, ".products-container .products-summary .summary-card").join(";");
check(declares(summaryCard, /min-width:\s*0/), "summary cards can shrink below their content", summaryCard);

/* ── 3. 44px targets and the separate action line (all three tabs) ──────── */
const touchRule = queryRules.find((rule) => {
    const parts = selectorParts(rule.selector);
    return parts.indexOf(".products-container .products-tab") !== -1
        && parts.indexOf(".products-container .products-header-right .btn-primary") !== -1
        && parts.indexOf(".products-container .products-list-header .btn-primary") !== -1;
});
check(!!touchRule, "one rule applies the touch target to tabs and all three create actions");
if (touchRule) {
    check(declares(touchRule.body, /min-block-size:\s*44px/), "compact mode tabs and create actions are 44px tall");
}
const action = bodies(queryRules, ".products-container .products-header-right .btn-primary").join(";")
    + ";" + bodies(queryRules, ".products-container .products-list-header .btn-primary").join(";");
check(declares(action, /flex:\s*0 0 auto/), "the primary action keeps its intrinsic width", action);

const listHeader = bodies(queryRules, ".products-container .products-list-header").join(";");
check(declares(listHeader, /flex-wrap:\s*wrap/),
    "Services and Price Lists move their create action to its own line", listHeader);
const filters = bodies(queryRules, ".products-container .list-filters").join(";");
check(declares(filters, /flex-wrap:\s*wrap/), "list filters wrap inside the catalog", filters);

/* ── 4. results panel clamped; no overflow hiding ───────────────────────── */
const results = bodies(queryRules, ".products-container .products-search-results").join(";");
check(declares(results, /inset-inline-start:\s*0/), "the results panel starts at the catalog edge", results);
check(declares(results, /width:\s*min\(350px,\s*100%\)/), "the results panel is clamped to the catalog width", results);

const noHide = [
    ...bodies(catalogRules, ".products-container"),
    ...bodies(catalogRules, ".products-header"),
    ...bodies(catalogRules, ".products-header-right"),
    ...bodies(catalogRules, ".products-search"),
].join(";");
check(!declares(noHide, /overflow(?:-x)?:\s*hidden/), "the header never hides an overflowing command", noHide);

/* ── 5. segmented mode control and focus appearance ─────────────────────── */
const tabsBase = bodies(catalogRules, ".products-tabs").join(";");
check(declares(tabsBase, /background:\s*var\(--id-fill\)/), "the tabs reuse the segmented track fill", tabsBase);
check(declares(tabsBase, /border-radius:\s*var\(--id-radius-seg\)/),
    "the tabs reuse the segmented track radius", tabsBase);
const tabActive = bodies(catalogRules, ".products-tab.active").join(";");
check(declares(tabActive, /background:\s*var\(--id-selected-bg\)/), "the selected tab keeps its fill", tabActive);
check(declares(tabActive, /color:\s*var\(--id-selected-text\)/), "the selected tab keeps its text contrast", tabActive);
check(declares(tabActive, /border-color:\s*var\(--id-selected-line\)/), "the selected tab keeps its shape", tabActive);
const tabFocus = bodies(catalogRules, ".products-tab:focus-visible").join(";");
check(declares(tabFocus, /box-shadow:\s*var\(--id-focus\)/), "keyboard focus uses the shared focus ring", tabFocus);

/* ── 6. responsive file reconciled with the container rule ─────────────── */
const responsiveRules = flatten(responsive);
const responsiveSearch = bodies(responsiveRules, ".products-search").join(";");
check(!declares(responsiveSearch, /min-width:\s*100%/),
    "the viewport media query no longer forces a 100% search minimum", responsiveSearch);
check(declares(responsiveSearch, /flex:\s*1 1 100%/), "the phone search takes the row through flex", responsiveSearch);

/* ── 7. visible, localized labels on every create action ───────────────── */
function hasAction(id, key, label) {
    const button = html.match(new RegExp('<button[^>]*id="' + id + '"[^>]*>([\\s\\S]*?)</button>'));
    check(!!button, label + " action is still in the catalog header/list");
    if (!button) return;
    check(button[1].indexOf('data-i18n="' + key + '"') !== -1,
        label + " keeps a visible localized text label");
    const text = button[1].replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
    check(text.length > 0, label + " has fallback text, not an icon-only control", text);
}
hasAction("products-new-btn", "products-new", "New Product");
hasAction("products-new-service-btn", "products-new-service", "New Service");
hasAction("products-new-pricelist-btn", "products-new-pricelist", "New Price List");
check(html.indexOf('data-i18n-aria-label="forms-a11y-search-products"') !== -1,
    "the search input keeps its localized accessible name");
check(html.indexOf('data-i18n-placeholder="products-search-placeholder"') !== -1,
    "the search input keeps its localized placeholder");
for (const key of ["products-new", "products-new-service", "products-new-pricelist"]) {
    check(localeHasKey(key), key + " exists in all ten locale catalogs", key);
}

/* ── 8. run the shipped inline script: focus restore + one activation ───── */
const inline = (html.match(/<script>([\s\S]*?)<\/script>/g) || [])
    .map((tag) => tag.replace(/^<script>/, "").replace(/<\/script>$/, ""))
    .find((source) => source.indexOf("products-new-btn") !== -1);
check(!!inline, "the catalog ships its inline create/modal script");

const document = createDocument();
if (typeof document.addEventListener !== "function") {
    document.addEventListener = function () {};
}
const body = document.body;
const modal = document.createElement("div");
modal.id = "products-modal";
modal.className = "products-modal";
body.appendChild(modal);
const trigger = document.createElement("button");
trigger.id = "products-new-btn";
body.appendChild(trigger);
const catalogView = document.createElement("div");
catalogView.id = "products-catalog-view";
catalogView.className = "products-view active";
const servicesView = document.createElement("div");
servicesView.id = "products-services-view";
servicesView.className = "products-view";
body.appendChild(catalogView);
body.appendChild(servicesView);
const tabCatalog = document.createElement("button");
tabCatalog.className = "products-tab active";
tabCatalog.setAttribute("data-view", "catalog");
const tabServices = document.createElement("button");
tabServices.className = "products-tab";
tabServices.setAttribute("data-view", "services");
body.appendChild(tabCatalog);
body.appendChild(tabServices);

let ajaxCalls = 0;
const sandbox = {
    console,
    document,
    Promise,
    URLSearchParams,
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    htmx: {
        ajax: function () {
            ajaxCalls += 1;
            return Promise.resolve();
        },
    },
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(inline, sandbox, "products.html");

check(typeof sandbox.openProductsModal === "function", "openProductsModal is exported");
check(typeof sandbox.closeProductsModal === "function", "closeProductsModal is exported");

tabServices.click();
check(tabServices.classList.contains("active") && !tabCatalog.classList.contains("active"),
    "clicking a mode tab selects exactly that tab");

trigger.click();
const tick = () => new Promise((resolve) => setImmediate(resolve));
Promise.resolve()
    .then(tick)
    .then(tick)
    .then(() => {
        check(modal.classList.contains("open"), "New Product opens the form after one click");
        check(ajaxCalls === 1, "one click issues exactly one form request", ajaxCalls);

        sandbox.closeProductsModal();
        check(!modal.classList.contains("open"), "Cancel closes the form");
        check(document.activeElement === trigger,
            "Cancel returns focus to the control that opened the form");
        check(tabServices.classList.contains("active") && !tabCatalog.classList.contains("active"),
            "closing the form leaves the selected tab untouched");

        sandbox.closeProductsModal();
        check(!modal.classList.contains("open"), "closing an already closed form is a no-op");

        console.log("SKIP issue_3953_products_catalog_window_offline: the 550/768/374px pixel " +
            "bounds are UAT-only; run them over CDP with Chrome/Firefox + Python.");
        console.log(`issue_3953_products_catalog_window_offline: ${passed} passed, ${failed} failed`);
        process.exit(failed === 0 ? 0 : 1);
    });
