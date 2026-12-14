#!/usr/bin/env node
"use strict";

/*
 * #3361 audit rows 8 and 9 — offline contract for Handoff transcripts and the
 * KYC decision history. The shipped modules run against the shared tiny DOM
 * (botui/tests/lib/mini_dom.js); no server, browser or network is used.
 *
 * Row 8 — handoff/modules/03_sla_transcripts.js:66-79,110-168
 *   an authorized transcript renders its messages; a 403/5xx denial replaces
 *   the rendered content with a clear unavailable state and no transcript text.
 * Row 9 — kyc/kyc.js:65,109-127 and kyc/kyc-review.js:182-198,312
 *   showDecisionHistory/loadHistory render actor, timestamp and reason and an
 *   explicit empty state when no decision was recorded.
 *
 * Run: node botui/ui/suite/tests/issue_3361_handoff_kyc_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function mount(document, tag, id, attributes) {
    const node = document.createElement(tag);
    if (id) node.setAttribute("id", id);
    Object.keys(attributes || {}).forEach((name) => node.setAttribute(name, attributes[name]));
    document.body.appendChild(node);
    return node;
}

/* ------------------------------------------------------------------ Row 8 */

function bootHandoff(fetchImpl) {
    const document = createDocument();
    // Keep 05_helpers_boot from auto-running app.init(): its loadAll() reaches
    // modules that are not part of this contract. esc/fmtTime still ship.
    document.readyState = "loading";
    const nodes = {
        body: mount(document, "tbody", "transcripts-body"),
        modal: mount(document, "div", "handoffTranscriptModal"),
        title: mount(document, "h2", "transcript-title"),
        meta: mount(document, "p", "transcript-meta"),
        thread: mount(document, "div", "transcript-thread")
    };
    const state = { fetch: fetchImpl };
    const sandbox = {
        document,
        console,
        setTimeout() { return 0; },
        clearTimeout() {},
        fetch(url, options) { return state.fetch(url, options); }
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    const context = vm.createContext(sandbox);
    vm.runInContext(src("handoff/modules/01_core.js"), context, { filename: "handoff/01_core.js" });
    vm.runInContext(src("handoff/modules/05_helpers_boot.js"), context, { filename: "handoff/05_helpers_boot.js" });
    vm.runInContext(src("handoff/modules/03_sla_transcripts.js"), context, { filename: "handoff/03_sla_transcripts.js" });
    assert(sandbox.HandoffApp, "handoff modules publish HandoffApp");
    assert.strictEqual(typeof sandbox.HandoffApp.viewTranscript, "function");
    return { app: sandbox.HandoffApp, nodes, state };
}

function ok(data) {
    return { ok: true, status: 200, json: async () => data };
}

function denied(status, message) {
    return { ok: false, status, json: async () => ({ error: message }) };
}

const TRANSCRIPT_ROW = {
    id: "tr-1",
    created_at: "2026-02-03T11:22:00Z",
    customer: "Ada Customer",
    agent: "Bo Agent",
    channel: "chat",
    duration_seconds: 125,
    messages: 2,
    outcome: "resolved"
};

const TRANSCRIPT_DETAIL = {
    id: "tr-1",
    customer: "Ada Customer",
    agent: "Bo Agent",
    channel: "chat",
    duration_seconds: 125,
    outcome: "resolved",
    messages_json: [
        { role: 0, content: "Hello from Ada", created_at: "2026-02-03T11:22:00Z" },
        { role: 2, content: "Bo replied", created_at: "2026-02-03T11:24:05Z" }
    ],
    events: []
};

function route(fetchImpl, routes) {
    return (url) => {
        const handler = routes[url];
        if (handler) return handler();
        return fetchImpl(url);
    };
}

/* ------------------------------------------------------------------ Row 9 */

function bootKycApp(decisions) {
    const document = createDocument();
    document.readyState = "complete";
    const root = mount(document, "div", null, { "data-gb-app": "kyc" });
    const historyButton = document.createElement("button");
    historyButton.setAttribute("data-kyc-action", "history");
    historyButton.setAttribute("data-kyc-id", "case-1");
    root.appendChild(historyButton);
    const alerts = [];
    const feedback = [];
    const sandbox = {
        document,
        console,
        setTimeout() { return 0; },
        clearTimeout() {},
        GBAppLifecycle: { begin() {}, interval() {} },
        GBModal: {
            alert(body, title) { alerts.push({ body: String(body), title: String(title) }); }
        },
        GBAppKit: {
            escapeHtml(value) { return String(value == null ? "" : value); },
            showFeedback(app, message, type) { feedback.push({ app, message, type }); },
            setStatValues() {},
            switchTab() {},
            showModal() {},
            hideModal() {},
            apiCall(app, url) {
                if (/\/decisions$/.test(url)) return Promise.resolve(decisions);
                return Promise.resolve([]);
            }
        }
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;
    vm.runInContext(src("kyc/kyc.js"), vm.createContext(sandbox), { filename: "kyc/kyc.js" });
    assert(sandbox._kyc, "kyc.js publishes _kyc");
    return { app: sandbox._kyc, root, historyButton, alerts, feedback };
}

function bootKycReview(decisionProvider) {
    const document = createDocument();
    document.readyState = "complete";
    const nodes = {
        grid: mount(document, "div", "verifications-grid"),
        detail: mount(document, "div", "kyc-review-detail")
    };
    const rows = [{
        id: "case-1",
        kind: "Identity check",
        status: "pending",
        created_at: "2026-02-01T09:00:00Z",
        reasons: []
    }];
    const sandbox = {
        document,
        console,
        setTimeout() { return 0; },
        clearTimeout() {},
        __GB_SESSION__: { role: "reviewer" },
        fetch() { return new Promise(() => {}); },
        gbT: t
    };
    sandbox.window = sandbox;
    sandbox._kyc = {
        getVerifications() { return rows; },
        apiCall(url) {
            if (/\/decisions$/.test(url)) return Promise.resolve(decisionProvider());
            return Promise.resolve([]);
        },
        showFeedback() {}
    };
    const context = vm.createContext(sandbox);
    vm.runInContext(src("kyc/kyc-review-model.js"), context, { filename: "kyc/kyc-review-model.js" });
    vm.runInContext(src("kyc/kyc-review.js"), context, { filename: "kyc/kyc-review.js" });
    assert(sandbox.GBKycReview, "kyc-review.js publishes GBKycReview");
    return { review: sandbox.GBKycReview, nodes, rows };
}

const DECISION = {
    decided_at: "2026-02-02T14:35:00Z",
    actor_name: "Dana Reviewer",
    from_status: "pending",
    to_status: "approved",
    reason: "Documents verified"
};

/* --------------------------------------------------------------- harness */

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("handoff transcript list renders an authorized transcript", async () => {
    const booted = bootHandoff(route(null, {
        "/api/handoff/transcripts": () => ok([TRANSCRIPT_ROW])
    }));
    await booted.app.loadTranscripts();
    assert.strictEqual(booted.app.state.transcripts.length, 1, "the row is kept");
    const html = booted.nodes.body.innerHTML;
    assert(html.includes("Ada Customer"), "the customer is listed");
    assert(html.includes("Bo Agent"), "the agent is listed");
    assert(html.includes("resolved"), "the outcome is listed");
    assert(html.includes('data-transcript-view="tr-1"'), "the transcript is viewable");
});

check("handoff transcript detail renders an authorized message snapshot", async () => {
    const booted = bootHandoff(route(null, {
        "/api/handoff/transcripts/tr-1": () => ok(TRANSCRIPT_DETAIL)
    }));
    await booted.app.viewTranscript("tr-1");
    assert.strictEqual(booted.nodes.modal.style.display, "flex", "the modal opens");
    assert.strictEqual(booted.nodes.title.textContent, "Transcript");
    const meta = booted.nodes.meta.textContent;
    assert(meta.includes("Ada Customer") && meta.includes("Bo Agent"), "the meta names the participants");
    assert(meta.includes("2m 5s"), "the duration is formatted");
    const thread = booted.nodes.thread.textContent;
    assert(thread.includes("Hello from Ada"), "the customer message renders");
    assert(thread.includes("Bo replied"), "the agent message renders");
    assert(thread.includes("Customer") && thread.includes("Agent"), "the authors render");
    assert(!thread.includes("unavailable"), "an authorized transcript is not marked unavailable");
});

check("handoff list denial (5xx) clears transcripts and explains the state", async () => {
    let status = 200;
    const booted = bootHandoff((url) => {
        if (url === "/api/handoff/transcripts") {
            return status === 200 ? ok([TRANSCRIPT_ROW]) : denied(status, "Service Unavailable");
        }
        return Promise.reject(new Error("unexpected " + url));
    });
    await booted.app.loadTranscripts();
    assert(booted.nodes.body.textContent.includes("Ada Customer"), "the authorized row renders first");
    status = 503;
    await booted.app.loadTranscripts();
    assert.strictEqual(booted.app.state.transcripts.length, 0, "the stale list is dropped");
    const body = booted.nodes.body;
    assert(/Transcripts unavailable/.test(body.textContent), "the denial is explained");
    assert(!body.textContent.includes("Ada Customer"), "the denied list leaks no transcript content");
    assert(body.innerHTML.includes('role="alert"'), "the unavailable state is announced");
});

check("handoff detail denial (403/5xx) shows unavailable without leaking messages", async () => {
    let status = 200;
    const booted = bootHandoff((url) => {
        if (url === "/api/handoff/transcripts/tr-1") {
            return status === 200 ? ok(TRANSCRIPT_DETAIL) : denied(status, "Forbidden");
        }
        return Promise.reject(new Error("unexpected " + url));
    });
    await booted.app.viewTranscript("tr-1");
    assert(booted.nodes.thread.textContent.includes("Hello from Ada"), "the content rendered first");
    status = 403;
    await booted.app.viewTranscript("tr-1");
    assert.strictEqual(booted.nodes.meta.textContent, "", "the meta line is cleared");
    const thread = booted.nodes.thread;
    assert(/Transcript unavailable/.test(thread.textContent), "the denial is explained");
    assert(thread.innerHTML.includes('role="alert"'), "the unavailable state is announced");
    assert(!thread.textContent.includes("Hello from Ada"), "the prior customer message is gone");
    assert(!thread.textContent.includes("Bo replied"), "the prior agent message is gone");
    status = 502;
    booted.state.fetch = (url) => {
        // A 5xx without a JSON error body: api() falls back to the HTTP status.
        if (url === "/api/handoff/transcripts/tr-1") {
            return { ok: false, status: 502, json: async () => ({}) };
        }
        return Promise.reject(new Error("unexpected " + url));
    };
    await booted.app.viewTranscript("tr-1");
    assert(/Transcript unavailable/.test(thread.textContent), "a 5xx is also unavailable");
    assert(thread.textContent.includes("HTTP 502"), "the 5xx status is reported");
});

check("kyc showDecisionHistory renders actor, timestamp and reason", async () => {
    const booted = bootKycApp([DECISION]);
    booted.historyButton.click();
    await flush();
    assert.strictEqual(booted.alerts.length, 1, "the history modal opens once");
    const body = booted.alerts[0].body;
    assert(body.includes("Dana Reviewer"), "the actor renders");
    assert(body.includes(new Date(DECISION.decided_at).toLocaleString()), "the timestamp renders");
    assert(body.includes("Documents verified"), "the reason renders");
    assert(body.includes("pending → approved"), "the transition renders");
    assert.strictEqual(booted.alerts[0].title, "Decision history");
});

check("kyc showDecisionHistory renders an explicit empty state", async () => {
    const booted = bootKycApp([]);
    booted.historyButton.click();
    await flush();
    assert.strictEqual(booted.alerts.length, 1, "the history modal opens");
    assert(/No decisions recorded for this case\./.test(booted.alerts[0].body),
        "the empty state is explicit");
});

check("kyc-review loadHistory renders actor, timestamp and reason", async () => {
    const booted = bootKycReview(() => [DECISION]);
    booted.review.select("case-1");
    await flush();
    const host = booted.nodes.detail.querySelector("[data-kyc-history-host]");
    assert(host, "renderDetail owns the history host");
    assert(host.textContent.includes("Dana Reviewer"), "the actor renders");
    assert(host.textContent.includes(new Date(DECISION.decided_at).toLocaleString()), "the timestamp renders");
    assert(host.textContent.includes("Documents verified"), "the reason renders");
    assert(host.textContent.includes("pending → approved"), "the transition renders");
    assert(!host.textContent.includes("No decisions recorded"), "a recorded decision is not called empty");
});

check("kyc-review loadHistory renders an explicit empty state", async () => {
    const booted = bootKycReview(() => []);
    booted.review.select("case-1");
    await flush();
    const host = booted.nodes.detail.querySelector("[data-kyc-history-host]");
    assert(host, "renderDetail owns the history host");
    assert(/No decisions recorded for this case\./.test(host.textContent),
        "the empty state is explicit");
});

(async () => {
    let passed = 0;
    let failed = 0;
    for (const item of checks) {
        try {
            await item.run();
            passed += 1;
            console.log("ok - " + item.name);
        } catch (error) {
            failed += 1;
            console.log("not ok - " + item.name);
            console.log("  " + (error && error.stack ? error.stack.split("\n").join("\n  ") : error));
        }
    }
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
