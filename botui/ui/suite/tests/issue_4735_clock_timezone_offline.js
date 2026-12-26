"use strict";
/* #4735 partial: execute actual Clock initialization and time-zone selection.
 * Run: node botui/ui/suite/tests/issue_4735_clock_timezone_offline.js
 * Synthetic DOM only, not signed-in desktop/browser UAT. No storage seeding.
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const script = fs.readFileSync(path.resolve(__dirname, "../clock/clock.js"), "utf8");
const now = Date.UTC(2026, 0, 1, 12, 34, 56);
class FixedDate extends Date {
    constructor(...args) { super(...(args.length ? args : [now])); }
    static now() { return now; }
}
function node() {
    const handlers = new Map();
    const classes = new Set();
    return {
        textContent: "", hidden: false, dataset: {},
        classList: {
            add(name) { classes.add(name); },
            toggle(name, value) { if (value) classes.add(name); else classes.delete(name); },
            contains(name) { return classes.has(name); },
        },
        addEventListener(name, handler) { handlers.set(name, handler); },
        emit(name) { handlers.get(name)(); },
    };
}
function boot(search, guess, listZones, noStorage = false) {
    const fields = new Map();
    const select = node();
    select.options = [];
    let selected = "";
    Object.defineProperty(select, "innerHTML", {
        set() { select.options = []; selected = ""; },
    });
    Object.defineProperty(select, "value", {
        get() { return selected; },
        set(value) { selected = select.options.some(o => o.value === value) ? value : ""; },
    });
    select.appendChild = option => {
        select.options.push(option);
        if (select.options.length === 1) selected = option.value;
    };
    fields.set("#gb-clock-tz", select);
    for (const id of [
        "#gb-clock-time", "#gb-clock-stopwatch", "#gb-clock-timer",
        ".gb-clock-tabs", "#gb-clock-digital", "#gb-clock-date", "#gb-clock-diff",
    ]) fields.set(id, node());
    const box = Object.assign(node(), {
        closest() { return null; },
        querySelector(id) { return fields.get(id) || null; },
        querySelectorAll() { return []; },
    });
    const document = {
        readyState: "complete",
        hidden: false,
        addEventListener() {},
        getElementById(id) { return id === "gb-clock-root" ? box : null; },
        createElement() { return {}; },
    };
    const window = {
        location: { search },
        sessionStorage: {
            getItem() { if (noStorage) throw Error("disabled"); return null; },
            setItem() { if (noStorage) throw Error("disabled"); },
        },
    };
    function dateTimeFormat(...args) {
        if (args.length === 0) return { resolvedOptions: () => ({ timeZone: guess }) };
        return new Intl.DateTimeFormat(...args);
    }
    const fakeIntl = {
        DateTimeFormat: dateTimeFormat,
        supportedValuesOf: listZones,
    };
    vm.runInNewContext(script, {
        window, document, Intl: fakeIntl, Date: FixedDate, URLSearchParams,
        setInterval() { return 1; }, clearInterval() {}, console,
    });
    return { select, box, fields };
}
function expected(zone) {
    return new Intl.DateTimeFormat([], {
        hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false,
        timeZone: zone,
    }).format(new Date(now));
}
const zones = () => ["America/New_York", "Asia/Calcutta", "Europe/London"];
const readTime = result => result.fields.get("#gb-clock-digital").textContent;
const local = boot("", "America/New_York", zones);
assert.equal(local.select.value, "America/New_York");
assert.equal(readTime(local), expected("America/New_York"));
assert.equal(local.select.options.filter(o => o.value === "UTC").length, 1);
local.select.value = "UTC";
local.select.emit("change");
assert.equal(readTime(local), expected("UTC"));

const explicit = boot("?timezone=UTC", "America/New_York", zones);
assert.equal(explicit.select.value, "UTC");
assert.equal(readTime(explicit), expected("UTC"));

const alias = boot("?timezone=Asia%2FKolkata", "America/New_York", zones);
assert.equal(alias.select.value, "Asia/Kolkata");
assert.equal(readTime(alias), expected("Asia/Kolkata"));

const invalid = boot("?timezone=unrecognized-zone", "America/New_York", zones);
assert.equal(invalid.select.value, "America/New_York");
assert.equal(readTime(invalid), expected("America/New_York"));
assert.equal(invalid.select.options.some(o => o.value === "unrecognized-zone"), false);

const widget = boot("?widget=1&timezone=UTC", "", () => [], true);
assert.equal(widget.select.value, "UTC");
assert.equal(readTime(widget), expected("UTC"));
assert.equal(widget.box.classList.contains("gb-clock-compact-view"), true);
assert.equal(widget.fields.get("#gb-clock-timer").hidden, true);

const noIntlList = boot("", "America/New_York", () => { throw Error("unavailable"); });
assert.equal(noIntlList.select.value, "America/New_York");
assert.equal(noIntlList.select.options.some(o => o.value === "UTC"), true);
const noGuess = boot("", "", zones);
assert.equal(noGuess.select.value, "UTC");
assert.equal(readTime(noGuess), expected("UTC"));
const duplicate = boot("", "UTC", () => ["America/New_York", "UTC", "UTC"]);
assert.equal(duplicate.select.options.filter(o => o.value === "UTC").length, 1);
assert.equal(readTime(duplicate), expected("UTC"));
const badGuess = boot("?timezone=" + "X".repeat(200), "unrecognized-zone", zones);
assert.equal(badGuess.select.value, "UTC");
assert.equal(badGuess.select.options.some(o => o.value.length > 128), false);
console.log("PASS: local zone, UTC switch, valid query/alias, invalid query fallback, widget query, and fallback paths");
