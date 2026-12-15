#!/usr/bin/env node
"use strict";

/*
 * #3943 — one shared inline-suggestion controller for every app surface:
 * kinds (chip/continuation/preview), one in-flight request per focused surface,
 * bounded input/output, per-user budget, error backoff, hidden-tab stop,
 * dismiss/retry/turn-off and a reversible undo entry. Also checks the shipped
 * entity-chat wiring, the identity-token CSS and all ten locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_3943_inline_suggestions_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/js/inline-suggestions.js";
const ENTITY = "botui/ui/suite/js/entity-chat.js";
const CSS = "botui/ui/suite/css/entity-chat.css";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
    "inline-suggestions-dismiss", "inline-suggestions-retry", "inline-suggestions-undo",
    "inline-suggestions-turn-off", "inline-suggestions-turn-on", "inline-suggestions-off",
    "inline-suggestions-applied", "inline-suggestions-undone", "inline-suggestions-wait"
];
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function makeWorld(opts) {
    const options = opts || {};
    const events = [];
    const store = Object.assign({}, options.store || {});
    const sandbox = {
        console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, Error,
        document: { hidden: !!options.hidden, documentElement: { lang: "en" } },
        localStorage: {
            getItem(key) { return store[key] == null ? null : store[key]; },
            setItem(key, value) { store[key] = String(value); }
        }
    };
    sandbox.window = sandbox;
    sandbox.CustomEvent = function (type, init) {
        this.type = type;
        this.detail = (init && init.detail) || {};
    };
    sandbox.dispatchEvent = function (event) { events.push(event); return true; };
    vm.createContext(sandbox);
    vm.runInContext(read(MODULE), sandbox, { filename: MODULE });
    assert(sandbox.GBInlineSuggestions, "the module exposes GBInlineSuggestions");
    return { sandbox, events, api: sandbox.GBInlineSuggestions, store };
}

const tests = [];
function test(name, run) { tests.push({ name, run }); }

/* ---- static contract --------------------------------------------------- */
test("the suite shell loads the shared controller before entity-chat", () => {
    const desktop = read("botui/ui/suite/desktop.html");
    const chat = read("botui/ui/suite/partials/chat.html");
    assert(desktop.indexOf("/suite/js/inline-suggestions.js") !== -1, "desktop loads the controller");
    assert(desktop.indexOf("/suite/js/inline-suggestions.js") < desktop.indexOf("/suite/js/entity-chat.js"),
        "desktop loads it before entity-chat");
    assert(chat.indexOf("/suite/js/inline-suggestions.js") !== -1, "the chat fragment loads it");
    assert(chat.indexOf("/suite/js/inline-suggestions.js") < chat.indexOf("/suite/js/entity-chat.js"),
        "the chat fragment loads it before entity-chat");
});

test("entity-chat uses the shared surface, controls and undo", () => {
    const source = read(ENTITY);
    for (const needle of [
        "GBInlineSuggestions", "createSurface", "surface.request",
        "inline-suggestions-turn-off", "inline-suggestions-retry",
        "inline-suggestions-undo", "recordUndo", "gb-contextual-suggestion-control",
        "data-suggestion-kind", "requestScope"
    ]) assert(source.indexOf(needle) !== -1, "entity-chat is missing " + needle);
    assert(source.indexOf("contextualActive.surface.cancel(\"superseded\")") !== -1,
        "a new activation cancels the previous surface");
});

test("the control row keeps identity tokens and a focus ring", () => {
    const css = read(CSS);
    const rule = /\.gb-contextual-suggestion-control\s*\{([^}]*)\}/.exec(css);
    assert(rule, "the shared control is styled");
    assert(/var\(--border, var\(--id-line\)\)/.test(rule[1]), "border uses the identity line token");
    assert(/var\(--id-radius-pill\)/.test(rule[1]), "radius uses the identity token");
    assert(/var\(--id-muted\)/.test(rule[1]), "inactive controls use the muted token");
    assert(/\.gb-contextual-suggestion-control:focus-visible/.test(css), "controls have a focus state");
    assert(/var\(--id-accent-soft\)/.test(css), "the hover state uses the accent token");
});

test("every copy key exists in all ten catalogs", () => {
    for (const locale of LOCALES) {
        const catalog = read("botlib/locales/" + locale + "/inline-suggestions.ftl");
        for (const key of KEYS) assert(catalog.includes(key + " = "), locale + " is missing " + key);
    }
});

/* ---- kinds, sanitizing and typed hints -------------------------------- */
test("one controller exposes chip, continuation and preview kinds", () => {
    const { api } = makeWorld();
    assert.deepStrictEqual(Object.keys(api.KINDS).sort(), ["chip", "continuation", "preview"]);
});

