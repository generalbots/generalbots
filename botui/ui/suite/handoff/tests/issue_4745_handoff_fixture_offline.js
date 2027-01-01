/* #4745 offline regression: deterministic Handoff sample fixture + browser fixture UI. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

function check(condition, label) {
    assert.ok(condition, label);
}

(async () => {
    const sample = read("botserver/crates/bothandoff/src/sample/mod.rs");
    const seed = read("botserver/crates/bothandoff/src/sample/seed.rs");
    const data = read("botserver/crates/bothandoff/src/sample/data.rs");
    const fixture = read("botserver/crates/bothandoff/src/handlers/fixture.rs");
    const storage = read("botserver/crates/bothandoff/src/storage.rs");
    const routes = read("botserver/crates/bothandoff/src/routes.rs");
    const html = read("botui/ui/suite/handoff/handoff.html");
    const ui = read("botui/ui/suite/handoff/modules/08_fixture.js");

    check(sample.includes("SAMPLE_BRANCH_ID") && sample.includes("ensure_sample_fixture"),
        "sample fixture is scoped to the dedicated sample branch");
    check(sample.includes("conn.transaction(") && !sample.includes("any_user(")
        && sample.includes("(SAMPLE_BRANCH_ID, SAMPLE_BOT_ID, SAMPLE_USER_ID)"),
        "sample chats require the dedicated identities and one transaction");
    check(fixture.includes("actor.branch_id != sample::SAMPLE_BRANCH_ID")
        && fixture.includes("b.org_id = uo.org_id") && fixture.includes("b.id = $3"),
        "manual fixture rejects other branches and checks the matching organization");
    check(sample.includes("seed_fixture_for_branch") && sample.includes("resolve_context"),
        "fixture resolves a real bot/user for chat sessions");
    check(seed.includes("ON CONFLICT (id) DO NOTHING") && seed.includes("message_history")
        && seed.includes("user_sessions") && seed.includes("conversation_ratings"),
        "fixture seeds encrypted chat context, queue, transcripts and CSAT idempotently");
    check(data.includes("agent-alice") && data.includes("queue-waiting-billing")
        && data.includes("queue-active-vip") && data.includes("transferred"),
        "seed data includes agents, waiting+active handoffs and a transfer event");
    check(fixture.includes("require_admin") && fixture.includes("seed_fixture_for_branch"),
        "explicit fixture endpoint is admin gated and branch scoped");
    check(storage.includes("ensure_sample_fixture") && routes.includes("/api/handoff/fixture"),
        "sample tenant auto-seeds and fixture route is registered");
    check(html.includes("data-handoff-fixture") && html.includes("08_fixture.js"),
        "the Handoff page exposes the localized fixture action");
    check(ui.includes("/api/handoff/fixture") && ui.includes("handoff-fixture-ready")
        && ui.includes("handoff-fixture-forbidden"), "fixture UI calls the route and reports states");

    for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
        const catalog = read(`botlib/locales/${locale}/handoff.ftl`);
        for (const key of ["handoff-fixture-load", "handoff-fixture-ready",
            "handoff-fixture-forbidden", "handoff-fixture-failed"]) {
            check(catalog.includes(`${key} = `), `${locale} catalog has ${key}`);
        }
    }

    const calls = [];
    const feedback = [];
    let clickHandler = null;
    const button = { disabled: false };
    const app = {
        api: async (url, options) => {
            calls.push(["api", url, options && options.method]);
        },
        loadAll: async () => { calls.push(["loadAll"]); },
        showFeedback: (message, type) => feedback.push([message, type]),
        t: (key, fallback, params) => String(fallback).replace("{error}", (params && params.error) || "")
    };
    const document = {
        readyState: "complete",
        addEventListener: (event, handler) => { if (event === "click") clickHandler = handler; },
        querySelector: () => button
    };
    const window = { location: { search: "?fixture=1" }, __gbAppParams__: null, HandoffApp: app };
    const sandbox = { window, document, console, setTimeout };
    vm.runInNewContext(ui, sandbox);
    await new Promise((resolve) => setTimeout(resolve, 10));
    check(calls.some((call) => call[0] === "api" && call[1] === "/api/handoff/fixture" && call[2] === "POST"),
        "fixture mode posts to the fixture route");
    check(calls.some((call) => call[0] === "loadAll"), "fixture mode reloads the console data");
    check(feedback.some((entry) => entry[0] === "Sample handoff data is ready." && entry[1] === "success"),
        "fixture mode reports the localized ready state");
    check(button.disabled === false, "fixture button is restored after completion");
    check(typeof clickHandler === "function" && typeof app.loadFixture === "function",
        "fixture button click handler is bound");
    console.log("issue 4745 handoff fixture offline checks passed");
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
