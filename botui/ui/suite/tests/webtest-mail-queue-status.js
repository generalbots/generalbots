#!/usr/bin/env node
"use strict";

/*
 * #3298 item 4 — offline regression for the Mail outbox strip.
 *
 * Runs the shipped `botui/ui/suite/mail/modules/02_panels_compose.js` against a
 * stub DOM and a scripted `GET /api/email/queue`, and proves the contract the
 * issue asks for:
 *
 *   1. a queued spool entry renders its age and when the next retry is due;
 *   2. an entry with 0 attempts reads differently from one retried three times;
 *   3. a dead-lettered entry renders "not sent — see the log" inside a
 *      role=status aria-live=polite line, so a permanent failure is not silent;
 *   4. every number comes from the entry (`created_epoch`,
 *      `next_attempt_epoch`, `attempts`): change the entry, the text changes;
 *   5. the strip is silent when the route is absent or the spool is empty.
 *
 * Run: node botui/ui/suite/tests/webtest-mail-queue-status.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/mail/modules/02_panels_compose.js";
const SOURCE = fs.readFileSync(path.join(ROOT, MODULE), "utf8");
const ROUTE = "/api/email/queue";

const NOW = 1_764_000_000;

/* ── stub DOM ─────────────────────────────────────────────────────────── */

function makeDom() {
    function matches(el, selector) {
        const sel = String(selector || "").trim();
        if (!sel) return false;
        if (sel[0] === ".") return (" " + el.className + " ").indexOf(" " + sel.slice(1) + " ") !== -1;
        if (sel[0] === "#") return el.id === sel.slice(1);
        return el.tagName === sel.toUpperCase();
    }

    function walk(el, visit) {
        (el.children || []).forEach((child) => {
            visit(child);
            walk(child, visit);
        });
    }

    function makeEl(tag) {
        const el = {
            tagName: String(tag).toUpperCase(),
            id: "",
            className: "",
            dataset: {},
            children: [],
            parentNode: null,
            hidden: false,
            attrs: {},
            _text: "",
            appendChild(child) {
                child.parentNode = el;
                el.children.push(child);
                return child;
            },
            insertBefore(child, reference) {
                child.parentNode = el;
                const at = reference ? el.children.indexOf(reference) : -1;
                if (at < 0) el.children.push(child);
                else el.children.splice(at, 0, child);
                return child;
            },
            removeChild(child) {
                el.children = el.children.filter((node) => node !== child);
                child.parentNode = null;
                return child;
            },
            setAttribute(name, value) { el.attrs[name] = String(value); },
            getAttribute(name) {
                return Object.prototype.hasOwnProperty.call(el.attrs, name) ? el.attrs[name] : null;
            },
            addEventListener() {},
            querySelector(selector) {
                let found = null;
                walk(el, (child) => { if (!found && matches(child, selector)) found = child; });
                return found;
            },
            querySelectorAll(selector) {
                const out = [];
                walk(el, (child) => { if (matches(child, selector)) out.push(child); });
                return out;
            },
            remove() {
                if (el.parentNode) el.parentNode.removeChild(el);
            }
        };
        Object.defineProperty(el, "firstChild", {
            get() { return el.children.length ? el.children[0] : null; }
        });
        Object.defineProperty(el, "textContent", {
            get() { return el._text + el.children.map((child) => child.textContent).join(""); },
            set(value) {
                el._text = value === null || value === undefined ? "" : String(value);
                el.children.length = 0;
            }
        });
        return el;
    }

    const body = makeEl("body");
    const main = makeEl("section");
    main.className = "mail-main";
    body.appendChild(main);

    const document = {
        body,
        readyState: "complete",
        createElement: makeEl,
        getElementById(id) {
            let found = null;
            walk(body, (child) => { if (!found && child.id === id) found = child; });
            return found;
        },
        querySelector(selector) {
            if (matches(main, selector)) return main;
            let found = null;
            walk(body, (child) => { if (!found && matches(child, selector)) found = child; });
            return found;
        },
        querySelectorAll(selector) {
            const out = [];
            walk(body, (child) => { if (matches(child, selector)) out.push(child); });
            return out;
        },
        addEventListener() {}
    };
    return { document, main };
}

/* ── module sandbox ───────────────────────────────────────────────────── */

