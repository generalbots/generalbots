#!/usr/bin/env node
"use strict";

/*
 * #3464 — offline runtime checks for the Browser and Anti-Fraud suite apps.
 *
 * Browser: open an external URL through the shipped proxy, open a suite URL
 * in the same-origin frame, switch/close tabs, render a blocked and an
 * unavailable page as an accessible notice, and recover from each failure
 * with the notice's "Try again" control. Fraud: load the cases (transactions)
 * and signals (events), open one flagged event in the review pane, require a
 * reason before an approval, and verify a failed signals service. The signals
 * failure must stay visible with a retry that reloads only that feed, and two
 * navigations must keep both history entries so Back and Forward work.
 * Runs in botui/tests/lib/mini_dom.js. No server, no network.
 * Run: node botui/ui/suite/tests/issue_3464_browser_fraud_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;
const gaps = [];

function check(condition, label) {
    if (condition) { passed += 1; return; }
    failed += 1;
    console.log("FAIL: " + label);
}

function read(rel) {
    return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function pageHtml(rel) {
    return read(rel).replace(/<script[\s\S]*?<\/script>/g, "");
}

function runFile(context, rel) {
    vm.runInContext(read(rel), context, { filename: rel });
}

async function settle(rounds) {
    for (let i = 0; i < (rounds || 10); i += 1) {
        await new Promise((resolve) => setImmediate(resolve));
    }
}

function translate(key, fallback, params) {
    let text = fallback == null ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

/* mini_dom is intentionally narrow: real iframes reflect src/srcdoc as
   attributes, and the shipped Browser writes those properties. */
["src", "srcdoc"].forEach((name) => {
    if (Object.getOwnPropertyDescriptor(MiniNode.prototype, name)) return;
    Object.defineProperty(MiniNode.prototype, name, {
        configurable: true,
        get() { return this.getAttribute(name) || ""; },
        set(value) { this.setAttribute(name, String(value)); },
    });
});

/* ── Browser ─────────────────────────────────────────────────────────────── */

function bootBrowser(fetchHandler) {
    const document = createDocument();
    document.body.innerHTML = pageHtml("browser/browser.html");
    let timerId = 0;
    const timers = [];
    const calls = [];
    const opened = [];
    const payloads = [];
    const win = {
        window: null,
        document,
        console,
        location: { search: "", href: "http://localhost:3000/suite/desktop.html",
            origin: "http://localhost:3000" },
        gbT: translate,
        setTimeout(fn, ms) { timerId += 1; timers.push({ id: timerId, fn: fn, ms: ms }); return timerId; },
        clearTimeout(id) {
            const index = timers.findIndex((timer) => timer.id === id);
            if (index !== -1) timers.splice(index, 1);
        },
        AbortController,
        URL,
        fetch: async (url) => { calls.push(String(url)); return fetchHandler(String(url)); },
        open: (...args) => { opened.push(args); return null; },
        GBStatus: { set(app, payload) { payloads.push({ app: app, payload: payload }); } },
    };
    win.window = win;
    vm.createContext(win);
    ["browser-core.js", "browser-nav.js", "browser-tabs.js", "browser-inline.js"].forEach((file) => {
        runFile(win, "browser/" + file);
    });
    return { document: document, win: win, calls: calls, opened: opened, payloads: payloads, timers: timers };
}

function browserResponse(name) {
    return {
        ok: true,
        status: 200,
        json: async () => ({
            status: 200,
            url: name,
            title: "Page " + name.split("/").filter(Boolean).pop(),
            content: "<p>content of " + name + "</p>",
            content_type: "text/html",
        }),
    };
}

