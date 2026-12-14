#!/usr/bin/env node
"use strict";

// #3361 audit rows 10-12, offline against the shipped suite modules:
//
//   row 10 — clock/clock.js:175,227-228,334: the shared clock interval must be
//            cleared when the window closes or the widget host is removed, and
//            a detached host must not keep ticking.
//   row 11 — timeclock/timeclock.js:126-165,213-229: an overtime POST that
//            answers {error|detail} puts the server validation message in the
//            inline status region (never an alert).
//   row 12 — o365/o365.js:286-340: connect -> authorize_url redirect ->
//            disconnect, plus a failed disconnect that shows an inline error
//            and leaves the account connected.
//
// The real gb-app-kit.js is loaded for o365 so the failure travels the shipped
// feedback path; GBToasts is stubbed because toast rendering is not this test's
// subject.

const assert = require("assert");
const path = require("path");
const vm = require("vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));
const appsDom = require(path.resolve(__dirname, "../../../tests/lib/apps_dom.js"));

const SUITE = path.resolve(__dirname, "..");
const fs = require("fs");
function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }
function runIn(sandbox, relative) {
    return vm.runInContext(src(relative), vm.createContext(sandbox), { filename: relative });
}
function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 30); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

// ---------------------------------------------------------------- row 10 ----
const CLOCK_MARKUP = [
    '<div class="window-element" id="window-clock">',
    '  <div class="gb-clock" id="gb-clock-root" data-gb-app="clock">',
    '    <div class="gb-clock-tabs" role="tablist">',
    '      <button type="button" class="gb-clock-tab active" data-tab="time">Time</button>',
    '      <button type="button" class="gb-clock-tab" data-tab="stopwatch">Stopwatch</button>',
    '      <button type="button" class="gb-clock-tab" data-tab="timer">Timer</button>',
    '    </div>',
    '    <section id="gb-clock-time" class="gb-clock-panel">',
    '      <div id="gb-clock-digital">--:--:--</div>',
    '      <div id="gb-clock-date"></div>',
    '      <div id="gb-clock-diff"></div>',
    '      <select id="gb-clock-tz"></select>',
    '      <button type="button" id="gb-clock-ask">Time zone help</button>',
    '      <p id="gb-clock-status" role="status" aria-live="polite" hidden></p>',
    '    </section>',
    '    <section id="gb-clock-stopwatch" class="gb-clock-panel" hidden></section>',
    '    <section id="gb-clock-timer" class="gb-clock-panel" hidden></section>',
    '  </div>',
    '</div>',
].join("\n");

function bootClock() {
    const document = createDocument();
    document.body.innerHTML = CLOCK_MARKUP;
    document.hidden = false;
    const active = new Map();
    const cleared = [];
    let nextId = 1;
    const cleanups = [];
    const errors = [];
    const sandbox = {
        document,
        Intl,
        Date,
        URLSearchParams,
        console: { log() {}, info() {}, warn() {}, error(error) { errors.push(error); } },
        setInterval(fn) { const id = nextId++; active.set(id, fn); return id; },
        clearInterval(id) { active.delete(id); cleared.push(id); },
        sessionStorage: { getItem() { return null; }, setItem() {} },
        location: { search: "" },
        gbT: t,
        GBAppLifecycle: {
            begin() {},
            onCleanup(app, callback) { cleanups.push({ app, callback }); },
        },
        CustomEvent: class { constructor(type, init) { this.type = type; this.detail = init && init.detail; } },
    };
    sandbox.window = sandbox;
    const box = document.getElementById("gb-clock-root");
    let ticks = 0;
    box.addEventListener("gb-clock-tick", () => { ticks += 1; });
    runIn(sandbox, "clock/clock.js");
    return {
        sandbox, document, box, active, cleared, cleanups, errors,
        ticks: () => ticks,
        wrapper: document.getElementById("window-clock"),
    };
}

function testClockCloseClearsInterval() {
    const booted = bootClock();
    assert.strictEqual(booted.active.size, 1, "init starts exactly one clock interval");
    assert.strictEqual(booted.ticks(), 1, "the first tick paints the clock");
    assert.strictEqual(booted.cleanups.length, 1, "the lifecycle registers the clock cleanup");
    assert.strictEqual(booted.cleanups[0].app, "clock");
    assert.strictEqual(booted.errors.length, 0, "the initial tick did not throw");

    const intervalId = Array.from(booted.active.keys())[0];
    const tickFn = booted.active.get(intervalId);
    booted.document.dispatchEvent({ type: "gb-window-close", detail: { id: "clock" } });
    assert.strictEqual(booted.active.size, 0, "closing the window leaves zero live intervals");
    assert.deepStrictEqual(booted.cleared, [intervalId], "the registered interval id is cleared");

    booted.wrapper.remove();
    tickFn();
    assert.strictEqual(booted.ticks(), 1, "a detached host does not receive another tick");
    assert.strictEqual(booted.active.size, 0, "a stray callback does not restart the interval");
}