test("model text is sanitized and deduplicated", () => {
    const { api } = makeWorld();
    const values = api.normalizeSuggestions(
        ["  Expand <b>this</b>  ", "Expand b this /b", " Expand <b>this</b> ", "", "One more"], 6);
    assert.strictEqual(values.length, 2, "duplicates and empty values are dropped");
    assert.strictEqual(values[0], "Expand b this /b", "markup characters are removed");
    assert(values.every((value) => !/[<>\u0000-\u001f]/.test(value)), "no markup or control characters");
});

test("a typed hint only names a supported local affordance", () => {
    const { api } = makeWorld();
    assert.strictEqual(api.validateHint({ kind: "chip", text: "Short" }).text, "Short");
    assert.strictEqual(api.validateHint({ kind: "execute", text: "rm -rf" }), null);
    assert.strictEqual(api.validateHint({ kind: "chip", text: "x" }, ["continuation"]), null);
    assert.strictEqual(api.validateHint({ kind: "preview", text: "<b>x</b>" }).text, "b x /b");
});

/* ---- request limits ---------------------------------------------------- */
test("a second request supersedes the first on one surface", async () => {
    const { api } = makeWorld();
    const surface = api.createSurface({ id: "one", limits: { minIntervalMs: 0 } });
    let release;
    const first = surface.request({
        prompt: "first",
        provider: () => new Promise((resolve) => { release = resolve; })
    });
    const second = await surface.request({ prompt: "second", provider: () => "second text" });
    assert.strictEqual(second.status, "ok");
    assert.strictEqual(second.value, "second text");
    release("first text");
    assert.strictEqual((await first).status, "stale", "the superseded answer is discarded");
});

test("a second focused surface cancels the first surface", async () => {
    const { api } = makeWorld();
    const a = api.createSurface({ id: "a", limits: { minIntervalMs: 0 } });
    const b = api.createSurface({ id: "b", limits: { minIntervalMs: 0 } });
    let release;
    const first = a.request({
        prompt: "a",
        provider: () => new Promise((resolve) => { release = resolve; })
    });
    assert.strictEqual((await b.request({ prompt: "b", provider: () => "b" })).status, "ok");
    release("a");
    assert.strictEqual((await first).status, "stale");
});

test("two windows of the same app never share an in-flight answer", async () => {
    const { api } = makeWorld();
    const firstWindow = api.createSurface({ id: "entity-chat:docs", limits: { minIntervalMs: 0 } });
    const secondWindow = api.createSurface({ id: "entity-chat:docs", limits: { minIntervalMs: 0 } });
    let release;
    const first = firstWindow.request({
        prompt: "window one",
        provider: () => new Promise((resolve) => { release = resolve; })
    });
    const second = await secondWindow.request({ prompt: "window two", provider: () => ["two"] });
    assert.strictEqual(second.status, "ok");
    release(["one"]);
    assert.strictEqual((await first).status, "stale", "the older window's answer is discarded");
});

test("hidden tabs start no request", async () => {
    const world = makeWorld({ hidden: true });
    const surface = world.api.createSurface({ id: "hidden" });
    assert.strictEqual((await surface.request({ prompt: "x", provider: () => "x" })).status, "hidden");
});

test("the per-user budget stops and then recovers", async () => {
    const { api } = makeWorld();
    let now = 0;
    const surface = api.createSurface({
        id: "budget", now: () => now,
        limits: { minIntervalMs: 0, requestsPerMinute: 2, requestsPerSession: 10 }
    });
    assert.strictEqual((await surface.request({ prompt: "1", provider: () => "a" })).status, "ok");
    assert.strictEqual((await surface.request({ prompt: "2", provider: () => "b" })).status, "ok");
    assert.strictEqual((await surface.request({ prompt: "3", provider: () => "c" })).status, "budget");
    now = 60001;
    assert.strictEqual((await surface.request({ prompt: "4", provider: () => "d" })).status, "ok");
});

test("two app surfaces share the same per-user budget", async () => {
    const { api } = makeWorld();
    const limits = { minIntervalMs: 0, requestsPerMinute: 1 };
    const docs = api.createSurface({ id: "entity-chat:docs", user: "person-1", now: () => 0, limits });
    const sheet = api.createSurface({ id: "entity-chat:sheet", user: "person-1", now: () => 0, limits });
    assert.strictEqual((await docs.request({ prompt: "one", provider: () => "a" })).status, "ok");
    assert.strictEqual((await sheet.request({ prompt: "two", provider: () => "b" })).status, "budget");
});