async function browserSuite() {
    const failures = {};
    const app = bootBrowser(async (url) => {
        const name = decodeURIComponent(url.split("url=")[1] || "");
        const status = failures[name];
        if (status) {
            delete failures[name];
            return { ok: false, status: status, json: async () => ({ message: "service refused" }) };
        }
        return browserResponse(name);
    });
    const { document, win, calls, opened, payloads } = app;
    const q = (selector) => document.querySelector(selector);
    const pageEl = (index) => q('.browser-page[data-page="' + index + '"]');
    const status = document.getElementById("browser-status-text");
    const urlInput = document.getElementById("browser-url");

    check(!!win.GBBrowser && typeof win.GBBrowser.go === "function",
        "browser: the shipped dispatcher is installed");
    check(win.GBBrowser.tabCount() === 1 && win.GBBrowser.activeTab() === 0,
        "browser: the app starts with one active tab");
    check(document.querySelectorAll("#browser-tabs-bar .browser-tab").length === 1 &&
        !!q("#browser-tabs-bar .browser-tab-add"), "browser: the tab strip renders the first tab and the add control");

    await win.GBBrowser.go("https://example.com");
    await settle();
    check(calls.length === 1 && calls[0] === "/api/browser/proxy?url=https%3A%2F%2Fexample.com",
        "browser: an external address is opened through the shipped proxy");
    check(status.textContent === "Done" && status.dataset.state === "ready",
        "browser: a successful load reports Done");
    check(urlInput.value === "https://example.com" && document.getElementById("browser-page-info").textContent === "Page example.com",
        "browser: the address bar and page info show the resolved page");
    check(pageEl(0).querySelector("iframe").srcdoc.includes("content of https://example.com"),
        "browser: the proxied HTML is written into the page frame");
    check(document.getElementById("browser-security-info").textContent === "Secure" &&
        q("#protocol-icon").textContent === "\uD83D\uDD12", "browser: an HTTPS page reports a secure connection");
    check(q('.browser-tab[data-idx="0"] .browser-tab-title').textContent === "Page example.com",
        "browser: the tab title follows the loaded page");
    check(pageEl(0).querySelector("iframe").getAttribute("sandbox") ===
        "allow-scripts allow-forms allow-popups allow-modals", "browser: remote HTML runs in the remote frame sandbox");

    await win.GBBrowser.go("https://example.com/two");
    await settle();
    check(document.getElementById("btn-back").disabled === false,
        "browser: Back is enabled after two navigations");
    win.GBBrowser.back();
    await settle();
    check(urlInput.value === "https://example.com",
        "browser: Back restores the previous address");
    check(document.getElementById("btn-forward").disabled === false,
        "browser: Forward is enabled after going back");
    win.GBBrowser.forward();
    await settle();
    check(urlInput.value === "https://example.com/two",
        "browser: Forward restores the later address");
    check(document.getElementById("btn-back").disabled === false &&
        document.getElementById("btn-forward").disabled === true,
        "browser: both navigations stay in history at the newest entry");

    win.GBBrowser.addTab();
    await settle();
    check(win.GBBrowser.tabCount() === 2 && win.GBBrowser.activeTab() === 1 &&
        document.querySelectorAll(".browser-page").length === 2, "browser: Add creates and focuses a second tab");
    check(pageEl(1).classList.contains("active") && !pageEl(0).classList.contains("active"),
        "browser: only the active tab's page is visible");

    const callsBeforeSuite = calls.length;
    await win.GBBrowser.go("/suite/notes/notes.html");
    await settle(2);
    const suiteFrame = pageEl(1).querySelector("iframe");
    check(calls.length === callsBeforeSuite && suiteFrame.src === "http://localhost:3000/suite/notes/notes.html",
        "browser: a same-origin suite URL opens in the frame without the proxy");
    check(status.textContent === "Loading\u2026" && q("#browser-viewport").getAttribute("aria-busy") === "true",
        "browser: an in-flight load reports Loading");
    suiteFrame.contentDocument = { title: "Notes" };
    suiteFrame.onload();
    check(status.textContent === "Done" && q("#browser-viewport").getAttribute("aria-busy") === "false",
        "browser: the same-origin frame's load completes the navigation");
    check(document.getElementById("browser-page-info").textContent === "Notes" &&
        q('.browser-tab[data-idx="1"] .browser-tab-title').textContent === "Notes",
        "browser: the suite page title reaches the page info and tab");

    win.GBBrowser.switchTab(0);
    check(win.GBBrowser.activeTab() === 0 && pageEl(0).classList.contains("active") &&
        urlInput.value === "https://example.com/two", "browser: switching tabs restores the first tab's address");
    win.GBBrowser.closeTab(1);
    await settle();
    check(win.GBBrowser.tabCount() === 1 && !pageEl(1) &&
        document.querySelectorAll("#browser-tabs-bar .browser-tab").length === 1,
        "browser: closing a tab removes its page and tab entry");

    failures["https://blocked.example/"] = 400;
    await win.GBBrowser.go("https://blocked.example/");
    await settle();
    const blocked = pageEl(0).querySelector(".browser-embed-notice");
    check(!!blocked && status.textContent === "Page blocked" && status.dataset.state === "error",
        "browser: a 400 from the proxy renders the blocked page state");
    check(blocked.getAttribute("role") === "status" && blocked.getAttribute("aria-live") === "polite" &&
        blocked.getAttribute("data-kind") === "blocked", "browser: the blocked notice is an announced status region");
    check(blocked.textContent.includes("This page cannot be shown inside the Browser") &&
        blocked.textContent.includes("The site refused to be embedded.") &&
        blocked.textContent.includes("The page returned an error (400)") &&
        blocked.textContent.includes("service refused"),
        "browser: the blocked notice explains the refusal and the proxy detail");
    check(pageEl(0).querySelector("iframe").srcdoc === "" &&
        !pageEl(0).querySelector("iframe").hasAttribute("srcdoc"),
        "browser: a blocked page clears the frame instead of keeping partial content");
    check(opened.length === 0, "browser: a blocked page never opens a tab on its own");
    check(win.__GBBrowserRegistry.active.assistContext() === "Error: blocked",
        "browser: the error is exposed as the assist context");
    const retry = Array.from(blocked.querySelectorAll("button")).find((button) => button.textContent === "Try again");
    check(!!retry && Array.from(blocked.querySelectorAll("button")).some((button) => button.textContent === "Dismiss"),
        "browser: the blocked notice offers Try again and Dismiss");
    const beforeRetry = calls.length;
    retry.click();
    await settle();
    check(calls.length === beforeRetry + 1 && !pageEl(0).querySelector(".browser-embed-notice"),
        "browser: Try again repeats the blocked URL exactly once and clears the notice");
    check(status.textContent === "Done" && pageEl(0).querySelector("iframe").srcdoc.includes("content of https://blocked.example/"),
        "browser: retrying after the proxy recovers renders the page");
    check(win.__GBBrowserRegistry.active.assistContext() === "Browser navigation",
        "browser: a successful retry restores the navigation context");

    failures["https://down.example/"] = 503;
    await win.GBBrowser.go("https://down.example/");
    await settle();
    const down = pageEl(0).querySelector(".browser-embed-notice");
    check(!!down && status.textContent === "Page unavailable" && status.dataset.state === "error" &&
        down.getAttribute("data-kind") === "unavailable",
        "browser: a 503 from the proxy renders the unavailable page state");
    check(down.textContent.includes("This page is unavailable") &&
        down.textContent.includes("The page could not be loaded.") &&
        down.textContent.includes("The page returned an error (503)"),
        "browser: the unavailable notice explains the failed load");
    const last = payloads[payloads.length - 1];
    check(last && last.app === "browser" && last.payload.state === "error" && last.payload.busy === false,
        "browser: the shell status mirrors the error state and is not busy");
    Array.from(down.querySelectorAll("button")).find((button) => button.textContent === "Try again").click();
    await settle();
    check(status.textContent === "Done" && !pageEl(0).querySelector(".browser-embed-notice") &&
        pageEl(0).querySelector("iframe").srcdoc.includes("content of https://down.example/"),
        "browser: retrying after an unavailable proxy recovers the page");
}