function testClockWidgetRemoveClearsInterval() {
    const booted = bootClock();
    assert.strictEqual(booted.active.size, 1, "the widget variant starts one interval");
    const intervalId = Array.from(booted.active.keys())[0];
    booted.box.dispatchEvent({ type: "gb-widget-remove" });
    assert.strictEqual(booted.active.size, 0, "gb-widget-remove leaves zero live intervals");
    assert.deepStrictEqual(booted.cleared, [intervalId], "the widget interval id is cleared");
}

// ---------------------------------------------------------------- row 11 ----
function bootTimeclock(fetchImpl) {
    const document = appsDom.makeDocument();
    const status = document.register("tc-status", "p");
    const modal = document.register("tc-ot-modal", "div");
    const form = document.register("tc-ot-form", "form");
    const fields = [
        { name: "employee_id", value: "e1", disabled: false },
        { name: "date", value: "2026-12-14", disabled: false },
        { name: "minutes", value: "60", disabled: false },
    ];
    form.elements = fields;
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        fetch: fetchImpl,
        setInterval() { return 0; },
        clearInterval() {},
        gbFormatDate: () => "today",
        GBAppLifecycle: { begin() {}, interval() { return 0; } },
        gbT: t,
    };
    sandbox.window = sandbox;
    let alerts = 0;
    sandbox.alert = () => { alerts += 1; };
    sandbox.GBModal = { alert() { alerts += 1; } };
    runIn(sandbox, "timeclock/timeclock.js");
    return { document, sandbox, status, modal, form, alerts: () => alerts };
}

function submitOvertime(booted, responseBody, statusCode) {
    const requested = [];
    booted.sandbox.fetch = (url, options) => {
        requested.push({ url, options });
        return Promise.resolve({
            ok: statusCode >= 200 && statusCode < 300,
            status: statusCode,
            json: async () => responseBody,
        });
    };
    return Promise.resolve()
        .then(() => {
            booted.form.listeners.submit[0]({ preventDefault() {}, target: booted.form });
            return flush();
        })
        .then(() => requested);
}

async function testTimeclockValidationStatus() {
    const withError = bootTimeclock(() => Promise.reject(new Error("not used")));
    const errorCalls = await submitOvertime(withError, { error: "employee_id is required" }, 422);
    assert.strictEqual(errorCalls.length, 1, "the overtime form posts once");
    assert(/\/api\/timeclock\/forms\/overtime$/.test(errorCalls[0].url), "the overtime route is used");
    assert(/employee_id is required/.test(withError.status.textContent),
        "the server {error} validation message is shown inline");
    assert(/Could not send the request:/.test(withError.status.textContent),
        "the inline status wraps the server message");
    assert(withError.status.classList.contains("tc-status-error"), "the inline status is marked as an error");
    assert.strictEqual(withError.alerts(), 0, "validation feedback never uses an alert");

    const withDetail = bootTimeclock(() => Promise.reject(new Error("not used")));
    await submitOvertime(withDetail, { detail: "employee e1 is not active" }, 409);
    assert(/employee e1 is not active/.test(withDetail.status.textContent),
        "the server {detail} validation message is shown inline");
    assert.strictEqual(withDetail.alerts(), 0, "a {detail} failure never uses an alert");
}

// ---------------------------------------------------------------- row 12 ----
function o365Response(status, body) {
    return {
        ok: status >= 200 && status < 300,
        status,
        text: async () => JSON.stringify(body),
        json: async () => body,
    };
}

