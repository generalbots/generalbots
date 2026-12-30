"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.resolve(__dirname, file), "utf8");
const branch = file => read("../../../../../botserver/crates/botsampledata/src/branch/" + file);
const fixture = branch("common/calendar.rs");
const common = branch("common/mod.rs");
assert.match(common, /mod calendar;/);
assert.match(common, /fn seed_calendar_extra\b[^}]*extras::calendar\([^}]*calendar::seed_schedule\(/);
const inventory = branch("inventory.rs").split('name: "calendar",')[1].split("},")[0];
assert.match(inventory, /planned_rows: 13,/);
const tables = branch("layers.rs").split("const CALENDAR_TABLES:")[1].split("];")[0];
for (const source of [inventory, tables]) assert.ok(source.includes('"calendar_resource_bookings"'));
for (const table of ["calendars", "calendar_shares", "calendar_events", "calendar_resource_bookings"]) {
    assert.ok(fixture.includes("INSERT INTO " + table + "\n") || fixture.includes("INSERT INTO " + table + " ("));
    assert.ok(fixture.includes('("' + table + '", '));
}
assert.equal(fixture.match(/ON CONFLICT \(id\) DO NOTHING/g).length, 4);
assert.match(fixture, /row_id\(branch, "calendar", key\)/);
assert.match(fixture, /id\("collab-event"\)/);
assert.match(fixture, /id\("resource-1"\)/);
assert.doesNotMatch(fixture, /reqwest|smtp|std::process/);

const banner = { classList: { remove() {}, add() {} },
    setAttribute(k,v) { this[k] = v; }, getAttribute(k) { return this[k]; } };
let reply, saves = 0, confirm, message, timer;
const context = vm.createContext({
    window: { gbT: key => key, setTimeout(fn) { timer = fn; }, clearTimeout() {} },
    document: { getElementById: () => banner, querySelectorAll: () => [] },
    fetch: async () => reply(), conflictBody: {}, t: key => key,
    formError(text) { message = text; }, calConfirm(_, yes) { confirm = yes; },
    sendEventSave() { saves++; }
});
vm.runInContext(read("../modules/09_conflict_preview.js"), context);
const api = context.window.CalendarConflicts;
const source = read("../modules/calendar-more.js");
vm.runInContext(source.slice(source.indexOf("function proceedAfterLocalCheck()"),
    source.indexOf("var proceedWithReview =")), context);
const settle = () => new Promise(resolve => setImmediate(resolve));
const slot = { start: 1000, end: 2000, calendarId: "team" };
const event = { id: "room", title: "Room", start_time: 1500, end_time: 2500 };
assert.equal(api.findLocal([event], 1000, 2000).length, 1);
assert.equal(api.findLocal([event], 1000, 1500).length, 0);
assert.equal(api.findLocal([event], 1000, 2000, "room").length, 0);
assert.equal(api.findLocal([{ ...event, busy_status: "free" }, { ...event, status: "cancelled" }], 1000, 2000).length, 0);

(async () => {
    for (reply of [
        () => new Response(null, { status: 403 }),
        () => new Response(null, { status: 503 }),
        () => { throw new Error("offline"); },
        () => Response.json({}),
        () => Response.json({ has_conflicts: false, conflicts: [event] }),
        () => Response.json({ has_conflicts: true, conflicts: [] })
    ]) {
        message = null;
        context.proceedAfterLocalCheck();
        api.preview(slot);
        timer();
        await settle();
        assert.equal(saves, 0);
        assert.equal(confirm, undefined);
        assert.ok(["calendar-free-slot-check-unavailable", "error-permission-denied"].includes(message));
        assert.equal(banner.textContent, message);
    }
    reply = () => Response.json({ has_conflicts: true, conflicts: [event] });
    context.proceedAfterLocalCheck();
    await settle();
    assert.equal(saves, 0);
    confirm();
    assert.equal(saves, 1);
    reply = () => Response.json({ has_conflicts: false, conflicts: [] });
    context.proceedAfterLocalCheck();
    await settle();
    assert.equal(saves, 2);
    console.log("Calendar #4731 conflict checks and fixture source contract passed");
})().catch(error => { console.error(error); process.exitCode = 1; });
