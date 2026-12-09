"use strict";

// #3156 — the sidebar's Import/Export buttons pointed at `/api/calendar/import`
// and `/api/calendar/export.ics`, which are not routes the server registers
// (`botcalendar/src/ui_list.rs:248-273` exposes the per-calendar
// `/api/calendar/calendars/:id/{export,import}` pair instead). This module
// talks to the real routes: calendar list first, then the chosen calendar.
(function () {
    var calendarsPromise = null;

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
        return fallback;
    }

    function token() {
        try {
            if (typeof window.getGBAccessToken === "function") return window.getGBAccessToken();
            return window.localStorage ? localStorage.getItem("gb-access-token") || "" : "";
        } catch (err) {
            return "";
        }
    }

    function authHeaders(extra) {
        var value = token();
        var headers = extra ? Object.assign({}, extra) : {};
        if (value) headers.Authorization = "Bearer " + value;
        return headers;
    }

    function toast(message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(t("nav-calendar", "Calendar"), message, kind || "info");
        }
    }

    function status(text) {
        var el = document.getElementById("import-result");
        if (el) el.textContent = text || "";
    }

    function calendars() {
        if (!calendarsPromise) {
            calendarsPromise = fetch("/api/calendar/calendars", { headers: authHeaders() })
                .then(function (r) {
                    if (!r.ok) throw new Error("HTTP " + r.status);
                    return r.json();
                })
                .then(function (data) {
                    var list = Array.isArray(data) ? data : [];
                    if (!list.length) calendarsPromise = null;
                    return list;
                })
                .catch(function (err) {
                    calendarsPromise = null;
                    console.warn("[calendar] calendar list unavailable", err);
                    return [];
                });
        }
        return calendarsPromise;
    }

    function primary(list) {
        return list.filter(function (cal) { return cal && cal.is_primary; })[0] || list[0] || null;
    }

    function resolveCalendarId(preferred) {
        if (preferred) return Promise.resolve(preferred);
        var fromDom = document.querySelector(".calendar-item[data-calendar-id]");
        if (fromDom) return Promise.resolve(fromDom.getAttribute("data-calendar-id"));
        return calendars().then(function (list) {
            var cal = primary(list);
            return cal ? cal.id : "";
        });
    }

    function fileName() {
        return "calendar.ics";
    }

    function saveBlob(blob) {
        var url = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = fileName();
        link.rel = "noopener";
        document.body.appendChild(link);
        link.click();
        link.remove();
        window.setTimeout(function () { URL.revokeObjectURL(url); }, 4000);
    }

    function exportCalendar() {
        return resolveCalendarId("").then(function (calendarId) {
            if (!calendarId) throw new Error("no calendar");
            return fetch("/api/calendar/calendars/" + encodeURIComponent(calendarId) + "/export",
                { headers: authHeaders({ Accept: "text/calendar" }) });
        }).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.blob();
        }).then(saveBlob).catch(function (err) {
            console.warn("[calendar] export failed", err);
            toast(t("calendar-export-failed", "Could not export the calendar."), "error");
        });
    }

    function populateSelect() {
        var select = document.getElementById("ical-calendar-select");
        if (!select) return;
        calendars().then(function (list) {
            var current = select.value;
            select.textContent = "";
            var placeholder = document.createElement("option");
            placeholder.value = "";
            placeholder.textContent = t("calendar-default-calendar", "Default Calendar");
            select.appendChild(placeholder);
            list.forEach(function (cal) {
                var option = document.createElement("option");
                option.value = cal.id;
                option.textContent = cal.name || cal.id;
                select.appendChild(option);
            });
            var cal = primary(list);
            select.value = current || (cal ? cal.id : "");
        });
    }

    function readFile(input) {
        return new Promise(function (resolve, reject) {
            var file = input && input.files ? input.files[0] : null;
            if (!file) {
                reject(new Error("no file"));
                return;
            }
            var reader = new FileReader();
            reader.onerror = function () { reject(new Error("unreadable file")); };
            reader.onload = function () { resolve(String(reader.result || "")); };
            reader.readAsText(file);
        });
    }

    function submitImport(form) {
        var input = form.querySelector('input[name="file"]');
        var select = form.querySelector('select[name="calendar_id"]');
        status(t("calendar-importing", "Importing…"));
        readFile(input)
            .then(function (text) {
                if (!text || !/BEGIN:VCALENDAR/i.test(text)) throw new Error("not an iCalendar file");
                return resolveCalendarId(select ? select.value : "").then(function (calendarId) {
                    if (!calendarId) throw new Error("no calendar");
                    return fetch("/api/calendar/calendars/" + encodeURIComponent(calendarId) + "/import", {
                        method: "POST",
                        headers: authHeaders({ "Content-Type": "text/calendar; charset=utf-8" }),
                        body: text
                    }).then(function (response) {
                        if (!response.ok) throw new Error("HTTP " + response.status);
                        return response.json();
                    });
                });
            })
            .then(function (result) {
                var count = result && typeof result.imported === "number" ? result.imported : 0;
                status(t("calendar-import-success", "Imported {$count} event(s).", { count: count }));
                if (window.CalendarModule && typeof window.CalendarModule.loadEvents === "function") {
                    window.CalendarModule.loadEvents();
                }
                if (input) input.value = "";
            })
            .catch(function (err) {
                console.warn("[calendar] import failed", err);
                status(t("calendar-import-failed", "Import failed: {error}", { error: err.message }));
            });
    }

    document.addEventListener("click", function (event) {
        if (event.target.closest && event.target.closest("#calendar-export-ical")) {
            event.preventDefault();
            exportCalendar();
        }
    });

    document.addEventListener("submit", function (event) {
        var form = event.target;
        if (!form || form.id !== "ical-import-form") return;
        event.preventDefault();
        submitImport(form);
    });

    // The modal is opened from the sidebar button; filling the select lazily
    // keeps the calendar list fresh if a calendar was created meanwhile.
    document.addEventListener("click", function (event) {
        var opener = event.target.closest && event.target.closest("[data-ical-import-open]");
        if (!opener) return;
        populateSelect();
    });

    window.CalendarIcal = {
        exportCalendar: exportCalendar,
        populateSelect: populateSelect,
        resolveCalendarId: resolveCalendarId
    };
})();