function bootO365() {
    const document = createDocument();
    ["settings-account", "settings-status", "settings-sync"].forEach((id) => {
        const el = document.createElement("div");
        el.id = id;
        document.body.appendChild(el);
    });
    // #3668 — app-kit feedback is rendered through GBToasts; this stub keeps
    // the single visible region the assertions read.
    const feedbackEl = document.createElement("div");
    feedbackEl.id = "o365-feedback";
    document.body.appendChild(feedbackEl);
    const calls = [];
    const assigns = [];
    const confirmations = [];
    let connected = true;
    let disconnectFails = false;
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        Intl,
        Date,
        location: { assign(url) { assigns.push(url); } },
        localStorage: { getItem() { return null; }, setItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {} },
        setTimeout() { return 0; },
        clearTimeout() {},
        gbT: t,
        gbFormatDateTime: () => "now",
        GBToasts: {
            show(title, message) { feedbackEl.textContent = String(message); },
        },
        GBModal: {
            confirm(message, callback) { confirmations.push(message); callback(); },
            alert() {},
        },
        fetch: async (url, options) => {
            calls.push({ url, options: options || {} });
            if (url.indexOf("/api/o365/connect") === 0) {
                return o365Response(200, {
                    authorize_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize?client_id=test",
                });
            }
            if (url.indexOf("/api/o365/disconnect") === 0) {
                if (disconnectFails) return o365Response(500, { error: "oauth token revoke failed" });
                connected = false;
                return o365Response(200, { ok: true });
            }
            if (url.indexOf("/api/o365/settings") === 0) {
                return o365Response(200, { connected, account: "ops@example.com" });
            }
            if (url.indexOf("/api/o365/services") === 0) return o365Response(200, { services: [] });
            return o365Response(200, []);
        },
    };
    sandbox.window = sandbox;
    runIn(sandbox, "js/gb-app-kit.js");
    runIn(sandbox, "o365/o365.js");
    return {
        app: sandbox._o365,
        document,
        calls,
        assigns,
        confirmations,
        setConnected(value) { connected = value; },
        failDisconnect(value) { disconnectFails = value; },
        countOf(fragment) { return calls.filter((entry) => entry.url.indexOf(fragment) === 0).length; },
        feedback() { return document.getElementById("o365-feedback"); },
        settingsStatus: document.getElementById("settings-status"),
    };
}

async function testO365ConnectDisconnect() {
    const booted = bootO365();
    await flush();

    await booted.app.connectAccount();
    await flush();
    assert.strictEqual(booted.assigns.length, 1, "connect redirects the browser once");
    assert(/^https:\/\/login\.microsoftonline\.com\//.test(booted.assigns[0]),
        "the redirect uses the server authorize_url");
    assert(/Redirecting/.test(booted.feedback().textContent), "the redirect is announced inline");

    await booted.app.disconnectAccount();
    await flush(40);
    assert.strictEqual(booted.confirmations.length, 1, "disconnect asks for confirmation first");
    assert(booted.countOf("/api/o365/disconnect") >= 1, "the disconnect route is called");
    assert.strictEqual(booted.feedback().textContent, "Account disconnected",
        "a successful disconnect is reported inline");
    assert.strictEqual(booted.settingsStatus.textContent, "Not connected",
        "the account panel reflects the disconnect");
}

async function testO365FailedDisconnect() {
    const booted = bootO365();
    await flush();
    booted.setConnected(true);
    await booted.app.loadAll();
    await flush(40);
    assert.strictEqual(booted.settingsStatus.textContent, "Connected", "the account starts connected");
    const servicesBefore = booted.countOf("/api/o365/services");

    booted.failDisconnect(true);
    await booted.app.disconnectAccount();
    await flush(40);

    const feedback = booted.feedback();
    assert(feedback, "the failure still renders inline feedback");
    assert(/API error/.test(feedback.textContent), "the inline error names the API failure");
    assert(/HTTP 500/.test(feedback.textContent), "the inline error carries the server status");
    assert.strictEqual(booted.settingsStatus.textContent, "Connected",
        "a failed disconnect leaves the account connected");
    assert.strictEqual(booted.countOf("/api/o365/services"), servicesBefore,
        "a failed disconnect does not reload the o365 panels");
}

// --------------------------------------------------------------- runner ----
async function main() {
    const cases = [
        ["clock close clears the interval", testClockCloseClearsInterval],
        ["clock widget remove clears the interval", testClockWidgetRemoveClearsInterval],
        ["timeclock shows server validation inline", testTimeclockValidationStatus],
        ["o365 connect -> authorize_url -> disconnect", testO365ConnectDisconnect],
        ["o365 failed disconnect keeps the account connected", testO365FailedDisconnect],
    ];
    let passed = 0;
    let failed = 0;
    for (const [name, test] of cases) {
        try {
            await test();
            passed += 1;
            console.log("PASS " + name);
        } catch (error) {
            failed += 1;
            console.log("FAIL " + name);
            console.log("     " + (error && error.message ? error.message : error));
        }
    }
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