test("a failed request backs off before trying again", async () => {
    const { api } = makeWorld();
    let now = 0;
    const surface = api.createSurface({
        id: "backoff", now: () => now,
        limits: { minIntervalMs: 0, backoffMs: 100, maxBackoffMs: 1000 }
    });
    const failed = await surface.request({ prompt: "x", provider: () => Promise.reject(new Error("no")) });
    assert.strictEqual(failed.status, "error");
    assert.strictEqual(surface.budget().failures, 1);
    assert.strictEqual((await surface.request({ prompt: "x", provider: () => "ok" })).status, "backoff");
    now = 101;
    assert.strictEqual((await surface.request({ prompt: "x", provider: () => "ok" })).status, "ok");
    assert.strictEqual(surface.budget().failures, 0, "a success resets the error count");
});

test("input and output stay bounded", async () => {
    const { api } = makeWorld();
    const surface = api.createSurface({
        id: "bounds", limits: { minIntervalMs: 0, maxInput: 240, maxOutput: 20 }
    });
    let seen = "";
    const result = await surface.request({
        prompt: "y".repeat(500),
        provider: (input) => { seen = input.text; return "z".repeat(500); }
    });
    assert.strictEqual(seen.length, 240, "the provider receives a bounded prefix");
    assert.strictEqual(result.value.length, 20, "the returned continuation is bounded");
});

test("list output is validated as typed suggestions, not free text", async () => {
    const { api } = makeWorld();
    const surface = api.createSurface({ id: "list", limits: { minIntervalMs: 0 } });
    const result = await surface.request({
        prompt: "context", format: "list",
        provider: () => [" one ", "one", "<b>two</b>", ""]
    });
    assert.strictEqual(result.status, "ok");
    assert.strictEqual(result.values.join("|"), "one|b two /b");
});

/* ---- controls, preference and undo ------------------------------------ */
test("turn off is one shared preference", async () => {
    const world = makeWorld();
    assert.strictEqual(world.api.isEnabled(), true);
    world.api.setEnabled(false, "test");
    assert.strictEqual(world.api.isEnabled(), false);
    assert.strictEqual(world.store["gb.inline-suggestions.enabled"], "0");
    const surface = world.api.createSurface({ id: "off" });
    assert.strictEqual((await surface.request({ prompt: "x", provider: () => "x" })).status, "disabled");
    world.api.setEnabled(true, "test");
    assert.strictEqual(world.store["gb.inline-suggestions.enabled"], "1");
});

test("applied edits are reversible once with one undo", () => {
    const { api } = makeWorld();
    const surface = api.createSurface({ id: "undo" });
    let value = "before";
    assert.strictEqual(surface.apply({
        apply() { value = "after"; },
        revert() { value = "before"; },
        label: "question"
    }), true);
    assert.strictEqual(value, "after");
    assert.strictEqual(surface.canUndo(), true);
    assert.strictEqual(surface.undo(), true);
    assert.strictEqual(value, "before");
    assert.strictEqual(surface.canUndo(), false, "the undo stack does not replay twice");
    assert.strictEqual(surface.undo(), false);
});

test("dismiss cancels and records no edit", () => {
    const { api } = makeWorld();
    const surface = api.createSurface({ id: "dismiss" });
    surface.request({ prompt: "x", provider: () => new Promise(() => {}) });
    assert.strictEqual(surface.isActive(), true);
    assert.strictEqual(surface.dismiss(), true);
    assert.strictEqual(surface.isActive(), false);
    assert.strictEqual(surface.canUndo(), false);
});

/* ---- privacy ----------------------------------------------------------- */
test("events carry counts and status, never prompt or output text", async () => {
    const world = makeWorld();
    const surface = world.api.createSurface({ id: "events", limits: { minIntervalMs: 0 } });
    await surface.request({ prompt: "private prompt text", provider: () => "private output text" });
    const serialized = JSON.stringify(world.events.map((event) => event.detail));
    assert(serialized.indexOf("private prompt text") === -1, "the prompt never leaves the surface");
    assert(serialized.indexOf("private output text") === -1, "the model output never leaves the surface");
    assert(serialized.indexOf("\"request\"") !== -1, "the request count/status is recorded");
    assert(world.events.some((event) => typeof event.detail.latencyMs === "number"),
        "latency is recorded without the request content");
});

/* ---- runner ------------------------------------------------------------ */
(async function main() {
    let passed = 0;
    for (const item of tests) {
        try {
            await item.run();
            passed += 1;
            console.log("[PASS] " + item.name);
        } catch (error) {
            console.error("[FAIL] " + item.name);
            throw error;
        }
    }
    console.log("issue #3943 offline: " + passed + " passed, 0 failed");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
