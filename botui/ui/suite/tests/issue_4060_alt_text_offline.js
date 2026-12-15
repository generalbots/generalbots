#!/usr/bin/env node
"use strict";

// #4060 — offline contract for reviewed alternative text.
//
// The draft is a suggestion bound to one file: a person edits it, retries keep
// the edit, a delayed answer never replaces manual text, and copying reads only
// the reviewed textarea. When the caption backend is missing or fails, the same
// textarea stays usable. Every new message ships in all ten catalogs.
//
// Run: node botui/ui/suite/tests/issue_4060_alt_text_offline.js

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
    "botui/ui/suite/vision/modules/23_alt_text.js",
    "botui/ui/suite/vision/modules/23b_alt_text_view.js",
];
const HTML = "botui/ui/suite/vision/vision.html";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const LOCALE_FILE = (locale) => `botlib/locales/${locale}/suite-apps-extra.ftl`;

function read(relative) {
    return fs.readFileSync(path.join(ROOT, relative), "utf8");
}

class FakeFormData {
    constructor() { this.entries = []; }
    append(name, value, filename) { this.entries.push({ name, value, filename }); }
    get(name) {
        const entry = this.entries.find((item) => item.name === name);
        return entry ? entry.value : null;
    }
}

function makeEnv(describe) {
    const calls = [];
    const clipboard = [];
    const sandbox = {
        console,
        FormData: FakeFormData,
        Promise,
        JSON,
        Object,
        Array,
        String,
        Number,
        gbT: (key, fallback, params) => {
            let text = fallback === undefined ? key : String(fallback);
            Object.keys(params || {}).forEach((name) => {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        },
        fetch: () => Promise.reject(new Error("network forbidden in this test")),
    };
    sandbox.window = sandbox;
    MODULES.forEach((relative) => {
        vm.runInContext(read(relative), vm.createContext(sandbox), { filename: relative });
    });
    const alt = sandbox.GBVisionAltText;
    function controller(options) {
        const opts = options || {};
        return alt.createController({
            purpose: "product-listing",
            describe: opts.describe || ((file, config) => {
                calls.push({ file, config, form: alt.buildFormData(file, config) });
                return typeof describe === "function"
                    ? describe(file, config)
                    : Promise.resolve({ description: "A green mug with a handle on the left.", backend: "fixture" });
            }),
            clipboard: (text) => { clipboard.push(text); return Promise.resolve(); },
        });
    }
    return { alt, calls, clipboard, controller };
}

const FILE_A = { name: "catalog-mug.png", size: 2048, type: "image/png" };
const FILE_B = { name: "catalog-kettle.png", size: 4096, type: "image/png" };
const EDITED = "Blue mug with its handle on the left";

async function testSuggestReviewAndCopy() {
    const env = makeEnv();
    const controller = env.controller();
    assert.strictEqual(controller.providerCalls(), 0, "mounting the panel must not call the provider");
    controller.setFile(FILE_A);
    assert.strictEqual(controller.providerCalls(), 0, "selecting a file must not call the provider by itself");

    const drafted = await controller.suggest();
    assert.strictEqual(drafted.status, "ready");
    assert.strictEqual(drafted.text, "A green mug with a handle on the left.");
    assert.strictEqual(controller.providerCalls(), 1, "one explicit describe action means one provider call");

    controller.setText(EDITED);
    const copied = await controller.copy();
    assert.strictEqual(copied.ok, true);
    assert.strictEqual(env.clipboard[env.clipboard.length - 1], EDITED,
        "the clipboard must contain the reviewed wording only");
    assert.strictEqual(controller.providerCalls(), 1);

    const call = env.calls[0];
    assert.strictEqual(call.form.get("file"), FILE_A, "the request carries the selected file");
    assert.ok(/one short sentence/i.test(call.form.get("prompt")), "concise style shapes the prompt");
    assert.ok(/product listing/i.test(call.form.get("prompt")), "the purpose shapes the prompt");
    assert.strictEqual(call.form.get("prompt").indexOf(FILE_A.name), -1,
        "the filename never leaks into the prompt shown or copied");
    assert.strictEqual(call.form.entries.length, 2, "only the file and prompt are sent");

    const opened = env.alt.open({ file: FILE_A, autoSuggest: false });
    assert.strictEqual(opened.controller.providerCalls(), 0,
        "opening the panel is not a describe request");
    assert.ok(opened.render().indexOf('id="visionAltText"') !== -1);
    assert.ok(opened.render().indexOf('id="visionAltDecorative"') !== -1);
}

async function testFailedRetryKeepsTheEdit() {
    const env = makeEnv(() => Promise.reject(new Error("caption backend offline")));
    const controller = env.controller();
    controller.setFile(FILE_A);
    const first = await controller.suggest();
    assert.strictEqual(first.status, "failed");
    assert.strictEqual(first.text, "", "nothing is invented when the backend fails");

    controller.setText(EDITED);
    const retry = await controller.suggest();
    assert.strictEqual(retry.status, "failed");
    assert.strictEqual(retry.text, EDITED, "a failed retry keeps the human wording");
    assert.strictEqual(controller.providerCalls(), 2);
    const copied = await controller.copy();
    assert.strictEqual(copied.text, EDITED, "manual writing stays copyable without the backend");
}

async function testDelayedDraftNeverReplacesManualText() {
    let resolvePending;
    const env = makeEnv(() => new Promise((resolve) => { resolvePending = resolve; }));
    const controller = env.controller();
    controller.setFile(FILE_A);
    const pending = controller.suggest();
    controller.setText(EDITED);

    resolvePending({ description: "A green mug.", backend: "fixture" });
    const settled = await pending;
    assert.strictEqual(settled.text, EDITED, "a delayed result must not replace manual text");
    assert.strictEqual(settled.status, "compare", "the reviewer is offered a comparison instead");
    assert.strictEqual(settled.pending, "A green mug.");

    controller.setText("Blue mug, handle on the left.");
    const kept = controller.keepMine();
    assert.strictEqual(kept.text, "Blue mug, handle on the left.");
    assert.strictEqual(kept.pending, "", "keeping the edit drops the offered draft");

    const applied = controller.useSuggestion();
    assert.strictEqual(applied.text, "Blue mug, handle on the left.",
        "nothing is applied after the reviewer declines");
}

async function testRetryAfterManualEditOffersComparison() {
    const env = makeEnv();
    const controller = env.controller();
    controller.setFile(FILE_A);
    controller.setText(EDITED);
    const retried = await controller.suggest();
    assert.strictEqual(retried.text, EDITED);
    assert.strictEqual(retried.status, "compare");
    const applied = controller.useSuggestion();
    assert.strictEqual(applied.text, "A green mug with a handle on the left.", "use the draft is explicit");
    assert.strictEqual(controller.snapshot().manual, false);
}

async function testSourceChangeDiscardsPendingDraft() {
    let resolvePending;
    const env = makeEnv(() => new Promise((resolve) => { resolvePending = resolve; }));
    const controller = env.controller();
    controller.setFile(FILE_A);
    const pending = controller.suggest();
    controller.setFile(FILE_B);
    resolvePending({ description: "A green mug.", backend: "fixture" });
    const settled = await pending;
    assert.strictEqual(settled.status, "stale");
    assert.strictEqual(settled.text, "", "a draft for a replaced image is discarded");
    assert.strictEqual(settled.file, FILE_B);
}

async function testDecorativeIsAnExplicitDecision() {
    const env = makeEnv();
    const controller = env.controller();
    controller.setFile(FILE_A);
    const drafted = await controller.suggest();
    controller.setText(drafted.text);
    const off = controller.setDecorative(true);
    assert.strictEqual(off.status, "decorative");

    const skipped = await controller.suggest();
    assert.strictEqual(skipped.status, "decorative", "a decorative image is never described");
    assert.strictEqual(controller.providerCalls(), 1, "no extra provider call for a decorative image");

    const copied = await controller.copy();
    assert.strictEqual(copied.ok, true);
    assert.strictEqual(copied.decorative, true);
    assert.strictEqual(env.clipboard[env.clipboard.length - 1], "",
        "a decorative image copies an intentionally empty value");

    controller.setDecorative(false);
    const restored = await controller.copy();
    assert.strictEqual(restored.text, "A green mug with a handle on the left.");
}

async function testUnavailableLanguageIsAnnounced() {
    const env = makeEnv();
    const controller = env.controller();
    controller.setFile(FILE_A);
    const unsupported = controller.setLanguage("pt-BR");
    assert.strictEqual(unsupported.languageSupported, false);
    const result = await controller.suggest();
    assert.strictEqual(result.status, "language-unavailable");
    assert.strictEqual(controller.providerCalls(), 0, "an unavailable language never reaches the provider");
    assert.ok(result.status === "language-unavailable");
    assert.strictEqual(env.alt.languageSupported("en"), true);
    assert.strictEqual(env.alt.languageSupported("pt-BR"), false, "the selector tells the truth");
}

async function testDraftCleaningAndEscaping() {
    const env = makeEnv();
    assert.strictEqual(env.alt.clean('  "Blue   mug"\n'), "Blue mug");
    assert.strictEqual(env.alt.clean("\u201cBlue mug\u201d "), "Blue mug");
    assert.strictEqual(
        JSON.stringify(env.alt.readDescription({ description: "  A photo\n of a mug. ", backend: "botmodels" })),
        JSON.stringify({ text: "A photo of a mug.", backend: "botmodels" }));
    assert.strictEqual(env.alt.readDescription({ backend: "botmodels" }), null);
    assert.strictEqual(env.alt.readDescription(null), null);

    const controller = env.controller();
    controller.setFile(FILE_A);
    controller.setText('<img src=x onerror="alert(1)">');
    const html = env.alt.render(controller);
    assert.ok(html.indexOf("<img src=x") === -1, "the draft is escaped");
    assert.ok(html.indexOf("&lt;img src=x") !== -1);
    assert.ok(html.indexOf('id="visionAltText"') !== -1);
    assert.ok(html.indexOf('role="status" aria-live="polite"') !== -1, "state changes are announced");
    assert.ok(html.indexOf("visionAltHint") !== -1, "the textarea points at the guidance");
    assert.ok(html.indexOf('id="visionAltDecorative"') !== -1);
}

function testCatalogs() {
    const moduleSource = MODULES.map(read).join("\n");
    const keys = Array.from(new Set((moduleSource.match(/t\("(vision-alt-[\w-]+)"/g) || [])
        .map((entry) => entry.slice(3, -1)))).sort();
    assert.ok(keys.length >= 25, "the module should ship a full message set, found " + keys.length);

    LOCALES.forEach((locale) => {
        const source = read(LOCALE_FILE(locale));
        const entries = new Map();
        source.split(/\r?\n/).forEach((line) => {
            const match = /^([A-Za-z][\w-]*)\s*=\s*(.+)$/.exec(line);
            if (match) entries.set(match[1], match[2].trim());
        });
        keys.forEach((key) => {
            assert.ok(entries.has(key), locale + " is missing " + key);
            assert.ok(entries.get(key).length > 0, locale + " has an empty value for " + key);
        });
        assert.ok(/vision-alt-tab/.test(source), locale + " needs the tab label");
        const long = entries.get("vision-alt-tab");
        assert.ok(long.length >= 5, locale + " tab label is unexpectedly short: " + long);
    });
    const html = read(HTML);
    assert.ok(html.indexOf('data-tab="describe"') !== -1, "the action is a tab in Vision");
    assert.ok(html.indexOf('data-i18n="vision-alt-tab"') !== -1, "the tab label comes from the catalog");
    assert.ok(html.indexOf("23_alt_text.js") !== -1, "the alt-text module is loaded");
}

(async function run() {
    const tests = [
        ["suggest, review and copy only the wording", testSuggestReviewAndCopy],
        ["failed retry keeps the edit and manual fallback", testFailedRetryKeepsTheEdit],
        ["delayed draft never replaces manual text", testDelayedDraftNeverReplacesManualText],
        ["retry after a manual edit offers a comparison", testRetryAfterManualEditOffersComparison],
        ["source change discards the pending draft", testSourceChangeDiscardsPendingDraft],
        ["decorative is an explicit empty decision", testDecorativeIsAnExplicitDecision],
        ["unavailable language is announced", testUnavailableLanguageIsAnnounced],
        ["cleaning, escaping and announcements", testDraftCleaningAndEscaping],
        ["all ten catalogs carry every new key", testCatalogs],
    ];
    let passed = 0;
    for (const [name, fn] of tests) {
        try {
            await fn();
            passed += 1;
            console.log("  \u2713 " + name);
        } catch (error) {
            console.log("  \u2717 " + name + " \u2014 " + error.message);
            process.exitCode = 1;
        }
    }
    console.log("\nTotal: " + tests.length + "  Pass: " + passed + "  Fail: " + (tests.length - passed));
})();