/* ── Fraud ───────────────────────────────────────────────────────────────── */

const FRAUD_EVENTS = [
    { id: "ev-1", event_type: "transaction", created_at: "2026-12-14T09:00:00Z", risk_score: 88,
        risk_level: "high", action_taken: "review", rule_version: 2,
        triggered_rules: [{ name: "High amount", version: 2 }] },
    { id: "ev-2", event_type: "login", created_at: "2026-12-14T08:00:00Z", risk_score: 55,
        risk_level: "medium", action_taken: "review", triggered_rules: [{ name: "New device", version: 1 }] },
    { id: "ev-3", event_type: "login", created_at: "2026-12-14T07:00:00Z", action_taken: "allow" },
];

function fraudFetch(calls, state) {
    return async (url) => {
        const target = String(url);
        calls.push(target);
        const ok = (body) => ({ ok: true, status: 200, json: async () => body });
        const bad = (status) => ({ ok: false, status: status, json: async () => ({ message: "service down" }) });
        if (target === "/api/fraud/transactions") {
            return state.failTransactions ? bad(503) : ok([
                { id: "t-1", amount: 500, risk_score: 82, status: "review", created_at: "2026-12-14T10:00:00Z" },
                { id: "t-2", amount: 90, risk_score: 10, status: "approved", created_at: "2026-12-13T10:00:00Z" },
            ]);
        }
        if (target === "/api/fraud/rules") {
            return ok([{ id: "r-1", name: "Velocity", condition: "count > 5", action: "review",
                priority: "high", enabled: true }]);
        }
        if (target === "/api/fraud/blocklist") return ok([]);
        if (target === "/api/fraud/reports") return ok([]);
        if (target === "/api/fraud/events") return state.failEvents ? bad(503) : ok(FRAUD_EVENTS);
        return bad(404);
    };
}

