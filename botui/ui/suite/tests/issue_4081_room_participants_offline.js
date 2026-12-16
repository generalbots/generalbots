#!/usr/bin/env node
"use strict";

// #4081 — offline regression for the Calendar room/participant check.
//   1. rooms are resource calendars and never counted as participants,
//   2. capacity, minimum duration and turnaround decide feasibility offline,
//   3. one free-slot request covers the room and every participant calendar,
//   4. resource time zones (including DST) travel with the candidate,
//   5. only a covered free window is a candidate; conflicts and missing data
//      are distinct, and a conflict keeps title/agenda/participants/duration,
//   6. a repeated confirmation shares one reservation, never two,
//   7. every new message exists in all ten locale catalogs.
const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const storage = new Map();
const sandbox = {
    console,
    Promise,
    Object,
    Array,
    String,
    JSON,
    Date,
    Math,
    Number,
    Intl,
    isFinite,
    document: {
        readyState: "loading",
        addEventListener() {},
        getElementById() { return null; },
        querySelectorAll() { return []; },
        createElement() { return { setAttribute() {}, appendChild() {}, addEventListener() {} }; },
    },
    window: {
        gbT(key, fallback, params) {
            return String(fallback).replace(/\{(\w+)\}/g, (all, name) =>
                params && params[name] !== undefined ? String(params[name]) : all);
        },
        sessionStorage: {
            getItem(key) { return storage.has(key) ? storage.get(key) : null; },
            setItem(key, value) { storage.set(key, value); },
        },
    },
};
sandbox.window.document = sandbox.document;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
const modulePath = path.join(__dirname, "..", "calendar", "modules", "09_room_check_model.js");
vm.runInContext(fs.readFileSync(modulePath, "utf8"), sandbox, { filename: "09_room_check_model.js" });
const roomCheck = sandbox.window.CalendarRoomModel;
assert(roomCheck, "the model must expose CalendarRoomModel");
const uiPath = path.join(__dirname, "..", "calendar", "modules", "09_room_check.js");
vm.runInContext(fs.readFileSync(uiPath, "utf8"), sandbox, { filename: "09_room_check.js" });
assert(sandbox.window.CalendarRoomCheck, "the UI module must expose CalendarRoomCheck");

const rooms = [
    { id: "room-a", name: "Aurora", kind: "resource", capacity: 6, turnaround_minutes: 10, min_duration_minutes: 30, timezone: "America/New_York" },
    { id: "room-b", name: "Boreal", type: "room", capacity: 10, turnaround_minutes: 5 },
    { id: "room-c", name: "Cirrus", is_resource: true, capacity: 8, turnaround_minutes: 10 },
    { id: "room-d", name: "Deneb", calendar_type: "resource", capacity: 2, turnaround_minutes: 10 },
];
const participants = [
    { id: "p-ana", name: "Ana" },
    { id: "p-bruno", name: "Bruno" },
    { id: "p-carla", name: "Carla" },
];
const split = roomCheck.splitCalendars(rooms.concat(participants));
assert.strictEqual(split.rooms.length, 4, "every resource calendar is a room");
assert.strictEqual(split.participants.length, 3, "people are not rooms");
assert.strictEqual(roomCheck.isRoom({ id: "x", kind: "calendar" }), false, "a normal calendar is not a room");

const baseDraft = {
    title: "Planning", agenda: "Roadmap", roomId: "room-a", participantIds: ["p-ana", "p-bruno"],
    durationMinutes: 45, bufferMinutes: 10, timezone: null,
};
assert.strictEqual(roomCheck.roomView(rooms[0], baseDraft).ok, true, "capacity 6 fits three people");
assert.strictEqual(roomCheck.roomView(rooms[3], baseDraft).reason, "capacity", "a two-seat room is undersized");
assert.strictEqual(roomCheck.roomView(rooms[0], Object.assign({}, baseDraft, { durationMinutes: 15 })).reason,
    "duration", "a room with a 30-minute minimum rejects a 15-minute booking");
assert.strictEqual(roomCheck.roomView(rooms[0], Object.assign({}, baseDraft, { bufferMinutes: 5 })).reason,
    "turnaround", "a 10-minute turnaround rejects a 5-minute buffer");
const feasible = roomCheck.feasibleRooms(rooms, baseDraft).map((room) => room.id);
assert.strictEqual(feasible.indexOf("room-d"), -1, "undersized rooms are not offered");
assert.strictEqual(feasible[0], "room-a", "smallest fitting room first");

const slot = { start: "2026-01-15T10:00:00.000Z", end: "2026-01-15T11:00:00.000Z" };
const candidate = roomCheck.candidateFor(baseDraft, rooms[0], slot);
assert.strictEqual(candidate.roomId, "room-a", "the room id binds to the candidate");
assert.strictEqual(candidate.calendarIds.join(","), "room-a,p-ana,p-bruno", "room and participants are checked together");
assert.strictEqual(candidate.end.toISOString(), "2026-01-15T10:45:00.000Z", "the requested duration wins over the wider free window");
assert.strictEqual(candidate.timezoneOffsetMinutes, -300, "January in New York is UTC-5");

