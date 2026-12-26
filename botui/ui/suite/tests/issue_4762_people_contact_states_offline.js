#!/usr/bin/env node
"use strict";
// #4762: execute the real Contacts module against deterministic fixture rows.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const source = "botui/ui/suite/people/modules/people-state/";

async function main() {
    let rows = [{ id: "sample-1", first_name: "Sample", last_name: "Alpha" }];
    let failed = false;
    let requests = 0;
    let pending;
    const checks = [];
    const button = { addEventListener(type, callback) { this[type] = callback; } };
    const host = { innerHTML: "", querySelector() { return button; } };
    const document = {
        cookie: "",
        getElementById(id) { return id === "contacts-list" ? host : null; },
    };
    const window = {};
    const context = vm.createContext({
        window, document, URLSearchParams, setTimeout, console: { error() {} },
        fetch: async () => {
            requests++;
            if (pending) { const wait = pending; pending = null; await wait; }
            if (failed) throw new Error("synthetic transport failure");
            return { ok: true, headers: { get: () => "application/json" }, json: async () => rows };
        },
    });
    for (const file of ["01_state_helpers.js", "02_contacts.js"]) {
        vm.runInContext(read(source + file), context, { filename: file });
    }
    const scope = window.__peopleScope;
    const render = () => scope.renderContacts(scope.applyLetter(scope.applyFilters(scope.state.contacts)));
    const check = (name, condition) => { assert.ok(condition, name); checks.push(name); };
    await scope.loadContacts();
    check("populated directory", host.innerHTML.includes("Sample Alpha"));

    scope.state.filters.name = "not found";
    render();
    check("no-match search, not first-use", host.innerHTML.includes("No contacts match your search") && !host.innerHTML.includes("Add your first contact"));
    scope.state.filters.name = "";
    render();
    check("clearing search restores contact", host.innerHTML.includes("Sample Alpha"));

    scope.state.activeLetter = "Z";
    render();
    check("no-match letter", host.innerHTML.includes("No contacts match the selected filter"));
    scope.state.activeLetter = "all";

    rows = [];
    scope.state.filters.company = "No such company";
    await scope.loadContacts();
    check("advanced server search zero rows", host.innerHTML.includes("No contacts match your search") && !host.innerHTML.includes("Add your first contact"));
    scope.state.filters.company = "";
    await scope.loadContacts();
    check("true empty directory offers first contact", host.innerHTML.includes("No contacts yet") && host.innerHTML.includes("Add your first contact"));

    failed = true;
    await scope.loadContacts();
    check("standalone load failure visible", host.innerHTML.includes("Contacts could not be loaded") && host.innerHTML.includes("Try again"));
    check("raw error not rendered", !host.innerHTML.includes("synthetic transport failure"));
    scope.state.filters.name = "term";
    render();
    check("filter input does not hide error", host.innerHTML.includes("Contacts could not be loaded"));
    scope.state.filters.name = "";
    failed = false;
    rows = [{ id: "sample-1", first_name: "Sample", last_name: "Alpha" }];
    const beforeRetry = requests;
    await button.click();
    check("retry fetches and restores populated directory", requests === beforeRetry + 1 && host.innerHTML.includes("Sample Alpha"));

    window.gbT = (key, fallback) => ({
        "contacts-empty-search": "Nenhum contato corresponde à sua pesquisa",
        "people-load-error-title": "Não foi possível carregar os contatos",
    }[key] || fallback);
    scope.state.filters.name = "not found";
    render();
    check("translated no-match message", host.innerHTML.includes("Nenhum contato corresponde à sua pesquisa"));
    failed = true;
    await scope.loadContacts();
    check("translated fallback error title", host.innerHTML.includes("Não foi possível carregar os contatos"));
    // A late request or filter action must not overwrite the newest load.
    failed = false;
    scope.state.filters.name = "";
    let release;
    pending = new Promise((resolve) => { release = resolve; });
    const delayed = scope.loadContacts();
    scope.state.filters.name = "no match while loading";
    render();
    check("loading state survives filter input", host.innerHTML.includes("Loading contacts") && !host.innerHTML.includes("No contacts match"));
    scope.state.filters.name = "";
    await scope.loadContacts();
    release();
    await delayed;
    check("late load leaves newest populated result", host.innerHTML.includes("Sample Alpha"));

    let skeletons = 0;
    let sharedRetry;
    window.gbStates = {
        skeleton() { skeletons++; },
        error(_host, spec) { sharedRetry = spec.retry; },
    };
    failed = true;
    await scope.loadContacts();
    check("desktop shared state service still used", skeletons === 1 && sharedRetry === scope.loadContacts);
    failed = false;
    await sharedRetry();
    check("desktop retry still restores results", skeletons === 2 && host.innerHTML.includes("Sample Alpha"));
    for (const locale of ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"]) {
        const ftl = read("botlib/locales/" + locale + "/contacts.ftl");
        for (const key of ["contacts-empty-search", "contacts-empty-filter", "people-load-error-title", "people-load-error-desc"]) {
            check(locale + ": existing " + key, ftl.includes(key + " = "));
        }
    }
    console.log("issue 4762 People contact states: " + checks.length + " checks PASS");
}
main().catch((error) => { console.error(error); process.exitCode = 1; });
