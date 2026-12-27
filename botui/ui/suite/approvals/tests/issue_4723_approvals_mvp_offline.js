/* #4723 offline regression: deterministic approvals fixture, admin route,
 * browser fixture action, route-step validation, delegate labels and locale
 * parity. Run with:
 *   node botui/ui/suite/approvals/tests/issue_4723_approvals_mvp_offline.js */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = [
    "approvals-fixture-load",
    "approvals-fixture-ready",
    "approvals-fixture-forbidden",
    "approvals-fixture-failed",
    "approvals-field-delegate-to",
    "approvals-action-delegate",
    "approvals-delegate-done",
    "approvals-error-route"
];

function parseFtl(rel) {
    const map = Object.create(null);
    const order = [];
    read(rel).split(/\r?\n/).forEach((line, index) => {
        if (!line || line.charAt(0) === "#") return;
        const match = /^([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
        if (!match) return;
        assert.ok(!map[match[1]], `${rel} duplicate key ${match[1]} at line ${index + 1}`);
        assert.ok(String(match[2]).trim().length > 0, `${rel} blank value for ${match[1]}`);
        map[match[1]] = match[2];
        order.push(match[1]);
    });
    return { map, order };
}

function testSources() {
    const mod = read("botserver/crates/botconsent/src/approvals/fixtures/mod.rs");
    const records = read("botserver/crates/botconsent/src/approvals/fixtures/records.rs");
    const data = read("botserver/crates/botconsent/src/approvals/fixtures/data.rs");
    const fixtureApi = read("botserver/crates/botconsent/src/approvals/fixture_api.rs");
    const api = read("botserver/crates/botconsent/src/approvals/api.rs");
    const html = read("botui/ui/suite/approvals/approvals.html");
    const events = read("botui/ui/suite/approvals/modules/04_events.js");
    const render = read("botui/ui/suite/approvals/modules/03_render.js");
    const state = read("botui/ui/suite/approvals/modules/01_state.js");
    const fixtureUi = read("botui/ui/suite/approvals/modules/10_fixture.js");
    const clientApi = read("botui/ui/suite/approvals/modules/02_api.js");
    const book = read("botbook/src/07-user-interface/apps/approvals.md");

    assert.ok(mod.includes("SAMPLE_TENANT_ID") && mod.includes("SAMPLE_BRANCH_ID"),
        "fixture constants cover the sample tenant and branch");
    assert.ok(mod.includes('format!("gb-sample:{branch}:approvals:{key}")'),
        "fixture ids are deterministic and branch scoped");
    assert.ok(mod.includes("pub fn seed_fixture") && mod.includes("contains_key"),
        "fixture seeding is idempotent and skips existing records");
    assert.ok(records.includes("sign_decision") && data.includes("PublishedArtifact"),
        "fixture trails are signed and include a published artifact");
    for (const key of ["draft", "in-review", "awaiting-signature", "signed", "published", "invalidated"]) {
        assert.ok(data.includes(`key: "${key}"`), `fixture covers ${key}`);
    }
    assert.ok(fixtureApi.includes("/api/approvals/fixture") || api.includes("/api/approvals/fixture"),
        "fixture route is registered");
    assert.ok(fixtureApi.includes("ensure_sample_fixture") && api.includes("ensure_sample_fixture"),
        "sample tenant queue reads seed the fixture automatically");
    assert.ok(fixtureApi.includes("caller_is_admin") && fixtureApi.includes("StatusCode::FORBIDDEN"),
        "explicit fixture route is administrator gated");

    assert.ok(html.includes('id="apprFixture"') && html.includes("approvals-fixture-load"),
        "header exposes the localized fixture action");
    assert.ok(html.includes("modules/10_fixture.js"), "page loads the fixture module");
    assert.ok(html.includes('data-i18n="approvals-field-delegate-to"')
        && html.includes('data-i18n="approvals-action-delegate"'),
    "delegate form uses dedicated labels instead of owner/create labels");
    assert.ok(events.includes("approvals-error-route") && events.includes("if (!steps.length)"),
        "route builder requires at least one assignee");
    assert.ok(events.includes('value("apprCfo")') && !events.includes('approvers: [value("apprCfo")]'),
        "blank approver/signer fields are not added as empty route steps");
    assert.ok(events.includes("approvals-delegate-done"), "delegate result is localized");
    assert.ok(render.includes('data-action="verify"\' + (pending ? " disabled" : "")'),
        "verify stays available for published and invalidated audit trails");
    assert.ok(clientApi.includes("/api/approvals/fixture") && clientApi.includes("seedFixture"),
        "API wrapper exposes seedFixture");
    assert.ok(fixtureUi.includes("A.api.seedFixture"),
        "fixture UI calls the seedFixture wrapper");
    assert.ok(fixtureUi.includes("approvals-fixture-ready") && fixtureUi.includes("approvals-fixture-forbidden"),
        "fixture UI reports ready and forbidden states");
    assert.ok(book.includes("Sample fixture and browser fixture")
        && book.includes("POST /api/approvals/fixture"),
    "botbook documents the fixture and route");

    const en = parseFtl("botlib/locales/en/ui-approvals.ftl");
    for (const key of NEW_KEYS) assert.ok(en.map[key], `English catalog has ${key}`);
    assert.ok(state.includes("approvals-fixture-load") && state.includes("approvals-error-route"),
        "JS fallback strings include the new keys");
    for (const locale of LOCALES) {
        const parsed = parseFtl(`botlib/locales/${locale}/ui-approvals.ftl`);
        assert.deepStrictEqual(parsed.order.slice().sort(), en.order.slice().sort(),
            `locale key set matches English: ${locale}`);
        for (const key of NEW_KEYS) assert.ok(parsed.map[key], `${locale} catalog has ${key}`);
    }
}

async function testFixtureUi() {
    const source = read("botui/ui/suite/approvals/modules/10_fixture.js");
    const calls = [];
    const statuses = [];
    function harness(search, app) {
        const listeners = {};
        const button = {
            disabled: false,
            dataset: {},
            attributes: {},
            setAttribute(name, value) { this.attributes[name] = String(value); },
            removeAttribute(name) { delete this.attributes[name]; },
            addEventListener(event, handler) { listeners[event] = handler; }
        };
        const window = { location: { search }, __gbAppParams__: null };
        window.GBApprovals = app;
        const document = {
            readyState: "complete",
            getElementById(id) { return id === "apprFixture" ? button : null; },
            addEventListener() {}
        };
        vm.runInNewContext(source, { window, document, console, Promise, setTimeout });
        return { button, listeners };
    }
    const app = {
        api: {
            seedFixture: async () => {
                calls.push("seed");
                return { fixture: "approvals-mvp-v1", inserted: 6, skipped: 0 };
            }
        },
        events: { refresh: async () => { calls.push("refresh"); } },
        setStatus: (message, isError) => statuses.push([message, isError]),
        t: (key, fallback) => fallback,
        format: (key, fallback, params) => `${key}:${JSON.stringify(params || {})}`
    };
    const ready = harness("?fixture=1", app);
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.deepStrictEqual(calls, ["seed", "refresh"], "fixture mode seeds then refreshes");
    assert.ok(statuses.some((entry) => entry[0] === "Sample approvals are ready." && entry[1] === false),
        "fixture mode reports the localized ready state");
    assert.strictEqual(ready.button.disabled, false, "fixture button is restored");

    // A second page uses the header button and reports a denied admin state.
    const denied = Object.assign({}, app, {
        api: {
            seedFixture: async () => {
                const error = new Error("forbidden");
                error.status = 403;
                throw error;
            }
        }
    });
    const clicked = harness("", denied);
    assert.strictEqual(typeof clicked.listeners.click, "function", "header fixture button is bound");
    clicked.listeners.click({ preventDefault() {} });
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.ok(statuses.some((entry) =>
        entry[0] === "Administrator access is required to load the sample fixture." && entry[1] === true),
    "denied fixture load reports the localized forbidden state");
}

(async () => {
    testSources();
    await testFixtureUi();
    console.log("issue 4723 approvals MVP offline checks: PASS");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