const body = roomCheck.checkBody(candidate);
assert.strictEqual(body.calendar_ids.join(","), "room-a,p-ana,p-bruno");
assert.strictEqual(body.resource_id, "room-a", "the stable resource id travels with the request");
assert.strictEqual(body.duration_minutes, 45);
assert.strictEqual(body.buffer_minutes, 10);
assert.strictEqual(body.window_end, candidate.end.toISOString().replace("10:45", "10:55"),
    "the window includes the turnaround after the booking");
assert.strictEqual(body.max_slots, 1, "a confirmation only asks whether this exact window is free");

const summer = roomCheck.candidateFor(baseDraft, rooms[0], { start: "2026-07-15T10:00:00.000Z" });
assert.strictEqual(summer.timezoneOffsetMinutes, -240, "July in New York is UTC-4 (DST)");
const titled = roomCheck.candidateFor(Object.assign({}, baseDraft, { title: "Other title" }), rooms[0], slot);
assert.strictEqual(titled.key, candidate.key, "editing the title never creates a second reservation key");

const searched = candidate.calendarIds.length;
const freeResponse = {
    searched_calendars: searched,
    free_slots: [{ start: "2026-01-15T09:30:00.000Z", end: "2026-01-15T11:30:00.000Z" }],
    busy: [],
};
assert.strictEqual(roomCheck.interpret(freeResponse, candidate).status, "candidate", "a covered free window is only a candidate");
const roomBusy = {
    searched_calendars: searched,
    free_slots: [{ start: "2026-01-15T16:00:00.000Z", end: "2026-01-15T17:00:00.000Z" }],
    busy: [{ calendar_id: "room-a", title: "Board meeting", start: "2026-01-15T10:15:00.000Z", end: "2026-01-15T11:15:00.000Z" }],
};
const conflict = roomCheck.interpret(roomBusy, candidate);
assert.strictEqual(conflict.status, "conflict", "a late room booking is a conflict");
assert.strictEqual(conflict.busy[0].title, "Board meeting");
assert.strictEqual(roomCheck.interpret({ resource_supported: false }, candidate).status, "unsupported",
    "a deployment without resources is labelled, not assumed free");
assert.strictEqual(roomCheck.interpret({ searched_calendars: 1, free_slots: [] }, candidate).status, "unavailable",
    "a partial answer is unavailable data");
assert.strictEqual(roomCheck.interpret({ stale: true, free_slots: [] }, candidate).status, "unavailable",
    "a stale answer is not free");
assert.strictEqual(roomCheck.interpret(null, candidate).status, "unavailable", "a failed lookup is unavailable data");

const allRooms = {
    searched_calendars: 7,
    free_slots: [{ start: "2026-01-15T14:00:00.000Z", end: "2026-01-15T15:00:00.000Z" }],
    busy: [{ calendar_id: "room-b", title: "Standup", start: "2026-01-15T10:00:00.000Z", end: "2026-01-15T10:30:00.000Z" }],
};
const options = roomCheck.alternatives(allRooms, candidate, rooms, baseDraft);
assert.strictEqual(options[0].kind, "room", "the closest option is another free room at the same time");
assert.strictEqual(options[0].roomId, "room-c", "busy and undersized rooms are skipped");
assert(options.some((option) => option.kind === "time"), "later free windows are offered as alternatives");
assert.strictEqual(options.length <= 5, true, "the alternative list stays short");

const kept = roomCheck.preserveDraft(baseDraft, { roomId: "room-c" }, "conflict");
assert.strictEqual(kept.title, "Planning", "a late conflict keeps the title");
assert.strictEqual(kept.agenda, "Roadmap", "a late conflict keeps the agenda");
assert.strictEqual(kept.participantIds.join(","), "p-ana,p-bruno", "a late conflict keeps the participants");
assert.strictEqual(kept.durationMinutes, 45, "a late conflict keeps the requested duration");
assert.strictEqual(kept.bufferMinutes, 10, "a late conflict keeps the buffer");
assert.strictEqual(kept.status, "conflict");
assert.strictEqual(kept.revision, 1, "a preserved draft records a new revision");

const roomOnly = roomCheck.applyRoomChange(baseDraft, "room-c", rooms);
assert.strictEqual(roomOnly.roomId, "room-c", "a room-only change swaps the room");
assert.strictEqual(roomOnly.durationMinutes, 45, "a room-only change keeps the time and duration");
assert.strictEqual(roomOnly.agenda, "Roadmap", "a room-only change keeps the agenda");
assert.strictEqual(roomCheck.applyRoomChange(baseDraft, "missing", rooms).roomId, "room-a",
    "an unknown room never replaces the draft room");