function bootFraud(handler) {
    const document = createDocument();
    document.body.innerHTML = pageHtml("fraud/fraud.html");
    const store = Object.create(null);
    const win = {
        window: null,
        document,
        console: { log: console.log, error() {} },
        gbT: translate,
        escapeHtml(value) {
            return String(value == null ? "" : value)
                .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
        },
        gbFormatCurrency(value) { return "R$ " + Number(value || 0).toFixed(2); },
        gbFormatDateTime(date) { return date.toISOString(); },
        gbCurrentUser: { role: "analyst" },
        localStorage: {
            getItem: (key) => (key in store ? store[key] : null),
            setItem: (key, value) => { store[key] = String(value); },
        },
        GBAppLifecycle: { begin() {} },
        fetch: handler,
        setTimeout: () => 0,
        clearTimeout: () => {},
    };
    win.window = win;
    win.store = store;
    vm.createContext(win);
    runFile(win, "fraud/fraud-review.js");
    runFile(win, "fraud/fraud.js");
    return { document: document, win: win, store: store };
}

async function fraudSuite() {
    const calls = [];
    const state = { failTransactions: false, failEvents: false };
    const app = bootFraud(fraudFetch(calls, state));
    const { document, store } = app;
    await settle(12);

    check(calls.length === 5 && ["transactions", "rules", "blocklist", "reports", "events"]
        .every((name) => calls.includes("/api/fraud/" + name)),
        "fraud: the app loads cases, rules, blocklist, reports and signals");
    check(document.querySelectorAll("#transactionsTableContainer tbody tr").length === 2,
        "fraud: the cases table renders the shipped transactions");
    check(document.getElementById("statAnalyzed").textContent === "2" &&
        document.getElementById("statReview").textContent === "1" &&
        document.getElementById("statBlocked").textContent === "0",
        "fraud: the summary counts the loaded cases");
    check(document.querySelectorAll("#rulesTableContainer tbody tr").length === 1 &&
        document.getElementById("rulesTableContainer").textContent.includes("Velocity"),
        "fraud: the rules table renders the loaded rule");
    check(document.getElementById("blocklistTableContainer").textContent.includes("Blocklist is empty") &&
        document.getElementById("reportsContainer").textContent.includes("No reports generated"),
        "fraud: empty blocklist and report services render their empty states");

    const queue = document.getElementById("fraudQueue");
    check(queue.querySelectorAll("[data-event-id]").length === 2 &&
        document.getElementById("fraudQueueCount").textContent === "2 awaiting review",
        "fraud: the review queue lists the two flagged signals");
    check(!queue.querySelector('[data-event-id="ev-3"]'),
        "fraud: an event without a risk score or review action is not queued");

    const item = queue.querySelector('[data-event-id="ev-1"]');
    item.click();
    const detail = document.getElementById("fraudDetail");
    check(detail.textContent.includes("High amount v2") && detail.textContent.includes("2") &&
        detail.textContent.includes("88") && detail.textContent.includes("review"),
        "fraud: opening a queued signal shows the rule, version, score and action");
    check(detail.querySelectorAll("[data-decision]").length === 3,
        "fraud: the opened review offers its three dispositions");

    detail.querySelector('[data-decision="approve"]').click();
    check(document.getElementById("fraudConflict").textContent === "Record a reason before confirming a disposition.",
        "fraud: a decision without a reason is refused");
    const reason = document.getElementById("fraudDecisionReason");
    reason.value = "Verified with the customer";
    detail.querySelector('[data-decision="approve"]').click();
    const journal = JSON.parse(store["gb-fraud-review-v1"] || "{}");
    check(journal["ev-1"] && journal["ev-1"].decision === "approve" &&
        journal["ev-1"].reason === "Verified with the customer" && journal["ev-1"].revision === 1,
        "fraud: a reasoned approval is journaled with a revision");
    check(queue.querySelector('[data-event-id="ev-1"]').textContent.includes("Approved") &&
        detail.textContent.includes("Verified with the customer") &&
        detail.querySelectorAll(".fraud-history li").length === 1,
        "fraud: approving updates the queue state and the decision history");

    const failureCalls = [];
    const failureState = { failTransactions: false, failEvents: true };
    const failure = bootFraud(fraudFetch(failureCalls, failureState));
    await settle(12);
    const failureQueue = failure.document.getElementById("fraudQueue");
    const toast = failure.document.getElementById("toast");
    check(failure.document.querySelectorAll("#transactionsTableContainer tbody tr").length === 2,
        "fraud: a failed signals service leaves the loaded cases intact");
    check(/unavailable|failed|could not|error/i.test(failureQueue.textContent),
        "fraud: a failed signals service names the failure in the review queue");
    check(!failureQueue.textContent.includes("No flagged transactions."),
        "fraud: a failed signals service does not claim nothing was flagged");
    const visibleError = failure.document.querySelector('#fraudQueue [role="alert"], .gb-state-error') ||
        toast.classList.contains("show");
    check(!!visibleError,
        "fraud: a failed signals service shows a visible error instead of an empty queue");
    const retryEvents = failure.document.querySelector("[data-retry-events]");
    check(!!retryEvents, "fraud: a failed signals service offers a retry control");
    failureState.failEvents = false;
    const eventsCallsBeforeRetry = failureCalls.filter((url) => url === "/api/fraud/events").length;
    retryEvents.click();
    await settle(12);
    check(failureCalls.filter((url) => url === "/api/fraud/events").length === eventsCallsBeforeRetry + 1,
        "fraud: the retry control reloads the signals feed exactly once");
    check(failureQueue.querySelectorAll("[data-event-id]").length === 2 &&
        failure.document.querySelectorAll("#transactionsTableContainer tbody tr").length === 2,
        "fraud: a recovered retry repopulates the queue without duplicating rows or cases");

    const recoveryCalls = [];
    const recovery = bootFraud(fraudFetch(recoveryCalls, { failTransactions: false, failEvents: false }));
    await settle(12);
    check(recovery.document.getElementById("fraudQueue").querySelectorAll("[data-event-id]").length === 2 &&
        recoveryCalls.filter((url) => url === "/api/fraud/events").length === 1,
        "fraud: reloading the app after the signals service recovers repopulates the queue");
}

(async function main() {
    try {
        await browserSuite();
        await fraudSuite();
    } catch (error) {
        failed += 1;
        console.log("FAIL: " + (error && error.stack ? error.stack : error));
    }
    gaps.forEach((gap) => console.log("GAP: " + gap));
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
})();
