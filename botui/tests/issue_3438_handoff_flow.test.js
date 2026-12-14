"use strict";

/*
 * #3438 — the Handoff console needs a real queue → claim/assign → resolve →
 * transcript path. The server contracts are pinned here (the flow is SQL-heavy
 * and the suite runner is DB-free), and the agent-tab error state is exercised
 * directly so a 403/5xx can never masquerade as an empty workspace.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..", "..");
let failed = 0;

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

function check(condition, label) {
    if (condition) {
        console.log("PASS " + label);
    } else {
        failed++;
        console.error("FAIL " + label);
    }
}

const routes = read("botserver/crates/bothandoff/src/routes.rs");
const queue = read("botserver/crates/bothandoff/src/handlers/queue.rs");
const transfer = read("botserver/crates/bothandoff/src/handlers/transfer.rs");
const transcripts = read("botserver/crates/bothandoff/src/handlers/transcripts.rs");
const storage = read("botserver/crates/bothandoff/src/storage.rs");
const auth = read("botserver/crates/bothandoff/src/auth.rs");
const ui = read("botui/ui/suite/handoff/modules/02_queue_agents.js");
const transcriptUi = read("botui/ui/suite/handoff/modules/03_sla_transcripts.js");
const core = read("botui/ui/suite/handoff/modules/01_core.js");

/* Routes and server transitions. */
check(routes.includes("/api/handoff/queue") &&
    routes.includes("/api/handoff/queue/:id/claim") &&
    routes.includes("/api/handoff/queue/:id/resolve"),
    "queue, claim and resolve routes are registered");
check(routes.includes("/api/handoff/transfer/:id") &&
    routes.includes("/api/handoff/agents/self"),
    "transfer and one-click self-agent routes are registered");
check(queue.includes("agent_id IS NULL OR agent_id = $3") && queue.includes("RETURNING id"),
    "claim is one conditional update so only one agent wins");
check(queue.includes("INSERT INTO handoff_transcripts") &&
    queue.includes("UPDATE handoff_queue SET status = 'completed'"),
    "resolve stores a transcript and completes the queue row");
check(queue.includes("store_rating") && queue.includes("conversation_ratings"),
    "resolve records a CSAT rating when one is provided");
check(transfer.includes("UPDATE handoff_queue SET status = 'assigned'") &&
    !transfer.includes("DELETE FROM handoff_queue"),
    "transfer assigns and never deletes the queue row");
check(storage.includes("CREATE TABLE IF NOT EXISTS handoff_transcripts") &&
    storage.includes("messages_json"),
    "the transcript table stores the message snapshot");
check(transcripts.includes("/api/handoff/transcripts") ||
    transcripts.includes("handoff_transcripts") && transcripts.includes("ORDER BY created_at DESC"),
    "transcripts are listed newest first");

/* Client wiring. */
check(ui.includes("'/api/handoff/queue/' + encodeURIComponent(id) + '/claim'"),
    "the queue claim button calls the claim route");
check(ui.includes("'/api/handoff/transfer/' + encodeURIComponent(id)"),
    "the transfer action calls the transfer route");
check(ui.includes("'/api/handoff/queue/' + encodeURIComponent(id) + '/resolve'"),
    "the resolve action calls the resolve route");
check(ui.includes("conversation-resolve") && ui.includes("resolve-rating"),
    "the conversation exposes outcome, notes and a CSAT rating");
check(transcriptUi.includes("/api/handoff/transcripts/" + "encodeURIComponent(id)") ||
    transcriptUi.includes("/api/handoff/transcripts/' + encodeURIComponent(id)"),
    "the transcript View action fetches the stored transcript");
check(transcriptUi.includes("messages_json") && !transcriptUi.includes("Transcript view not available"),
    "the transcript modal renders the stored messages, not a placeholder toast");
check(core.includes("if (res.status === 401)") && core.includes("showAuthGate"),
    "the console surfaces 401 instead of rendering an empty workspace");
check(auth.includes("StatusCode::UNAUTHORIZED") && !auth.includes("Uuid::nil()"),
    "a missing tenant claim is a 401, never the nil branch");

/* Behaviour: a failed agents fetch is an explicit error row. */
(async function () {
    const tbody = { innerHTML: "" };
    const sandbox = {
        console: console,
        document: {
            getElementById: function (id) { return id === "agents-body" ? tbody : null; },
            createElement: function () {
                return { textContent: "", innerHTML: "" };
            },
        },
        window: null,
    };
    sandbox.window = sandbox;
    sandbox.HandoffApp = {
        t: function (key, fallback, params) {
            let text = fallback || key;
            Object.keys(params || {}).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        },
        state: { agents: [] },
    };
    vm.createContext(sandbox);
    vm.runInContext(
        read("botui/ui/suite/handoff/modules/02_queue_agents.js"),
        sandbox,
        { filename: "02_queue_agents.js" },
    );
    const app = sandbox.HandoffApp;
    app.esc = function (value) { return String(value == null ? "" : value); };
    app.renderStats = function () {};
    app.api = function () {
        const error = new Error("HTTP 503");
        error.status = 503;
        return Promise.reject(error);
    };
    await app.loadAgents();
    check(/Agents unavailable: HTTP 503/.test(tbody.innerHTML) &&
        /role="alert"/.test(tbody.innerHTML),
        "a 503 on the agents tab is visible instead of an empty-state lie");

    if (failed) {
        console.error(`issue_3438_handoff_flow: ${failed} failed`);
        process.exit(1);
    }
    console.log("issue_3438_handoff_flow: all checks passed");
})().catch(function (error) {
    console.error(error);
    process.exit(1);
});