const cancelled = roomCheck.cancelReservation(Object.assign({}, baseDraft, {
    reservation: { id: "evt-1" },
}));
assert.strictEqual(cancelled.status, "cancelled");
assert.strictEqual(cancelled.reservation, null, "a cancellation clears only the reservation");
assert.strictEqual(cancelled.title, "Planning", "a cancellation keeps the draft");

roomCheck.saveDraft(baseDraft);
assert.strictEqual(roomCheck.loadDraft().participantIds.join(","), "p-ana,p-bruno",
    "the draft survives in session storage");

function deferred() {
    let resolve;
    let reject;
    const promise = new Promise((done, fail) => { resolve = done; reject = fail; });
    return { promise, resolve, reject };
}

async function main() {
    const pending = deferred();
    let rechecks = 0;
    let creations = 0;
    const transport = {
        recheck() { rechecks += 1; return pending.promise; },
        create() {
            creations += 1;
            return Promise.resolve({ id: "evt-42", title: "Planning" });
        },
    };
    const cache = {};
    const first = roomCheck.confirmOnce(candidate, transport, cache);
    const second = roomCheck.confirmOnce(candidate, transport, cache);
    assert.strictEqual(first, second, "a repeated confirmation shares one promise");
    pending.resolve(freeResponse);
    const results = await Promise.all([first, second]);
    assert.strictEqual(rechecks, 1, "the room is rechecked once");
    assert.strictEqual(creations, 1, "two clicks never create two reservations");
    assert.strictEqual(results[0].status, "confirmed");
    assert.strictEqual(results[0].reservation.id, "evt-42");
    const third = await roomCheck.confirmOnce(candidate, transport, cache);
    assert.strictEqual(creations, 1, "a confirmed candidate stays acknowledged");
    assert.strictEqual(third.confirmed, true);

    let retries = 0;
    const retryTransport = {
        recheck() {
            retries += 1;
            return Promise.resolve(retries === 1 ? roomBusy : freeResponse);
        },
        create() { creations += 1; return Promise.resolve({ id: "evt-43" }); },
    };
    const retryCache = {};
    const lost = await roomCheck.confirmOnce(candidate, retryTransport, retryCache);
    assert.strictEqual(lost.status, "conflict", "the first claim loses the room");
    assert.strictEqual(lost.confirmed, false);
    assert.strictEqual(lost.candidate.key, candidate.key, "the losing candidate is returned with its draft");
    const retried = await roomCheck.confirmOnce(candidate, retryTransport, retryCache);
    assert.strictEqual(retried.status, "confirmed", "a conflict clears the cache so a corrected draft may retry");

    const unavailable = await roomCheck.verify(candidate, { recheck() { return Promise.reject(new Error("network")); } });
    assert.strictEqual(unavailable.status, "unavailable", "a failed lookup is shown as unavailable data");
    assert.strictEqual(unavailable.alternatives.length, 0, "a failed lookup offers no invented alternatives");

    let askedAll = false;
    const withAlternatives = await roomCheck.verify(candidate, {
        recheck() { return Promise.resolve(roomBusy); },
        recheckAll() { askedAll = true; return Promise.resolve(allRooms); },
    }, rooms, baseDraft);
    assert.strictEqual(withAlternatives.status, "conflict");
    assert.strictEqual(askedAll, true, "a conflict asks for all-room availability before suggesting options");
    assert.strictEqual(withAlternatives.alternatives[0].roomId, "room-c");
    assert(withAlternatives.alternatives.some((option) => option.kind === "time"),
        "the searched room's later windows are offered next to a free room");
}

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = [
    "calendar-room-fallback", "calendar-room-title", "calendar-room-capacity",
    "calendar-room-capacity-too-small", "calendar-room-duration", "calendar-room-turnaround",
    "calendar-room-buffer", "calendar-room-list-label", "calendar-room-unsupported",
    "calendar-room-required", "calendar-room-checking", "calendar-room-available",
    "calendar-room-conflict", "calendar-room-unavailable", "calendar-room-alt-room",
    "calendar-room-alt-time", "calendar-room-candidate",
    "calendar-room-list-unavailable", "calendar-room-none", "calendar-room-alternatives",
];
locales.forEach((locale) => {
    const catalog = fs.readFileSync(path.join(__dirname, "..", "..", "..", "..", "botlib", "locales", locale, "ui-productivity.ftl"), "utf8");
    keys.forEach((key) => {
        assert(catalog.includes("\n" + key + " = "), locale + " is missing " + key);
    });
});
const pt = fs.readFileSync(path.join(__dirname, "..", "..", "..", "..", "botlib", "locales", "pt-BR", "ui-productivity.ftl"), "utf8");
assert(pt.includes("Reserva de sala indisponível nesta instalação"), "pt-BR carries the long room sentence");
const en = fs.readFileSync(path.join(__dirname, "..", "..", "..", "..", "botlib", "locales", "en", "ui-productivity.ftl"), "utf8");
assert(en.includes("Room booking is not available in this deployment"), "English catalogs the unsupported label");

main().then(() => console.log("PASS calendar-room-participants"), (error) => {
    console.error(error);
    process.exitCode = 1;
});