function scenario(payload, options) {
    const opts = options || {};
    const dom = makeDom();
    const requested = [];
    const keys = [];
    const timers = { started: 0, cleared: 0, interval: 0 };

    const sandbox = {
        console: { debug() {}, warn() {}, error() {} },
        document: dom.document,
        mailSuiteToken() { return "test-token"; },
        mailAuthHeaders(token) { return { Authorization: "Bearer " + token }; },
        mailT(key, fallback, params) {
            keys.push(key);
            const text = String(fallback === null || fallback === undefined ? "" : fallback);
            if (!params) return text;
            return text.replace(/\{\s*\$?([A-Za-z0-9_]+)\s*\}/g, (raw, name) =>
                Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : raw);
        },
        fetch(url, request) {
            requested.push({ url, request });
            if (opts.ok === false) {
                return Promise.resolve({ ok: false, json: () => Promise.reject(new Error("no route")) });
            }
            return Promise.resolve({ ok: true, json: () => Promise.resolve(payload) });
        },
        setInterval(handler, ms) {
            timers.started += 1;
            timers.interval = ms;
            return { unref() {}, handler };
        },
        clearInterval() { timers.cleared += 1; }
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(SOURCE, sandbox);
    return { sandbox, dom, requested, keys, timers, G: sandbox.GBMailQueue };
}

async function settle() {
    for (let i = 0; i < 6; i += 1) {
        await new Promise((resolve) => setImmediate(resolve));
    }
}

function stripOf(dom) {
    return dom.document.getElementById("mail-queue-status");
}

function rows(strip) {
    return strip.querySelectorAll(".mail-queue-item");
}

function cell(row, selector) {
    return row.querySelector(selector) || { textContent: "" };
}

function entry(overrides) {
    return Object.assign({
        message_id: "<m1@example.test>",
        recipients: ["bob@example.test"],
        attempts: 1,
        created_epoch: NOW - 120,
        next_attempt_epoch: NOW + 60,
        last_error: "connection refused"
    }, overrides || {});
}

/* ── cases ────────────────────────────────────────────────────────────── */

async function testQueueReadsTheDocumentedRoute() {
    const run = scenario({ success: true, data: { now: NOW, queued: [entry()], dead: [] } });
    await settle();
    assert.strictEqual(run.G.route, ROUTE, "the strip reads the documented route");
    assert.strictEqual(run.requested[0].url, ROUTE, "the first request is the queue route");
    assert.strictEqual(
        run.requested[0].request.headers.Authorization,
        "Bearer test-token",
        "the queue route is called with the session token"
    );
    console.log("ok  the strip reads " + ROUTE + " with the session token");
}

async function testQueuedEntryRendersAgeAndNextRetry() {
    const run = scenario({
        success: true,
        data: {
            now: NOW,
            queued: [entry({ attempts: 1, created_epoch: NOW - 120, next_attempt_epoch: NOW + 60 })],
            dead: []
        }
    });
    await settle();
    const strip = stripOf(run.dom);
    assert.ok(strip, "the strip is created inside the mail layout");
    assert.strictEqual(run.dom.main.firstChild, strip, "the strip sits above the mailbox panes");
    assert.strictEqual(strip.hidden, false, "a queued message is visible");
    const list = rows(strip);
    assert.strictEqual(list.length, 1, "one queued message, one row");
    assert.strictEqual(cell(list[0], ".mail-queue-line").textContent, "queued 2 min · retry in 1 min");
    assert.strictEqual(cell(list[0], ".mail-queue-attempts").textContent, "1 failed attempt");
    assert.strictEqual(cell(list[0], ".mail-queue-recipients").textContent, "to bob@example.test");
    assert.strictEqual(list[0].dataset.messageId, "<m1@example.test>", "the row carries the spool Message-ID");
    assert.strictEqual(list[0].dataset.attempts, "1", "the row carries the attempt count");
    assert.strictEqual(list[0].dataset.dead, "0");

    // A repaint must not stack strips, and a replaced fragment gets a new one.
    run.G.render();
    assert.strictEqual(run.dom.main.children.length, 1, "a repaint keeps a single strip");
    run.dom.main.removeChild(strip);
    run.G.render();
    const rebuilt = stripOf(run.dom);
    assert.ok(rebuilt && rebuilt !== strip, "a replaced fragment gets a fresh strip");
    assert.strictEqual(rows(rebuilt).length, 1, "and it repaints from the last answer");
    console.log("ok  a queued entry renders \"queued 2 min · retry in 1 min\"");
}

async function testZeroAttemptsDiffersFromThree() {
    const run = scenario({
        success: true,
        data: {
            now: NOW,
            queued: [
                entry({ message_id: "<fresh@example.test>", attempts: 0, created_epoch: NOW - 30, next_attempt_epoch: NOW + 5 }),
                entry({ message_id: "<retried@example.test>", attempts: 3, created_epoch: NOW - 900, next_attempt_epoch: NOW - 10 })
            ],
            dead: []
        }
    });
    await settle();
    const list = rows(stripOf(run.dom));
    assert.strictEqual(list.length, 2);
    assert.strictEqual(cell(list[0], ".mail-queue-attempts").textContent, "not tried yet");
    assert.strictEqual(cell(list[0], ".mail-queue-line").textContent, "queued 30 s · retry in 5 s");
    assert.strictEqual(cell(list[1], ".mail-queue-attempts").textContent, "3 failed attempts");
    assert.strictEqual(cell(list[1], ".mail-queue-line").textContent, "queued 15 min · retry now");
    assert.strictEqual(list[0].dataset.attempts, "0", "the row carries the attempt count it rendered");
    assert.strictEqual(list[1].dataset.attempts, "3");
    assert.notStrictEqual(
        cell(list[0], ".mail-queue-attempts").textContent,
        cell(list[1], ".mail-queue-attempts").textContent,
        "0 attempts and 3 attempts must not read the same"
    );
    console.log("ok  0 attempts (\"not tried yet\") reads differently from 3 (\"3 failed attempts\")");
}

async function testDeadLetterIsAnnounced() {
    const run = scenario({
        success: true,
        data: {
            now: NOW,
            queued: [],
            dead: [
                entry({ message_id: "<dead@example.test>", attempts: 6, next_attempt_epoch: 0, last_error: "550 5.1.1 unknown user" })
            ]
        }
    });
    await settle();
    const strip = stripOf(run.dom);
    assert.strictEqual(strip.hidden, false, "a dead-letter keeps the strip visible");
    const deadLine = strip.querySelector(".mail-queue-dead");
    assert.strictEqual(deadLine.getAttribute("role"), "status", "the failure line is a status region");
    assert.strictEqual(deadLine.getAttribute("aria-live"), "polite", "and it is announced politely");
    assert.strictEqual(deadLine.hidden, false);
    assert.strictEqual(deadLine.textContent, "not sent — see the log");
    const list = rows(strip);
    assert.strictEqual(list.length, 1, "the refused message is still listed");
    assert.strictEqual(list[0].dataset.dead, "1");
    assert.strictEqual(cell(list[0], ".mail-queue-line").textContent, "not sent — see the log");
    console.log("ok  a dead-letter renders \"not sent — see the log\" in a role=status live line");
}

async function testDeadLetterCountAndEmptySpool() {
    const run = scenario({
        success: true,
        data: {
            now: NOW,
            queued: [],
            dead: [
                entry({ message_id: "<d1@example.test>", attempts: 6, next_attempt_epoch: 0 }),
                entry({ message_id: "<d2@example.test>", attempts: 6, next_attempt_epoch: 0 })
            ]
        }
    });
    await settle();
    const strip = stripOf(run.dom);
    assert.strictEqual(strip.querySelector(".mail-queue-dead").textContent, "2 messages were not sent — see the log");

    const empty = scenario({ success: true, data: { now: NOW, queued: [], dead: [] } });
    await settle();
    const emptyStrip = stripOf(empty.dom);
    assert.ok(emptyStrip, "the strip node exists so the live region can be announced");
    assert.strictEqual(emptyStrip.hidden, true, "an empty spool shows nothing");
    assert.strictEqual(emptyStrip.querySelector(".mail-queue-dead").textContent, "");
    console.log("ok  two dead letters read as a count, and an empty spool renders nothing");
}

async function testMissingRouteStaysSilent() {
    const run = scenario(null, { ok: false });
    await settle();
    const strip = stripOf(run.dom);
    assert.ok(strip, "the strip is built from the fetched payload, not from markup");
    assert.strictEqual(strip.hidden, true, "no queue route means no queue claim");
    assert.strictEqual(rows(strip).length, 0, "nothing is invented when the route is absent");
    console.log("ok  a build without the queue route shows no queue state");
}

async function testNumbersComeFromTheEntry() {
    const first = scenario({
        success: true,
        data: { now: NOW, queued: [entry({ created_epoch: NOW - 120, next_attempt_epoch: NOW + 60 })], dead: [] }
    });
    await settle();
    const firstLine = cell(rows(stripOf(first.dom))[0], ".mail-queue-line").textContent;
    assert.strictEqual(firstLine, "queued 2 min · retry in 1 min");

    // Same entry, later clock: the age and the wait must follow the data.
    const later = scenario({
        success: true,
        data: { now: NOW + 180, queued: [entry({ created_epoch: NOW - 120, next_attempt_epoch: NOW + 60 })], dead: [] }
    });
    await settle();
    const laterLine = cell(rows(stripOf(later.dom))[0], ".mail-queue-line").textContent;
    assert.strictEqual(laterLine, "queued 5 min · retry now");
    assert.notStrictEqual(laterLine, firstLine, "the text is computed, never hardcoded");

    // Re-fetch in the shipped module updates in place.
    const live = scenario({ success: true, data: { now: NOW, queued: [entry()], dead: [] } });
    await settle();
    live.sandbox.fetch = (url, request) => {
        live.requested.push({ url, request });
        return Promise.resolve({
            ok: true,
            json: () => Promise.resolve({
                success: true,
                data: { now: NOW + 600, queued: [entry({ created_epoch: NOW - 120, next_attempt_epoch: NOW + 900, attempts: 2 })], dead: [] }
            })
        });
    };
    await live.G.refresh();
    const updated = rows(stripOf(live.dom))[0];
    assert.strictEqual(cell(updated, ".mail-queue-line").textContent, "queued 12 min · retry in 5 min");
    assert.strictEqual(cell(updated, ".mail-queue-attempts").textContent, "2 failed attempts");
    console.log("ok  age and retry are computed from created_epoch / next_attempt_epoch");
}

async function testTemplateHasNoNumber() {
    const run = scenario({
        success: true,
        data: { now: NOW, queued: [entry()], dead: [entry({ message_id: "<gone@example.test>", attempts: 6, next_attempt_epoch: 0 })] }
    });
    await settle();
    const G = run.G;
    assert.strictEqual(G.duration(45), "45 s");
    assert.strictEqual(G.duration(125), "2 min");
    assert.strictEqual(G.duration(3600), "1 h");
    assert.strictEqual(G.duration(90_000), "1 d");
    const lines = G.lines(entry({ created_epoch: NOW - 240, next_attempt_epoch: NOW + 150 }), NOW);
    assert.strictEqual(lines.line, "queued 4 min · retry in 2 min");
    assert.strictEqual(lines.attempts, "1 failed attempt");
    assert.strictEqual(lines.dead, false);
    // The literal template may not carry a ready-made "2 min": every count is a
    // placeholder filled from the entry.
    assert.ok(!/\d+\s*(?:s\b|min\b|h\b|d\b|hours?\b|days?\b)/.test(SOURCE),
        "no duration literal in the module source");
    ["mail-queue-waiting", "mail-queue-dead", "mail-queue-duration-minutes"].forEach((key) => {
        assert.ok(run.keys.indexOf(key) !== -1, "the strip asks for " + key);
    });
    console.log("ok  the template holds no number; the strip asks for the i18n keys");
}

function testWholeMinutesUseTheSpoolClock() {
    const run = scenario({ success: true, data: { now: NOW, queued: [entry()], dead: [] } });
    const total = Number(run.timers.started);
    assert.strictEqual(total, 1, "the strip registers exactly one poll");
    assert.strictEqual(run.timers.interval, 60000, "it re-reads the spool once a minute");
    run.G.stop();
    assert.strictEqual(run.timers.cleared, 1, "stop() clears the poll");
    console.log("ok  one poll every 60 s, and stop() clears it");
}

(async function run() {
    await testQueueReadsTheDocumentedRoute();
    await testQueuedEntryRendersAgeAndNextRetry();
    await testZeroAttemptsDiffersFromThree();
    await testDeadLetterIsAnnounced();
    await testDeadLetterCountAndEmptySpool();
    await testMissingRouteStaysSilent();
    await testNumbersComeFromTheEntry();
    await testTemplateHasNoNumber();
    testWholeMinutesUseTheSpoolClock();
    console.log("\nwebtest-mail-queue-status: all assertions passed");
})().catch((error) => {
    console.error("webtest-mail-queue-status: FAILED");
    console.error(error && error.stack ? error.stack : error);
    process.exit(1);
});
