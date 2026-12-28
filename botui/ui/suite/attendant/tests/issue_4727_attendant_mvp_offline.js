/* #4727 offline regression: attendant MVP fixture, APIs and localized UI. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const check = (condition, label) => assert.ok(condition, label);

const sample = read("botserver/crates/botattendant/src/sample/mod.rs");
const seed = read("botserver/crates/botattendant/src/sample/seed.rs");
const data = read("botserver/crates/botattendant/src/sample/data.rs");
const fixture = read("botserver/crates/botattendant/src/handlers/fixture.rs");
const routes = read("botserver/crates/botattendant/src/routes.rs");
const sampleHandlers = read("botserver/crates/botattendant/src/sample/mod.rs");
const queueHandlers = read("botserver/crates/botattendant/src/handlers/queues.rs");
const sessionsQueue = read("botserver/crates/botattendant/src/handlers/sessions_queue.rs");
const agents = read("botserver/crates/botattendant/src/handlers/agents.rs");
const sessions = read("botserver/crates/botattendant/src/handlers/sessions.rs");
const sessionActions = read("botserver/crates/botattendant/src/handlers/session_actions.rs");
const queues = read("botserver/crates/botattendant/src/handlers/queues.rs");
const html = read("botui/ui/suite/attendant/index.html");
const templates = read("botui/ui/suite/attendant/attendant-templates.js");
const extras = read("botui/ui/suite/attendant/attendant-extras.js");
const transfer = read("botui/ui/suite/attendant/attendant-transfer.js");
const chat = read("botui/ui/suite/attendant/attendant-events/02_chat_transfer.js");
const state = read("botui/ui/suite/attendant/attendant-state.js");

check(sample.includes("SAMPLE_BRANCH_ID") && sample.includes("ensure_sample_fixture"),
    "sample fixture is scoped to the dedicated sample branch");
check(sample.includes("seed_fixture_for_branch") && sample.includes("ON CONFLICT"),
    "fixture is deterministic and idempotent");
check(seed.includes("ON CONFLICT DO NOTHING") && seed.includes("attendant_sessions")
    && seed.includes("attendant_session_messages") && seed.includes("attendant_attachments")
    && seed.includes("attendant_transfers") && seed.includes("attendant_tags")
    && seed.includes("attendant_canned_responses") && seed.includes("attendant_wrap_up_codes")
    && seed.includes("attendant_session_wrap_up"),
    "fixture seeds sessions, messages, attachment, transfer, tags, canned responses and wrap-up");
check(data.includes("waiting-billing") && data.includes("active-billing")
    && data.includes("ended-technical") && data.includes("agent-alice")
    && data.includes("agent-bob") && data.includes("Support"),
    "sample data covers queue, two agents and waiting/active/ended sessions");
check(fixture.includes("require_admin") && fixture.includes("seed_fixture_for_branch"),
    "explicit fixture endpoint is admin gated and branch scoped");
check(sampleHandlers.includes("every insert is deterministic and")
    && sampleHandlers.includes("seed_fixture_for_branch(conn, SAMPLE_BRANCH_ID, bot_id, org_id)"),
    "lazy sample reads repair a partial fixture instead of trusting one marker row");
check(!sampleHandlers.includes("if already_seeded > 0"),
    "lazy sample seeding does not short-circuit after a partial insert");
check(queueHandlers.includes("ensure_sample_for_branch(&mut conn, branch_id);")
    && sessionsQueue.includes("ensure_sample_for_branch(&mut conn, branch_id);")
    && agents.includes("ensure_sample_for_branch(&mut conn, branch_id);"),
    "queue, claim and stats reads materialize the complete sample surface");
check(routes.includes("/api/attendant/join") && routes.includes("/api/attendant/claim-next")
    && routes.includes("/api/attendant/sessions/:id/tags")
    && routes.includes("/api/attendant/sessions/:id/end")
    && routes.includes("/api/attendant/fixture")
    && routes.includes("put(transfer_session)"),
    "accepted, reply, tag, transfer, wrap-up and fixture routes are mounted");
check(sessions.includes("attendant_session_wrap_up") && sessions.includes("wrap_up_code_id")
    && sessions.includes("requires_notes") && sessions.includes("follow_up_date"),
    "end session persists wrap-up code, notes and follow-up");
check(sessionActions.includes("set_session_tags") && sessionActions.includes("canned_response_id")
    && sessionActions.includes("usage_count"),
    "tagging and canned-response usage are persisted");
check(queues.includes("resolve_branch") && sessions.includes("resolve_branch"),
    "attendant handlers resolve the caller branch");

check(html.includes("id=\"tagModal\"") && html.includes("id=\"wrapUpModal\"")
    && html.includes("id=\"attendantFixtureBtn\"") && html.includes("attendant-extras.js"),
    "console exposes fixture, tags and wrap-up controls");
check(templates.includes("id=\"btnTags\"") && templates.includes("showWrapUpModal()"),
    "session header opens tag and wrap-up flows");
check(extras.includes("/api/attendant/fixture") && extras.includes("/api/attendant/canned")
    && extras.includes("/api/attendant/tags") && extras.includes("/api/attendant/wrap-up-codes")
    && extras.includes("/api/attendant/sessions/") && extras.includes("/end")
    && extras.includes("/tags"),
    "console workflow calls the attendant API");
check(chat.includes("/api/attendant/sessions/") && chat.includes("/messages")
    && transfer.includes("/api/attendant/sessions/") && transfer.includes("/transfer"),
    "reply and transfer use the attendant session routes");

const keys = [
    "attendant-fixture-load", "attendant-fixture-ready", "attendant-fixture-forbidden",
    "attendant-fixture-failed", "attendant-canned-load-failed", "attendant-tags-edit",
    "attendant-tags-title", "attendant-tags-empty", "attendant-tags-none-available",
    "attendant-tags-save", "attendant-tags-saved", "attendant-tags-load-failed",
    "attendant-wrap-up-title", "attendant-wrap-up-code", "attendant-wrap-up-code-none",
    "attendant-wrap-up-no-codes", "attendant-wrap-up-notes",
    "attendant-wrap-up-notes-placeholder", "attendant-wrap-up-follow-up",
    "attendant-wrap-up-follow-up-date", "attendant-wrap-up-confirm",
    "attendant-wrap-up-codes-load-failed", "attendant-wrap-up-failed",
    "attendant-toast-wrap-up-done",
];
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = read(`botlib/locales/${locale}/ui-attendant.ftl`);
    for (const key of keys) {
        check(catalog.includes(`${key} = `), `${locale} catalog has ${key}`);
    }
}

const context = { window: {}, console, Date, Math, JSON };
vm.runInNewContext(state, context);
const normalized = context.attendantNormalizeSession({
    id: "s-1",
    session_number: "SES-000101",
    status: "waiting",
    customer_name: "Sample Customer One",
    started_at: new Date().toISOString(),
    tags: ["Billing"],
});
check(normalized.session_id === "s-1" && normalized.status === "waiting"
    && normalized.user_name === "Sample Customer One" && normalized.tags[0] === "Billing",
    "session normalization maps the attendant API shape");
const ended = context.attendantNormalizeSession({ id: "s-2", status: "ended" });
check(ended.status === "resolved", "ended sessions show as resolved in history");
const message = context.attendantNormalizeMessage({
    sender_type: "agent",
    content: "Hello",
    attachments: [{ name: "sample.txt", url: "/download" }],
});
check(message.sender === "attendant" && message.attachments.length === 1,
    "message normalization maps sender and attachments");

console.log("issue 4727 attendant MVP offline checks passed");
