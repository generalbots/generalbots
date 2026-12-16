#!/usr/bin/env node
"use strict";

/*
 * #3892 — the Mail Rules dialog invented two enabled rules whenever the
 * lookup returned no rows or failed. Both cases reached the same sample HTML,
 * so the list lied about the mailbox and showed active switches nobody saved.
 *
 * This regression boots the shipped shared state renderer with the real
 * #rules-list markup from mail.html and checks the two wire-level outcomes:
 *   1. an empty 200 leaves the list empty: localized empty state, no switches;
 *   2. a failed 5xx paints the localized error and a working retry;
 *   3. one stored rule is rendered once and suppresses the empty state;
 *   4. the handler no longer contains the sample rules and returns 5xx on
 *      database or task failure;
 *   5. the new keys exist in all ten locale catalogs and both rule dialogs
 *      wire them.
 *
 * No server, database, browser or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3892_mail_rules_empty_error_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "..", "..", "..");
const MAIL_HTML = fs.readFileSync(path.join(SUITE, "mail", "mail.html"), "utf8");
const MAIL_PARTIAL = fs.readFileSync(
    path.join(SUITE, "mail", "partials", "06_dialogs.html"), "utf8");
const GB_STATES = fs.readFileSync(path.join(SUITE, "js", "gb-states.js"), "utf8");
const HANDLER = fs.readFileSync(path.join(REPO, "botserver", "crates", "botemail",
    "src", "handlers", "htmx", "list_templates_htmx.rs"), "utf8");

const LANGS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function openingTag(source) {
    const match = /<div\s+class="rules-list"[\s\S]*?>/.exec(source);
    assert(match, "the rules list markup is missing");
    return match[0];
}

function boot() {
    const document = mini.createDocument();
    const stage = document.createElement("div");
    stage.innerHTML = openingTag(MAIL_HTML) + "</div>";
    document.body.appendChild(stage);
    const host = document.getElementById("rules-list");
    assert(host, "the rules list host was not parsed");
    host.innerHTML = "";

    const triggers = [];
    const sandbox = {
        document: document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout: setTimeout,
        clearTimeout: clearTimeout,
        gbT: function (key, fallback) {
            return fallback === undefined || fallback === null
                ? String(key || "")
                : String(fallback);
        },
        htmx: {
            trigger: function (node, name) {
                triggers.push({ node: node, name: name });
            },
        },
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(GB_STATES, sandbox, { filename: "js/gb-states.js" });
    return { document: document, host: host, triggers: triggers, context: sandbox };
}

function htmx(document, type, host) {
    document.dispatchEvent({
        type: type,
        detail: { target: host, elt: host },
    });
}

function block(host, kind) {
    const node = host.querySelector("[data-gb-states-block]");
    assert(node, "no shared state block was rendered");
    assert(node.getAttribute("data-gb-states-block") === kind,
        "expected the " + kind + " state, got " + node.getAttribute("data-gb-states-block"));
    return node;
}

function text(node, selector) {
    const found = node.querySelector(selector);
    assert(found, "missing " + selector);
    return found.textContent.trim();
}

const results = { pass: 0, fail: 0 };
const pending = [];

function test(name, fn) {
    pending.push((async function () {
        try {
            await fn();
            results.pass += 1;
            console.log("[PASS] " + name);
        } catch (error) {
            results.fail += 1;
            console.log("[FAIL] " + name + " :: " +
                (error && error.message ? error.message : error));
        }
    })());
}

test("empty 200 shows the localized empty state with zero switches", function () {
    const app = boot();
    app.host.innerHTML = "";
    htmx(app.document, "htmx:afterSwap", app.host);

    const state = block(app.host, "empty");
    assert(state.getAttribute("role") === "status", "empty state is not a status region");
    assert(state.getAttribute("aria-live") === "polite", "empty state is not polite");
    assert(text(state, ".empty-state-title") === "No rules yet",
        "empty title is not the localized Mail rules title");
    assert(text(state, ".empty-state-action") === "Create a rule",
        "empty state does not offer creating a rule");
    assert(app.host.querySelectorAll("input").length === 0,
        "an empty mailbox still rendered a switch");
    assert(app.host.textContent.indexOf("Auto-archive newsletters") === -1,
        "the invented Auto-archive rule is still displayed");
    assert(app.host.textContent.indexOf("Label work emails") === -1,
        "the invented Label work rule is still displayed");
});

test("failed 5xx shows the localized error and a working retry", function () {
    const app = boot();
    app.host.innerHTML = "";
    htmx(app.document, "htmx:beforeRequest", app.host);
    htmx(app.document, "htmx:responseError", app.host);

    const state = block(app.host, "error");
    assert(state.getAttribute("role") === "alert", "error state is not an alert");
    assert(state.getAttribute("aria-live") === "assertive", "error state is not assertive");
    assert(text(state, ".empty-state-title") === "Could not load your rules",
        "error title is not the localized Mail rules error");
    assert(text(state, ".empty-state-action") === "Try again",
        "error state does not offer retry");
    assert(app.host.querySelectorAll("input").length === 0,
        "a failed lookup rendered a switch");
    assert(app.host.textContent.indexOf("No rules yet") === -1,
        "a failed lookup claimed the mailbox is empty");

    state.querySelector(".empty-state-action").click();
    assert(app.triggers.length === 1 && app.triggers[0].name === "load",
        "retry did not re-issue the rules request");
    assert(block(app.host, "loading").getAttribute("aria-busy") === "true"
        || app.host.getAttribute("aria-busy") === "true",
        "retry did not paint a loading state");
});

test("one stored rule renders once and removes the empty state", function () {
    const app = boot();
    app.host.innerHTML =
        '<div class="rule-item" data-rule-id="11111111-1111-4111-8111-111111111111">' +
        '<div class="rule-header"><span class="rule-name">Vendor mail</span>' +
        '<label class="toggle-label"><input type="checkbox" class="rule-toggle" checked>' +
        '</label></div></div>';
    htmx(app.document, "htmx:afterSwap", app.host);

    assert(app.host.querySelectorAll(".rule-item").length === 1,
        "the returned rule was not rendered exactly once");
    assert(app.host.querySelectorAll(".rule-toggle").length === 1,
        "the returned rule did not keep its single switch");
    assert(app.host.querySelector(".rule-toggle").hasAttribute("checked"),
        "the stored enabled state was lost");
    assert(!app.host.querySelector("[data-gb-states-block]"),
        "the empty state was painted over a stored rule");
});

test("the handler no longer fabricates rules and reports failures as 5xx", function () {
    const start = HANDLER.indexOf("pub async fn list_rules_htmx");
    const end = HANDLER.indexOf("pub async fn update_rule_status");
    assert(start !== -1 && end > start, "list_rules_htmx was not found");
    const source = HANDLER.slice(start, end);

    assert(source.indexOf("Auto-archive newsletters") === -1,
        "the sample Auto-archive rule is still in the handler");
    assert(source.indexOf("Label work emails") === -1,
        "the sample Label work rule is still in the handler");
    assert(/if rules\.is_empty\(\)\s*\{\s*return axum::response::Html\(String::new\(\)\)(?:\.into_response\(\))?;/
        .test(source), "an empty lookup does not return an empty 200 body");
    assert(/Ok\(Err\(error\)\)\s*=>\s*\{[\s\S]*?StatusCode::INTERNAL_SERVER_ERROR/
        .test(source), "a database error does not return a 5xx");
    assert(/\n\s*Err\(error\)\s*=>\s*\{[\s\S]*?StatusCode::INTERNAL_SERVER_ERROR/
        .test(source), "a task failure does not return a 5xx");
});

test("both rule dialogs wire the empty and error keys", function () {
    [MAIL_HTML, MAIL_PARTIAL].forEach(function (source, index) {
        const tag = openingTag(source);
        assert(tag.indexOf('data-gb-states="list"') !== -1,
            "rules list " + index + " does not use the shared states");
        assert(tag.indexOf('data-gb-empty-title="mail-rules-empty-title"') !== -1,
            "rules list " + index + " is missing the empty title key");
        assert(tag.indexOf('data-gb-empty-action="mail-rules-empty-action"') !== -1,
            "rules list " + index + " is missing the create action key");
        assert(tag.indexOf('data-gb-error-title="mail-rules-error-title"') !== -1,
            "rules list " + index + " is missing the error title key");
        assert(tag.indexOf('data-gb-error-desc="mail-rules-error-desc"') !== -1,
            "rules list " + index + " is missing the error description key");
    });
});

test("the new keys exist in all ten locale catalogs", function () {
    LANGS.forEach(function (lang) {
        const catalog = fs.readFileSync(
            path.join(REPO, "botlib", "locales", lang, "email.ftl"), "utf8");
        ["mail-rules-error-title", "mail-rules-error-desc"].forEach(function (key) {
            const match = new RegExp("^" + key + " = (.+)$", "m").exec(catalog);
            assert(match && match[1].trim(), lang + "/email.ftl is missing " + key);
        });
    });
});

(async function main() {
    for (const item of pending) await item;
    console.log("issue #3892 mail rules empty/error offline: " +
        results.pass + " passed, " + results.fail + " failed");
    if (results.fail) process.exitCode = 1;
})();
