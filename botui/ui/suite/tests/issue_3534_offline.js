#!/usr/bin/env node
"use strict";

/*
 * #3534 — offline contract for the time-clock next valid punch and the
 * reconciled workday timeline. No server, browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3534_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

class E {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.className = "";
        this.children = [];
        this.listeners = {};
        this.options = [];
        this.value = "";
        this.textContent = "";
        this.disabled = false;
        this.hidden = false;
        this.classList = {
            _o: this,
            add(name) { this._o.className = (String(this._o.className) + " " + name).trim(); },
            remove(name) { this._o.className = (" " + this._o.className + " ").replace(" " + name + " ", " ").trim(); },
            toggle(name, force) {
                if (force === false) this.remove(name);
                else if (force === true) this.add(name);
                else if (this.contains(name)) this.remove(name);
                else this.add(name);
            },
            contains(name) { return (" " + this._o.className + " ").indexOf(" " + name + " ") !== -1; },
        };
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "id") this.id = String(value);
    }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    removeAttribute(name) { delete this.attributes[name]; if (name === "name") this.name = ""; }
    addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
    dispatchEvent(event) {
        const type = event && event.type ? event.type : event;
        (this.listeners[type] || []).slice().forEach((handler) => handler(event));
    }
    click() { this.dispatchEvent({ type: "click", target: this, preventDefault() {}, stopPropagation() {} }); }
    appendChild(child) {
        child.parentNode = this;
        this.children.push(child);
        if (String(child.tagName).toUpperCase() === "OPTION") this.options.push(child);
        return child;
    }
    remove(index) {
        const removed = this.options.splice(index, 1)[0];
        this.children = this.children.filter((node) => node !== removed);
    }
    focus() {}
    closest() { return null; }
    querySelector() { return null; }
    querySelectorAll() { return []; }
}

function makeDocument() {
    const ids = {};
    const document = {
        readyState: "complete",
        body: new E("body"),
        _listeners: {},
        createElement(tag) { return new E(tag); },
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener(type, handler) { (document._listeners[type] = document._listeners[type] || []).push(handler); },
        register(id, element) { element.id = id; element.setAttribute("id", id); ids[id] = element; return element; },
    };
    return document;
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function bootTimeclock(fetchImpl) {
    const document = makeDocument();
    const select = new E("select");
    select.name = "employee_id";
    const placeholder = new E("option");
    placeholder.value = "";
    placeholder.textContent = "Choose an employee…";
    select.options = [placeholder];
    select.children = [placeholder];
    document.register("tc-punch-employee", select);
    const manual = new E("input");
    manual.hidden = true;
    manual.disabled = true;
    document.register("tc-punch-employee-manual", manual);
    const status = new E("p");
    document.register("tc-punch-status", status);
    const overtime = new E("select");
    const otPlaceholder = new E("option");
    otPlaceholder.value = "";
    overtime.options = [otPlaceholder];
    overtime.children = [otPlaceholder];
    document.register("tc-employee", overtime);
    document.register("tc-employee-manual", new E("input"));
    document.register("tc-ot-open", new E("button"));
    document.register("tc-ot-cancel", new E("button"));
    const form = new E("form");
    form.elements = [];
    document.register("tc-ot-form", form);
    ["tc-ot-modal", "tc-status", "tc-clock", "tc-date", "tc-zone"].forEach((id) => document.register(id, new E(id === "tc-status" ? "p" : "div")));

    const dispatched = [];
    const body = document.body;
    const originalDispatch = body.dispatchEvent.bind(body);
    body.dispatchEvent = (event) => {
        if (event && event.type === "tc-punch-changed") dispatched.push(event.type);
        return originalDispatch(event);
    };

    const sandbox = {
        document,
        console: { log() {}, warn() {}, error() {} },
        fetch: fetchImpl,
        setInterval() { return 0; },
        clearInterval() {},
        setTimeout(callback) { if (callback) callback(); return 0; },
        clearTimeout() {},
        CustomEvent: class CustomEvent {
            constructor(type) { this.type = String(type); }
        },
        Date,
        Intl,
        gbFormatDate: () => "today",
        GBAppLifecycle: { begin() {}, interval() {} },
        gbT: (key, fallback) => String(fallback === undefined ? key : fallback),
    };
    sandbox.window = sandbox;
    vm.runInContext(read("botui/ui/suite/timeclock/timeclock.js"), vm.createContext(sandbox), {
        filename: "timeclock/timeclock.js",
    });
    return { select, manual, status, overtime, open: document.getElementById("tc-ot-open"), dispatched };
}

function testEmployeeSelector() {
    const booted = bootTimeclock(async () => ({
        ok: true,
        json: async () => ({ items: [{ id: "e1", name: "Ana" }, { id: "e2", name: "Bia" }] }),
    }));
    return flush().then(() => {
        assert.strictEqual(booted.select.options.length, 3, "placeholder plus every employee is listed");
        assert.deepStrictEqual(booted.select.options.slice(1).map((option) => option.value), ["e1", "e2"]);
        assert.strictEqual(booted.select.hidden, false, "the punch select is visible");
        assert.strictEqual(booted.select.disabled, false, "the punch select is enabled");
        assert.strictEqual(booted.manual.hidden, true, "the manual id fallback is hidden when a list exists");
        assert.strictEqual(booted.status.textContent, "", "a successful load clears the punch status");
        booted.select.value = "e2";
        booted.select.dispatchEvent({ type: "change" });
        assert.strictEqual(booted.dispatched.length, 1, "choosing an employee refreshes the dashboard");
    });
}

function testManualFallback() {
    const empty = bootTimeclock(async () => ({ ok: true, json: async () => ({ items: [] }) }));
    return flush().then(() => {
        assert.strictEqual(empty.select.options.length, 1, "no phantom employees are added");
        assert.strictEqual(empty.select.hidden, true, "the empty select is hidden");
        assert.strictEqual(empty.select.disabled, true, "the empty select cannot be submitted");
        assert.strictEqual(empty.manual.hidden, false, "an employee id can still be entered manually");
        assert.strictEqual(empty.manual.disabled, false, "the manual id field is enabled");
        assert(/employee id/i.test(empty.status.textContent), "the fallback is explained");

        const failed = bootTimeclock(async () => Promise.reject(new Error("offline")));
        return flush().then(() => {
            assert.strictEqual(failed.manual.hidden, false, "a failed load offers the manual id");
            assert(/employee id/i.test(failed.status.textContent), "the failure names the manual fallback");
        });
    });
}

function testOvertimeFallbackStillWorks() {
    const booted = bootTimeclock(async () => ({
        ok: true,
        json: async () => ({ items: [{ id: "e1", name: "Ana" }] }),
    }));
    return flush().then(() => {
        booted.open.click();
        return flush().then(() => {
            assert.strictEqual(booted.overtime.options.length, 2, "the overtime selector keeps its employee list");
        });
    });
}

function testSourceContracts() {
    const workday = read("botserver/crates/botclock/src/workday.rs");
    assert(workday.includes("pub fn valid_next_kinds"), "the workday names the next valid punch");
    assert(workday.includes("pub fn is_valid_next"), "the workday validates a punch against the sequence");
    assert(workday.includes("pub fn reconcile_at"), "the workday reconciles at a point in time");
    assert(workday.includes("worked_min") && workday.includes("break_min"), "the timeline reports both totals");
    assert(workday.includes("alternatives"), "the timeline exposes legal alternatives");

    const punch = read("botserver/crates/botclock/src/punch.rs");
    assert(punch.includes("pub fn as_str"), "punch kinds have a canonical name");
    assert(punch.includes("pub fn from_kind_str"), "legacy punch names are accepted");

    const handlers = read("botserver/crates/bottimeclock/src/handlers.rs");
    assert(handlers.includes("ensure_next_punch"), "the API rejects an invalid sequence");
    assert(handlers.includes("reconcile_record"), "a punch reconciles the day's record");
    assert(handlers.includes("pub async fn list_events"), "events can be listed for the timeline");
    assert(read("botserver/crates/bottimeclock/src/routes.rs").includes("/api/timeclock/events"), "the events route is mounted");

    const fragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_workday.rs");
    assert(fragment.includes("timeline.next_kind"), "the fragment renders the next valid punch");
    assert(fragment.includes('hx-include="#tc-punch-employee, #tc-punch-employee-manual"'), "the fragment carries the employee selection");
    assert(fragment.includes("worked_min") && fragment.includes("break_min"), "the fragment renders reconciled totals");
    const routes = read("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
    assert(routes.includes("dashboard_markup") && routes.includes("today_markup"), "the dashboard and today routes share the workday model");
    assert(!routes.includes("08:02"), "the old hardcoded timeline is gone");

    const html = read("botui/ui/suite/timeclock/timeclock.html");
    assert(html.includes('id="tc-punch-employee"'), "the dashboard exposes an employee selector");
    assert(html.includes('id="tc-punch-employee-manual"'), "the dashboard keeps the manual employee fallback");
    assert(html.includes('id="tc-punch-status"'), "the punch result has a status region");
    assert(html.includes('hx-include="#tc-punch-employee, #tc-punch-employee-manual"'), "the dashboard includes the selected employee");

    const js = read("botui/ui/suite/timeclock/timeclock.js");
    assert(js.includes("fillEmployeeSelect"), "the employee loading is shared");
    assert(js.includes("loadPunchEmployees"), "the punch selector loads employees");
    assert(js.includes("dispatchPunchChanged"), "a selection refresh is dispatched");
    assert(js.includes("tc-punch-changed"), "the dashboard listens for the refresh event");
    assert(js.includes("useManualSelect"), "the manual fallback is preserved");

    const css = read("botui/ui/suite/timeclock/timeclock.css");
    assert(css.includes(".tc-punch-employee"), "the option card has styles");
    assert(css.includes(".tc-tl-in"), "timeline entries have styles");

    for (const locale of LOCALES) {
        const catalog = read(`botlib/locales/${locale}/timeclock.ftl`);
        for (const key of [
            "timeclock-next-punch",
            "timeclock-punch-in",
            "timeclock-punch-out",
            "timeclock-break-start",
            "timeclock-break-end",
            "timeclock-worked-today",
            "timeclock-break-today",
            "timeclock-timeline-title",
            "timeclock-timeline-empty",
            "timeclock-select-employee",
        ]) {
            assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
        }
    }
}

async function main() {
    testSourceContracts();
    await testEmployeeSelector();
    await testManualFallback();
    await testOvertimeFallbackStillWorks();
    console.log("issue #3534 offline: PASS (next valid punch, workday timeline, employee fallback)");
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
