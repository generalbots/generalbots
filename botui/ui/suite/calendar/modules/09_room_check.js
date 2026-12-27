"use strict";

// #4081 — UI wiring for the room/participant check in the Calendar free-slot
// dialog. The model lives in `09_room_check_model.js`; this file only renders
// the room list, collects the draft and joins the existing search. A chosen
// room is checked in the same request as the participant calendars; a free
// answer stays a candidate and the quick-create save acknowledges it.
(function () {
    var model = window.CalendarRoomModel;
    if (!model) return;
    var state = { rooms: [], draft: null, token: 0, loaded: false, listError: false };

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function statusNode() {
        return document.getElementById("free-slot-room-status");
    }

    function setStatus(message, tone) {
        var node = statusNode();
        if (!node) return;
        node.textContent = message || "";
        if (tone) node.setAttribute("data-state", tone);
        else node.removeAttribute("data-state");
    }

    function fmtTime(value) {
        var at = new Date(value);
        if (typeof window.gbFormatTime === "function") return window.gbFormatTime(at);
        return at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    }

    function renderAlternatives(list, showEmpty) {
        var host = document.getElementById("free-slot-room-alternatives");
        if (!host) return;
        host.textContent = "";
        var rows = Array.isArray(list) ? list : [];
        if (!rows.length && showEmpty) {
            var none = document.createElement("li");
            none.textContent = t("calendar-room-none", "No feasible room alternative in this window.");
            host.appendChild(none);
            return;
        }
        rows.forEach(function (option) {
            var item = document.createElement("li");
            item.textContent = option.kind === "room"
                ? t("calendar-room-alt-room", "{room} at the same time", { room: option.roomName })
                : t("calendar-room-alt-time", "{room} at {time}", {
                    room: option.roomName,
                    time: fmtTime(option.start)
                });
            host.appendChild(item);
        });
    }

    function syncRoomCheckbox(roomId) {
        document.querySelectorAll("#free-slot-calendars input[type=checkbox]").forEach(function (box) {
            var isRoomBox = state.rooms.some(function (room) {
                return String(room.id) === String(box.value);
            });
            if (isRoomBox) box.checked = String(box.value) === String(roomId);
        });
    }

    function renderRooms() {
        var host = document.getElementById("free-slot-room-list");
        if (!host) return;
        host.textContent = "";
        if (state.listError) {
            setStatus(t("calendar-room-list-unavailable", "Room list could not be loaded. Times still check participants."), "unavailable");
            return;
        }
        if (!state.rooms.length) {
            setStatus(t("calendar-room-unsupported", "Room booking is not available in this deployment. Times still check participants."), "unsupported");
            return;
        }
        state.rooms.forEach(function (room) {
            var label = document.createElement("label");
            var box = document.createElement("input");
            box.type = "radio";
            box.name = "free-slot-room";
            box.value = room.id;
            box.checked = !!state.draft && String(state.draft.roomId) === String(room.id);
            box.setAttribute("aria-label", model.roomAria(room, state.draft));
            var name = document.createElement("span");
            name.textContent = model.roomName(room);
            label.appendChild(box);
            label.appendChild(name);
            var view = model.roomView(room, state.draft);
            box.disabled = !view.ok;
            if (!view.ok) {
                var note = document.createElement("span");
                note.className = "free-slot-room-note";
                note.textContent = model.feasibilityText(view);
                label.appendChild(note);
            }
            box.addEventListener("change", function () {
                if (!box.checked) return;
                syncRoomCheckbox(room.id);
                state.draft = model.saveDraft(model.applyRoomChange(
                    model.loadDraft() || state.draft || {}, room.id, state.rooms));
                setStatus(t("calendar-room-candidate", "Candidate time with {room}. Confirm to book.", {
                    room: model.roomName(room)
                }), "candidate");
            });
            host.appendChild(label);
        });
    }

    function collectParticipants() {
        var ids = [];
        document.querySelectorAll("#free-slot-calendars input[type=checkbox]").forEach(function (box) {
            if (box.checked && box.value && !state.rooms.some(function (room) {
                return String(room.id) === String(box.value);
            })) ids.push(box.value);
        });
        return ids;
    }

    function currentDraft() {
        var durationField = document.getElementById("free-slot-duration");
        var bufferField = document.getElementById("free-slot-buffer");
        var draft = model.loadDraft() || {};
        var participants = collectParticipants();
        return {
            title: draft.title || "",
            agenda: draft.agenda || "",
            roomId: draft.roomId || null,
            participantIds: participants,
            durationMinutes: Math.round(Number(durationField && durationField.value) || 30),
            bufferMinutes: Math.max(0, Math.round(Number(bufferField && bufferField.value) || 0)),
            timezone: draft.timezone || null,
            peopleCount: participants.length + 1,
            status: "candidate",
            revision: draft.revision || 0,
            reservation: draft.reservation || null
        };
    }

    function selectedRoom() {
        var byDraft = state.rooms.find(function (room) {
            return state.draft && String(state.draft.roomId) === String(room.id);
        });
        if (byDraft) return byDraft;
        var chosen = null;
        document.querySelectorAll('input[name="free-slot-room"]').forEach(function (box) {
            if (box.checked && !chosen) chosen = box.value;
        });
        return state.rooms.find(function (room) {
            return String(room.id) === String(chosen);
        }) || null;
    }

    function authHeaders() {
        var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
        if (!token && window.GBSession && typeof window.GBSession.token === "function") {
            token = window.GBSession.token() || "";
        }
        return token ? { Authorization: "Bearer " + token } : {};
    }

    function postSlots(body) {
        return fetch("/api/calendar/free-slots", {
            method: "POST",
            credentials: "same-origin",
            headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
            body: JSON.stringify(body)
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        });
    }

    function liveTransport() {
        return {
            recheck: function (candidate) { return postSlots(model.checkBody(candidate)); },
            recheckAll: function (candidate) {
                var body = model.checkBody(candidate);
                body.calendar_ids = state.rooms.map(function (room) { return room.id; })
                    .concat(candidate.attendeeCalendarIds).filter(function (id, index, all) {
                        return all.indexOf(id) === index;
                    });
                return postSlots(body);
            }
        };
    }

    function onSlotClick(event) {
        var button = event.target && event.target.closest && event.target.closest("#free-slot-results button[data-slot-start]");
        if (!button || !state.rooms.length) return;
        var room = selectedRoom();
        if (!room) {
            event.preventDefault();
            event.stopPropagation();
            setStatus(t("calendar-room-required", "Choose a room to check room and participants together"), "required");
            return;
        }
        var draft = model.saveDraft(currentDraft());
        state.draft = draft;
        var view = model.roomView(room, draft);
        if (!view.ok) {
            event.preventDefault();
            event.stopPropagation();
            setStatus(model.feasibilityText(view), "required");
            return;
        }
        var candidate = model.candidateFor(draft, room, {
            start: button.getAttribute("data-slot-start"),
            end: button.getAttribute("data-slot-end")
        });
        if (!candidate) return;
        event.preventDefault();
        event.stopPropagation();
        var token = ++state.token;
        setStatus(t("calendar-room-checking", "Checking the room and participants…"), "checking");
        renderAlternatives([]);
        model.verify(candidate, liveTransport(), state.rooms, draft).then(function (outcome) {
            if (token !== state.token) return;
            if (outcome.status === "candidate") {
                setStatus(t("calendar-room-available", "{room} is free for this time. Not booked yet.", {
                    room: candidate.roomName
                }), "candidate");
                if (window.CalendarFreeSlots && typeof window.CalendarFreeSlots.close === "function") {
                    window.CalendarFreeSlots.close();
                } else {
                    var modal = document.getElementById("calendar-free-slot-modal");
                    if (modal) modal.classList.add("hidden");
                }
                if (window.CalendarDirect && typeof window.CalendarDirect.openQuickCreate === "function") {
                    var startMinutes = candidate.start.getHours() * 60 + candidate.start.getMinutes();
                    window.CalendarDirect.openQuickCreate(candidate.start, startMinutes,
                        startMinutes + candidate.durationMinutes, {
                            start: candidate.start,
                            end: candidate.end,
                            calendarIds: candidate.calendarIds.slice(),
                            roomId: candidate.roomId,
                            roomName: candidate.roomName,
                            bufferMinutes: candidate.bufferMinutes
                        });
                }
                return;
            }
            if (outcome.status === "conflict") {
                setStatus(t("calendar-room-conflict", "{room} is no longer available. Your draft is kept.", {
                    room: candidate.roomName
                }), "conflict");
                renderAlternatives(outcome.alternatives, true);
                return;
            }
            if (outcome.status === "unsupported") {
                setStatus(t("calendar-room-unsupported", "Room booking is not available in this deployment. Times still check participants."), "unsupported");
                return;
            }
            setStatus(t("calendar-room-unavailable", "Room availability could not be checked. Your draft is kept."), "unavailable");
            renderAlternatives(outcome.alternatives || [], true);
        });
    }

    function fetchJson(url) {
        return fetch(url, { credentials: "same-origin", headers: authHeaders() })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            });
    }

    function calendarRows(data) {
        if (Array.isArray(data)) return data;
        return data && Array.isArray(data.calendars) ? data.calendars : [];
    }

    function resourceRows(data) {
        if (Array.isArray(data)) return data;
        return data && Array.isArray(data.resources) ? data.resources : [];
    }

    function loadCalendars() {
        if (state.loaded) return Promise.resolve(state.rooms);
        return Promise.all([
            fetchJson("/api/calendar/calendars").catch(function () { return null; }),
            fetchJson("/api/calendar/resources").catch(function () { return null; })
        ]).then(function (results) {
            var calData = results[0];
            var resData = results[1];
            if (!calData && !resData) {
                state.rooms = [];
                state.loaded = true;
                state.listError = true;
                renderRooms();
                return state.rooms;
            }
            var combined = calendarRows(calData).concat(resourceRows(resData));
            var split = model.splitCalendars(combined);
            state.rooms = split.rooms;
            state.draft = model.loadDraft() || state.draft;
            state.loaded = true;
            state.listError = false;
            renderRooms();
            return state.rooms;
        });
    }

    function install() {
        var form = document.getElementById("free-slot-form");
        if (form && !document.getElementById("free-slot-rooms")) {
            var fieldset = document.createElement("fieldset");
            fieldset.id = "free-slot-rooms";
            fieldset.className = "form-group free-slot-fieldset free-slot-rooms";
            var legend = document.createElement("legend");
            legend.textContent = t("calendar-room-title", "Rooms");
            var list = document.createElement("div");
            list.id = "free-slot-room-list";
            list.className = "free-slot-rooms-list";
            list.setAttribute("role", "radiogroup");
            list.setAttribute("aria-label", t("calendar-room-list-label", "Room availability, as a list"));
            var buffer = document.createElement("label");
            buffer.className = "free-slot-buffer";
            buffer.textContent = t("calendar-room-buffer", "Room turnaround (minutes)");
            var input = document.createElement("input");
            input.type = "number";
            input.id = "free-slot-buffer";
            input.min = "0";
            input.max = "1440";
            input.step = "5";
            var stored = model.loadDraft();
            input.value = String((stored && stored.bufferMinutes) || 0);
            buffer.appendChild(input);
            var status = document.createElement("p");
            status.id = "free-slot-room-status";
            status.className = "free-slot-room-status";
            status.setAttribute("role", "status");
            status.setAttribute("aria-live", "polite");
            var alternatives = document.createElement("ul");
            alternatives.id = "free-slot-room-alternatives";
            alternatives.className = "free-slot-room-alternatives";
            alternatives.setAttribute("aria-label", t("calendar-room-alternatives", "Closest alternatives"));
            alternatives.setAttribute("aria-live", "polite");
            fieldset.appendChild(legend);
            fieldset.appendChild(list);
            fieldset.appendChild(buffer);
            fieldset.appendChild(status);
            fieldset.appendChild(alternatives);
            var calendars = document.getElementById("free-slot-calendars");
            var group = calendars && calendars.parentNode;
            var host = group && group.parentNode;
            if (host && group.parentNode) host.insertBefore(fieldset, group.nextSibling);
            else form.insertBefore(fieldset, form.firstChild);
        }
        var results = document.getElementById("free-slot-results");
        if (results) results.addEventListener("click", onSlotClick, true);
        var open = document.getElementById("calendar-find-slot");
        if (open) open.addEventListener("click", loadCalendars);
        ["free-slot-duration", "free-slot-buffer"].forEach(function (id) {
            var field = document.getElementById(id);
            if (!field) return;
            field.addEventListener("change", function () {
                state.draft = model.saveDraft(currentDraft());
                renderRooms();
            });
        });
        document.addEventListener("keydown", function (event) {
            if (event.key === "Escape") {
                state.token++;
                renderAlternatives([]);
            }
        });
    }

    window.CalendarRoomCheck = {
        loadCalendars: loadCalendars,
        renderRooms: renderRooms,
        currentDraft: currentDraft,
        selectedRoom: selectedRoom
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", install);
    } else {
        install();
    }
})();
