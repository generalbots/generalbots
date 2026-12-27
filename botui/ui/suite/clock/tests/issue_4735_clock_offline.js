"use strict";
/* #4735 — offline regression for Clock MVP: timezone persistence, stopwatch
 * laps + reopen persistence, countdown timer, compact widget view and the
 * idempotent localStorage fixture. Run with:
 *   node botui/ui/suite/clock/tests/issue_4735_clock_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const FIXTURE = read("botui/ui/suite/clock/clock-fixture.js");
const CLOCK = read("botui/ui/suite/clock/clock.js");
const MODES = read("botui/ui/suite/clock/clock-modes.js");

function makeStorage(initial) {
    const map = new Map(Object.entries(initial || {}));
    return {
        getItem(key) { return map.has(key) ? map.get(key) : null; },
        setItem(key, value) { map.set(String(key), String(value)); },
        removeItem(key) { map.delete(String(key)); },
        _map: map,
    };
}

function makeClassList() {
    const set = new Set();
    return {
        add(name) { set.add(name); },
        remove(name) { set.delete(name); },
        contains(name) { return set.has(name); },
        toggle(name, force) {
            const next = force === undefined ? !set.has(name) : !!force;
            if (next) set.add(name); else set.delete(name);
            return next;
        },
    };
}

function makeElement(tag, id) {
    const listeners = Object.create(null);
    let inner = "";
    const children = [];
    const el = {
        tagName: String(tag || "DIV").toUpperCase(),
        id: id || "",
        value: "",
        textContent: "",
        hidden: false,
        disabled: false,
        attrs: Object.create(null),
        style: {},
        dataset: {},
        children,
        classList: makeClassList(),
        get innerHTML() { return inner; },
        set innerHTML(value) { inner = String(value); children.length = 0; },
        setAttribute(name, value) { this.attrs[name] = String(value); },
        getAttribute(name) { return this.attrs[name] == null ? null : this.attrs[name]; },
        appendChild(child) {
            if (child && typeof child === "object") {
                child.parentElement = this;
                children.push(child);
            }
            return child;
        },
        insertBefore(child, before) {
            const index = children.indexOf(before);
            if (index < 0) children.push(child); else children.splice(index, 0, child);
            return child;
        },
        addEventListener(type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
        dispatch(type, event) {
            (listeners[type] || []).forEach((handler) => handler(event));
        },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        closest() { return null; },
        focus() {},
        isConnected: true,
    };
    return el;
}

function gbT(key, fallback, params) {
    let text = fallback == null ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

function makeClockRoot(options) {
    options = options || {};
    const root = makeElement("div", "gb-clock-root");
    const selectors = {
        ".gb-clock-tabs": makeElement("div", "gb-clock-tabs"),
        "#gb-clock-time": makeElement("section", "gb-clock-time"),
        "#gb-clock-stopwatch": makeElement("section", "gb-clock-stopwatch"),
        "#gb-clock-timer": makeElement("section", "gb-clock-timer"),
        "#gb-clock-digital": makeElement("div", "gb-clock-digital"),
        "#gb-clock-date": makeElement("div", "gb-clock-date"),
        "#gb-clock-diff": makeElement("div", "gb-clock-diff"),
        "#gb-clock-tz": makeElement("select", "gb-clock-tz"),
        "#gb-clock-ask": makeElement("button", "gb-clock-ask"),
        "#gb-clock-status": makeElement("p", "gb-clock-status"),
    };
    const tz = selectors["#gb-clock-tz"];
    const options_ = [];
    tz.appendChild = function (child) {
        options_.push(child);
        this.children.push(child);
        return child;
    };
    const tabs = ["time", "stopwatch", "timer"].map((name) => {
        const tab = makeElement("button", "tab-" + name);
        tab.setAttribute("data-tab", name);
        return tab;
    });
    root.querySelector = (selector) => selectors[selector] || null;
    root.querySelectorAll = (selector) => (selector === ".gb-clock-tab" ? tabs : []);
    root.closest = (selector) => {
        if (String(selector).includes("gb-widget")) return options.widgetHost || null;
        return null;
    };
    root._selectors = selectors;
    root._tzOptions = options_;
    return root;
}

function makeModesRoot() {
    const root = makeElement("div", "gb-clock-root");
    const e = {
        "#gb-clock-sw-start": makeElement("button", "gb-clock-sw-start"),
        "#gb-clock-sw-lap": makeElement("button", "gb-clock-sw-lap"),
        "#gb-clock-sw-reset": makeElement("button", "gb-clock-sw-reset"),
        "#gb-clock-sw-display": makeElement("div", "gb-clock-sw-display"),
        "#gb-clock-sw-laps": makeElement("ul", "gb-clock-sw-laps"),
        "#gb-clock-t-min": makeElement("input", "gb-clock-t-min"),
        "#gb-clock-t-sec": makeElement("input", "gb-clock-t-sec"),
        "#gb-clock-t-error": makeElement("p", "gb-clock-t-error"),
        "#gb-clock-t-display": makeElement("div", "gb-clock-t-display"),
        "#gb-clock-t-fill": makeElement("div", "gb-clock-t-fill"),
        "#gb-clock-t-start": makeElement("button", "gb-clock-t-start"),
        "#gb-clock-t-reset": makeElement("button", "gb-clock-t-reset"),
    };
    e["#gb-clock-t-min"].value = "5";
    e["#gb-clock-t-sec"].value = "0";
    root.querySelector = (selector) => e[selector] || null;
    root._elements = e;
    return root;
}

function makeContext(options) {
    options = options || {};
    const storage = options.storage || makeStorage({ "gb-local-identity": "o1|u1" });
    const root = options.root || makeClockRoot();
    const listeners = Object.create(null);
    const intervals = new Map();
    let nextInterval = 1;
    const clock = { now: options.now || Date.now() };
    const document = {
        readyState: "loading",
        hidden: !!options.hidden,
        getElementById(id) { return id === "gb-clock-root" ? root : null; },
        querySelector() { return null; },
        createElement(tag) { return makeElement(tag); },
        addEventListener(type, handler) {
            (listeners[type] = listeners[type] || []).push(handler);
        },
    };
    const context = {
        console,
        document,
        localStorage: storage,
        location: { search: options.search || "" },
        Intl,
        JSON,
        Math,
        Number,
        String,
        Object,
        Array,
        Date: options.fakeDate || Date,
        RegExp,
        isNaN,
        isFinite,
        parseInt,
        parseFloat,
        encodeURIComponent,
        URLSearchParams,
        CustomEvent: function CustomEvent(type, init) {
            this.type = type;
            this.detail = init && init.detail;
        },
        gbT,
        setInterval(fn) {
            const id = nextInterval++;
            intervals.set(id, fn);
            return id;
        },
        clearInterval(id) { intervals.delete(id); },
        addEventListener() {},
        _root: root,
        _storage: storage,
        _clock: clock,
        _intervals: intervals,
        _runIntervals() { Array.from(intervals.values()).forEach((fn) => fn()); },
    };
    context.window = context;
    vm.createContext(context);
    return context;
}

function testFixture() {
    const ctx = makeContext();
    vm.runInContext(FIXTURE, ctx, { filename: "clock-fixture.js" });
    assert.strictEqual(ctx.GBClockFixture.wantsFixture("?fixture=1"), true);
    assert.strictEqual(ctx.GBClockFixture.wantsFixture("?widget=1&fixture=1"), true);
    assert.strictEqual(ctx.GBClockFixture.wantsFixture("?fixture=0"), false);
    const first = ctx.GBClockFixture.seed();
    assert.strictEqual(first.seededTimezone, true);
    assert.strictEqual(first.seededStopwatch, true);
    assert.strictEqual(ctx.localStorage.getItem("gb-timezone"), "America/New_York");
    const key = "gb-clock-stopwatch:o1|u1";
    const raw = ctx.localStorage.getItem(key);
    const saved = JSON.parse(raw);
    assert.strictEqual(saved.laps.length, 2, "fixture seeds two laps");
    assert.strictEqual(saved.accumulated, 12000, "fixture stopwatch is paused at 12s");
    assert.strictEqual(saved.s, "o1|u1", "fixture record carries the identity scope");
    const second = ctx.GBClockFixture.seed();
    assert.strictEqual(second.seededTimezone, false);
    assert.strictEqual(second.seededStopwatch, false);
    assert.strictEqual(ctx.localStorage.getItem(key), raw, "rerun does not duplicate laps");
    assert.strictEqual(JSON.parse(ctx.localStorage.getItem(key)).laps.length, 2);
    ctx.localStorage.setItem("gb-timezone", "Asia/Tokyo");
    ctx.localStorage.setItem(key, JSON.stringify({ accumulated: 1000, laps: [], s: "o1|u1" }));
    ctx.GBClockFixture.seed();
    assert.strictEqual(ctx.localStorage.getItem("gb-timezone"), "Asia/Tokyo", "existing zone kept");
    assert.strictEqual(JSON.parse(ctx.localStorage.getItem(key)).accumulated, 1000, "existing stopwatch kept");
}

function testTimezoneAndWidget() {
    const storage = makeStorage({ "gb-local-identity": "o1|u1" });
    const first = makeContext({ storage, hidden: true, search: "?fixture=1" });
    vm.runInContext(FIXTURE, first, { filename: "clock-fixture.js" });
    vm.runInContext(CLOCK, first, { filename: "clock.js" });
    first.GBClockApp.init();
    const firstRoot = first._root;
    const tz = firstRoot._selectors["#gb-clock-tz"];
    assert.strictEqual(tz.value, "America/New_York", "saved zone is selected");
    assert.ok(firstRoot._tzOptions.some((opt) => opt.value === "America/New_York"));
    const digital = firstRoot._selectors["#gb-clock-digital"];
    assert.match(digital.textContent, /^\d{2}:\d{2}:\d{2}$/, "hidden init paints a real clock");
    assert.notStrictEqual(digital.textContent, "--:--:--");
    assert.ok(firstRoot._selectors["#gb-clock-date"].textContent.includes("America/New_York"));
    tz.value = "Asia/Tokyo";
    tz.dispatch("change", { target: tz });
    assert.strictEqual(storage.getItem("gb-timezone"), "Asia/Tokyo", "timezone switch persists");
    assert.match(firstRoot._selectors["#gb-clock-diff"].textContent, /GMT\+9/);

    const reopened = makeContext({ storage, hidden: false, search: "" });
    vm.runInContext(CLOCK, reopened, { filename: "clock.js" });
    reopened.GBClockApp.init();
    assert.strictEqual(
        reopened._root._selectors["#gb-clock-tz"].value,
        "Asia/Tokyo",
        "timezone selection survives reopen",
    );

    const widgetRoot = makeClockRoot({ widgetHost: { __gbWindowParams: {} } });
    const widget = makeContext({ storage: makeStorage({ "gb-local-identity": "o1|u1" }), root: widgetRoot, search: "" });
    vm.runInContext(CLOCK, widget, { filename: "clock.js" });
    widget.GBClockApp.init();
    assert.ok(widgetRoot.classList.contains("gb-clock-compact-view"), "injected widget renders compact");
    assert.match(
        widgetRoot._selectors["#gb-clock-digital"].textContent,
        /^\d{2}:\d{2}:\d{2}$/,
        "injected widget paints time",
    );
}

function openModes(storage, now, root) {
    const ctx = makeContext({
        storage,
        root,
        fakeDate: { now: () => now.value },
    });
    vm.runInContext(FIXTURE, ctx, { filename: "clock-fixture.js" });
    vm.runInContext(MODES, ctx, { filename: "clock-modes.js" });
    return ctx;
}

function testStopwatch() {
    const storage = makeStorage({ "gb-local-identity": "o1|u1" });
    const now = { value: 1_700_000_000_000 };
    const rootA = makeModesRoot();
    const a = openModes(storage, now, rootA);
    a.GBClockFixture.seed();
    a.GBClockApp.stopwatch.bind(rootA);
    const aEl = rootA._elements;
    assert.strictEqual(aEl["#gb-clock-sw-display"].textContent, "00:12.0", "fixture restores elapsed time");
    assert.strictEqual(aEl["#gb-clock-sw-laps"].children.length, 2, "fixture restores laps");
    assert.strictEqual(aEl["#gb-clock-sw-start"].textContent, "Start");
    assert.strictEqual(aEl["#gb-clock-sw-lap"].disabled, true, "lap disabled when paused");
    assert.strictEqual(aEl["#gb-clock-sw-laps"].children[0].children[1].textContent, "00:07.0");
    assert.strictEqual(aEl["#gb-clock-sw-laps"].children[1].children[1].textContent, "00:05.0");

    aEl["#gb-clock-sw-start"].dispatch("click");
    assert.strictEqual(aEl["#gb-clock-sw-lap"].disabled, false, "lap enabled while running");
    assert.strictEqual(aEl["#gb-clock-sw-start"].textContent, "Pause");
    now.value += 3000;
    a._runIntervals();
    assert.strictEqual(aEl["#gb-clock-sw-display"].textContent, "00:15.0");
    aEl["#gb-clock-sw-lap"].dispatch("click");
    assert.strictEqual(aEl["#gb-clock-sw-laps"].children.length, 3, "lap adds one row");
    assert.strictEqual(aEl["#gb-clock-sw-laps"].children[0].children[1].textContent, "00:03.0");
    let saved = JSON.parse(storage.getItem("gb-clock-stopwatch:o1|u1"));
    assert.strictEqual(saved.laps.length, 3, "lap is persisted");
    assert.strictEqual(saved.laps[2].split, 3000);
    aEl["#gb-clock-sw-start"].dispatch("click");
    assert.strictEqual(aEl["#gb-clock-sw-start"].textContent, "Start");
    a.GBClockApp.stopwatch.destroy();

    now.value += 10_000;
    const rootB = makeModesRoot();
    const b = openModes(storage, now, rootB);
    b.GBClockApp.stopwatch.bind(rootB);
    const bEl = rootB._elements;
    assert.strictEqual(bEl["#gb-clock-sw-display"].textContent, "00:15.0", "paused stopwatch stays paused on reopen");
    assert.strictEqual(bEl["#gb-clock-sw-laps"].children.length, 3, "laps survive reopen");
    assert.strictEqual(bEl["#gb-clock-sw-lap"].disabled, true, "lap stays disabled after reopen");

    bEl["#gb-clock-sw-start"].dispatch("click");
    now.value += 5000;
    b.GBClockApp.stopwatch.destroy();
    now.value += 2000;
    const rootC = makeModesRoot();
    const c = openModes(storage, now, rootC);
    c.GBClockApp.stopwatch.bind(rootC);
    assert.strictEqual(rootC._elements["#gb-clock-sw-display"].textContent, "00:22.0", "running stopwatch continues across reopen");
    assert.strictEqual(rootC._elements["#gb-clock-sw-start"].textContent, "Pause");
    rootC._elements["#gb-clock-sw-reset"].dispatch("click");
    assert.strictEqual(storage.getItem("gb-clock-stopwatch:o1|u1"), null, "reset clears persistence");
}

function testTimer() {
    const storage = makeStorage({ "gb-local-identity": "o1|u1" });
    const now = { value: 1_700_000_000_000 };
    const root = makeModesRoot();
    const ctx = openModes(storage, now, root);
    ctx.GBClockApp.timer.bind(root);
    const el = root._elements;
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "05:00");
    assert.strictEqual(el["#gb-clock-t-error"].hidden, true);
    el["#gb-clock-t-min"].value = "0";
    el["#gb-clock-t-sec"].value = "0";
    el["#gb-clock-t-sec"].dispatch("input");
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "--:--");
    assert.strictEqual(el["#gb-clock-t-error"].hidden, false);
    assert.strictEqual(el["#gb-clock-t-min"].getAttribute("aria-invalid"), "true");
    el["#gb-clock-t-sec"].value = "2";
    el["#gb-clock-t-sec"].dispatch("input");
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "00:02");
    assert.strictEqual(el["#gb-clock-t-error"].hidden, true);
    el["#gb-clock-t-start"].dispatch("click");
    assert.strictEqual(el["#gb-clock-t-start"].textContent, "Pause");
    now.value += 1000;
    ctx._runIntervals();
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "00:01");
    now.value += 2000;
    ctx._runIntervals();
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "00:00");
    assert.strictEqual(el["#gb-clock-t-start"].textContent, "Start");
    assert.ok(el["#gb-clock-t-display"].classList.contains("done"));
    el["#gb-clock-t-reset"].dispatch("click");
    assert.strictEqual(el["#gb-clock-t-display"].textContent, "00:02");
}

function testLocaleKeys() {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    locales.forEach((locale) => {
        const catalog = read("botlib/locales/" + locale + "/clock.ftl");
        assert.match(catalog, /^clock-lap-action\s*=\s*\S/m, locale + " has clock-lap-action");
    });
    assert.ok(read("botui/ui/suite/clock/clock.html").includes('data-i18n="clock-lap-action"'));
}

testFixture();
testTimezoneAndWidget();
testStopwatch();
testTimer();
testLocaleKeys();
console.log("issue 4735 Clock MVP offline regression: PASS");
