"use strict";

// #4081 — pure model behind the Calendar room/participant check. A room is a
// resource calendar: it has a stable id, a capacity and a turnaround. Selecting
// one folds its id into the same `POST /api/calendar/free-slots` request as the
// participant calendars, so one answer says whether the room AND the people are
// free. A free window is only a candidate; the quick-create save acknowledges
// the booking and (#4076) rechecks it with the same room id. A conflict keeps
// the draft — title, agenda, participants, duration and buffer.
(function () {
    var STORAGE_KEY = "gb.calendar.room-draft.v1";
    var PROTECTED = ["title", "agenda", "participantIds", "durationMinutes", "bufferMinutes", "timezone"];
    var state = { draft: null };

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function minutes(value) {
        var number = Number(value);
        return isFinite(number) ? number : 0;
    }

    function iso(value) {
        return new Date(value).toISOString();
    }

    function kind(calendar) {
        return String((calendar && (calendar.kind || calendar.type || calendar.calendar_type)) || "").toLowerCase();
    }

    // A deployment without resource support simply returns no room calendars.
    // Nothing here invents one; the dialog labels the gap instead.
    function isRoom(calendar) {
        if (!calendar || !calendar.id) return false;
        if (calendar.is_resource === true || calendar.isRoom === true || calendar.resource === true) return true;
        return kind(calendar) === "resource" || kind(calendar) === "room";
    }

    function splitCalendars(list) {
        var rows = Array.isArray(list) ? list : [];
        var rooms = [];
        var participants = [];
        rows.forEach(function (calendar) {
            if (!calendar || !calendar.id) return;
            if (isRoom(calendar)) rooms.push(calendar);
            else participants.push(calendar);
        });
        return { rooms: rooms, participants: participants };
    }

    function peopleCount(draft) {
        var source = draft || {};
        if (typeof source.peopleCount === "number") return Math.max(1, Math.round(source.peopleCount));
        return Math.max(1, (Array.isArray(source.participantIds) ? source.participantIds.length : 0) + 1);
    }

    // Pure feasibility: capacity, the room's own minimum booking and its
    // turnaround. `reason` is a translation key suffix, never a raw sentence.
    function roomView(room, draft) {
        var source = draft || {};
        var people = peopleCount(source);
        var duration = minutes(source.durationMinutes) || 30;
        var buffer = minutes(source.bufferMinutes);
        var capacity = minutes(room && room.capacity);
        var minimum = minutes(room && (room.min_duration_minutes || room.minDurationMinutes));
        var turnaround = minutes(room && (room.turnaround_minutes || room.turnaroundMinutes));
        if (capacity && people > capacity) return { ok: false, reason: "capacity", people: people, capacity: capacity };
        if (minimum && duration < minimum) return { ok: false, reason: "duration", minimum: minimum };
        if (turnaround && buffer < turnaround) return { ok: false, reason: "turnaround", turnaround: turnaround };
        return { ok: true, reason: "", people: people, capacity: capacity };
    }

    function feasibleRooms(rooms, draft) {
        return (Array.isArray(rooms) ? rooms : []).filter(function (room) {
            return roomView(room, draft).ok;
        }).sort(function (left, right) {
            var byCapacity = minutes(left.capacity) - minutes(right.capacity);
            if (byCapacity) return byCapacity;
            return String(left.name || "").localeCompare(String(right.name || ""));
        });
    }

    function roomName(room) {
        return (room && (room.name || room.title)) || t("calendar-room-fallback", "Room");
    }

    function roomAria(room, draft) {
        var view = roomView(room, draft);
        var parts = [roomName(room)];
        if (view.capacity) parts.push(t("calendar-room-capacity", "Fits {count} people", { count: view.capacity }));
        if (!view.ok) parts.push(feasibilityText(view));
        return parts.join(". ");
    }

    function feasibilityText(view) {
        if (view.reason === "capacity") {
            return t("calendar-room-capacity-too-small", "Too small for {count} people", { count: view.people });
        }
        if (view.reason === "duration") {
            return t("calendar-room-duration", "Needs at least {minutes} minutes", { minutes: view.minimum });
        }
        if (view.reason === "turnaround") {
            return t("calendar-room-turnaround", "Needs {minutes} minutes turnaround", { minutes: view.turnaround });
        }
        return "";
    }

    // Offset of a resource's own time zone at that instant. Intl handles DST,
    // so a room in America/New_York is -300 in January and -240 in July.
    function clockOffsetMinutes(date, timeZone) {
        var at = new Date(date);
        if (!timeZone) return -at.getTimezoneOffset();
        try {
            var parts = new Intl.DateTimeFormat("en-US", {
                timeZone: timeZone, hour12: false, year: "numeric", month: "2-digit",
                day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit"
            }).formatToParts(at);
            var map = {};
            parts.forEach(function (part) { map[part.type] = part.value; });
            var asUtc = Date.UTC(Number(map.year), Number(map.month) - 1, Number(map.day),
                Number(map.hour) % 24, Number(map.minute), Number(map.second));
            return Math.round((asUtc - at.getTime()) / 60000);
        } catch (error) {
            return -at.getTimezoneOffset();
        }
    }

    function alignedStart(value) {
        var start = new Date(value).getTime();
        return new Date(Math.ceil(start / 60000) * 60000);
    }

    // Candidate = a proposed booking. `key` is the idempotency identity used by
    // confirm(); it changes with room, time or the participant set and nothing
    // else — editing the title must not create a second reservation.
    function candidateFor(draft, room, slot, range) {
        if (!draft || !room || !room.id || !slot || !slot.start) return null;
        var start = alignedStart(slot.start);
        var duration = minutes(draft.durationMinutes) || 30;
        var end = new Date(start.getTime() + duration * 60000);
        var participantIds = (Array.isArray(draft.participantIds) ? draft.participantIds : []).slice();
        var calendarIds = [room.id].concat(participantIds).filter(function (id, index, all) {
            return id && all.indexOf(id) === index;
        });
        var timeZone = room.timezone || draft.timezone || null;
        return {
            roomId: room.id,
            roomName: roomName(room),
            attendeeCalendarIds: participantIds,
            calendarIds: calendarIds,
            start: start,
            end: end,
            durationMinutes: duration,
            bufferMinutes: minutes(draft.bufferMinutes),
            timezone: timeZone,
            timezoneOffsetMinutes: clockOffsetMinutes(start, timeZone),
            dayStartMinute: range && isFinite(range.dayStartMinute) ? range.dayStartMinute : 0,
            dayEndMinute: range && isFinite(range.dayEndMinute) ? range.dayEndMinute : 1440,
            key: [room.id, iso(start), iso(end), participantIds.slice().sort().join(",")].join("|")
        };
    }

    // One request checks the room and the participant calendars together.
    function checkBody(candidate) {
        var buffer = candidate.bufferMinutes || 0;
        return {
            calendar_ids: candidate.calendarIds.slice(),
            window_start: iso(candidate.start),
            window_end: iso(new Date(candidate.end.getTime() + buffer * 60000)),
            duration_minutes: candidate.durationMinutes,
            buffer_minutes: buffer,
            day_start_minute: candidate.dayStartMinute,
            day_end_minute: candidate.dayEndMinute,
            timezone_offset_minutes: candidate.timezoneOffsetMinutes,
            max_slots: 1,
            resource_id: candidate.roomId
        };
    }

    function overlap(start, end, block) {
        var blockStart = Date.parse(block && block.start);
        var blockEnd = Date.parse(block && block.end);
        return isFinite(blockStart) && isFinite(blockEnd) &&
            start.getTime() < blockEnd && end.getTime() > blockStart;
    }

    // Only a covered free window is a candidate. Every other answer is either a
    // conflict or unavailable data — never "free".
    function interpret(response, candidate) {
        if (!response || typeof response !== "object") return { status: "unavailable", reason: "error" };
        if (response.resource_supported === false || response.supported === false) {
            return { status: "unsupported", reason: "resources" };
        }
        if (response.stale === true) return { status: "unavailable", reason: "stale" };
        var expected = candidate.calendarIds.length;
        if (expected && isFinite(response.searched_calendars) && response.searched_calendars < expected) {
            return { status: "unavailable", reason: "scope" };
        }
        var busy = (Array.isArray(response.busy) ? response.busy : []).filter(function (block) {
            return block && String(block.calendar_id) === String(candidate.roomId);
        });
        if (busy.some(function (block) { return overlap(candidate.start, candidate.end, block); })) {
            return { status: "conflict", reason: "occupied", busy: busy };
        }
        var slots = Array.isArray(response.free_slots) ? response.free_slots : [];
        var covering = slots.filter(function (slot) {
            var start = Date.parse(slot && slot.start);
            var end = Date.parse(slot && slot.end);
            return isFinite(start) && isFinite(end) &&
                start <= candidate.start.getTime() && end >= candidate.end.getTime();
        });
        if (covering.length) return { status: "candidate", slot: covering[0] };
        return { status: "conflict", reason: "no-window" };
    }

    function sameTimeAlternatives(response, candidate, rooms, draft) {
        var busy = Array.isArray(response && response.busy) ? response.busy : [];
        return (Array.isArray(rooms) ? rooms : []).filter(function (room) {
            if (!room || !room.id || String(room.id) === String(candidate.roomId)) return false;
            if (!roomView(room, draft).ok) return false;
            return !busy.some(function (block) {
                return block && String(block.calendar_id) === String(room.id) &&
                    overlap(candidate.start, candidate.end, block);
            });
        }).slice(0, 3).map(function (room) {
            return {
                kind: "room", roomId: room.id, roomName: roomName(room),
                start: candidate.start, end: candidate.end
            };
        });
    }

    // Closest feasible alternatives: a free room at the same time first, then
    // the nearest free windows in the searched room.
    function alternatives(response, candidate, rooms, draft) {
        var current = candidate.start.getTime();
        var times = (Array.isArray(response && response.free_slots) ? response.free_slots : [])
            .filter(function (slot) {
                return slot && Date.parse(slot.start) !== current;
            })
            .map(function (slot) {
                return {
                    kind: "time", roomId: candidate.roomId, roomName: candidate.roomName,
                    start: new Date(slot.start), end: new Date(slot.end)
                };
            })
            .sort(function (left, right) {
                return Math.abs(left.start.getTime() - current) - Math.abs(right.start.getTime() - current);
            });
        return sameTimeAlternatives(response, candidate, rooms, draft).concat(times).slice(0, 5);
    }

    // A conflict is answered by two views: the searched room's own free
    // windows (times) and the all-room scan (same-time room alternatives).
    function closestAlternatives(searched, all, candidate, rooms, draft) {
        var roomOptions = sameTimeAlternatives(all, candidate, rooms, draft);
        var timeOptions = alternatives(searched, candidate, [], draft);
        return roomOptions.concat(timeOptions).slice(0, 5);
    }

    // Keep the human work in the draft when the room disappears. A room-only
    // change may replace the room, a cancellation clears the reservation, but
    // neither may blank the title, agenda, participants, duration or buffer.
    function preserveDraft(previous, patch, outcome) {
        var draft = Object.assign({}, previous || {});
        Object.keys(patch || {}).forEach(function (key) {
            draft[key] = patch[key];
        });
        PROTECTED.forEach(function (key) {
            if (previous && previous[key] !== undefined) draft[key] = previous[key];
        });
        draft.status = outcome || "candidate";
        draft.revision = ((previous && previous.revision) || 0) + 1;
        return draft;
    }

    function applyRoomChange(draft, roomId, rooms) {
        var known = (Array.isArray(rooms) ? rooms : []).some(function (room) {
            return String(room.id) === String(roomId);
        });
        if (!known) return draft;
        return preserveDraft(draft, { roomId: roomId }, "candidate");
    }

    function cancelReservation(draft) {
        var next = preserveDraft(draft, {}, "cancelled");
        next.reservation = null;
        return next;
    }

    // A confirmation is cached by candidate key: two clicks (or two concurrent
    // saves) share one recheck/create, so a room can never be booked twice for
    // the same key. A conflict clears the cache so a corrected draft may retry.
    function confirmOnce(candidate, transport, cache) {
        var store = cache || {};
        if (!candidate || !candidate.key) return Promise.reject(new Error("Missing candidate"));
        if (store[candidate.key]) return store[candidate.key];
        var promise = Promise.resolve().then(function () {
            return transport.recheck(candidate);
        }).then(function (response) {
            var outcome = interpret(response, candidate);
            if (outcome.status !== "candidate") {
                return Object.assign(outcome, { confirmed: false, candidate: candidate });
            }
            return Promise.resolve(transport.create(candidate)).then(function (ack) {
                return {
                    status: "confirmed", confirmed: true, candidate: candidate,
                    reservation: {
                        id: (ack && (ack.id || ack.event_id)) || null,
                        roomId: candidate.roomId,
                        start: candidate.start,
                        end: candidate.end
                    }
                };
            });
        }).catch(function () {
            return { status: "unavailable", reason: "error", confirmed: false, candidate: candidate };
        });
        store[candidate.key] = promise;
        promise.then(function (result) {
            if (!result.confirmed) delete store[candidate.key];
        });
        return promise;
    }

    function verify(candidate, transport, rooms, draft) {
        return Promise.resolve().then(function () {
            return transport.recheck(candidate);
        }).then(function (response) {
            var outcome = interpret(response, candidate);
            if (outcome.status === "conflict" && transport.recheckAll) {
                return Promise.resolve(transport.recheckAll(candidate)).then(function (all) {
                    outcome.alternatives = closestAlternatives(response, all, candidate, rooms, draft);
                    return outcome;
                }, function () {
                    outcome.alternatives = [];
                    return outcome;
                });
            }
            outcome.alternatives = [];
            return outcome;
        }).catch(function () {
            return { status: "unavailable", reason: "error", alternatives: [] };
        });
    }

    function saveDraft(draft) {
        state.draft = draft;
        try {
            window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(draft));
        } catch (error) {
            // Storage is optional; the in-memory draft still survives a conflict.
        }
        return draft;
    }

    function loadDraft() {
        if (state.draft) return state.draft;
        try {
            var raw = window.sessionStorage.getItem(STORAGE_KEY);
            if (raw) state.draft = JSON.parse(raw);
        } catch (error) {
            state.draft = null;
        }
        return state.draft;
    }

    window.CalendarRoomModel = {
        isRoom: isRoom,
        splitCalendars: splitCalendars,
        roomView: roomView,
        feasibleRooms: feasibleRooms,
        roomName: roomName,
        roomAria: roomAria,
        feasibilityText: feasibilityText,
        clockOffsetMinutes: clockOffsetMinutes,
        candidateFor: candidateFor,
        checkBody: checkBody,
        interpret: interpret,
        alternatives: alternatives,
        closestAlternatives: closestAlternatives,
        preserveDraft: preserveDraft,
        applyRoomChange: applyRoomChange,
        cancelReservation: cancelReservation,
        confirmOnce: confirmOnce,
        verify: verify,
        saveDraft: saveDraft,
        loadDraft: loadDraft
    };
})();
