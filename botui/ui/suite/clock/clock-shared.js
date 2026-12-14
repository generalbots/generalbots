/* #3532 — pure helpers for the shared day/hour strip.
 * Every pinned zone reads this one instant, so a daylight-saving change or a
 * non-whole-hour offset keeps the same date in each column. */
(function (window) {
    "use strict";
    if (window.GBClockShared) return;

    var DAY_MS = 86400000;

    function pad(n) {
        var value = String(Math.abs(Math.floor(Number(n) || 0)));
        while (value.length < 2) value = "0" + value;
        return value;
    }

    function zoneParts(zone, at) {
        var fields = {};
        new Intl.DateTimeFormat("en-US", {
            timeZone: zone || undefined,
            hourCycle: "h23",
            year: "numeric",
            month: "2-digit",
            day: "2-digit",
            hour: "2-digit",
            minute: "2-digit",
            weekday: "short",
        }).formatToParts(at).forEach(function (part) {
            if (part.type !== "literal") fields[part.type] = part.value;
        });
        fields.hour = String(Number(fields.hour || 0) % 24);
        fields.hour = pad(fields.hour);
        fields.minute = pad(fields.minute);
        return fields;
    }

    function parseOffset(label) {
        var match = String(label || "").match(/GMT([+-])(\d{1,2})(?::?(\d{2}))?/);
        if (!match) {
            return /^\(?(GMT|UTC)\)?$/i.test(String(label || "").trim()) ? 0 : null;
        }
        var sign = match[1] === "-" ? -1 : 1;
        return sign * (parseInt(match[2], 10) * 60 + parseInt(match[3] || "0", 10));
    }

    function offsetMinutes(zone, at) {
        if (!zone) return -at.getTimezoneOffset();
        if (window.GBClockApp && typeof window.GBClockApp.zoneOffsetMinutes === "function") {
            try {
                var fromApp = window.GBClockApp.zoneOffsetMinutes(zone, at);
                if (fromApp != null) return fromApp;
            } catch (error) { void error; }
        }
        try {
            var labels = new Intl.DateTimeFormat("en", {
                timeZone: zone,
                timeZoneName: "shortOffset",
                hour: "2-digit",
            }).formatToParts(at);
            for (var i = 0; i < labels.length; i += 1) {
                if (labels[i].type === "timeZoneName") {
                    var parsed = parseOffset(labels[i].value);
                    if (parsed !== null) return parsed;
                }
            }
        } catch (error) { void error; }
        try {
            var fields = zoneParts(zone, at);
            var wall = Date.UTC(
                Number(fields.year), Number(fields.month) - 1, Number(fields.day),
                Number(fields.hour), Number(fields.minute)
            );
            var whole = Math.floor(at.getTime() / 60000) * 60000;
            return Math.round((wall - whole) / 60000);
        } catch (error) {
            return null;
        }
    }

    function offsetLabel(minutes) {
        if (minutes == null) return "";
        var abs = Math.abs(minutes);
        return "GMT" + (minutes < 0 ? "-" : "+") + Math.floor(abs / 60) +
            (abs % 60 ? ":" + pad(abs % 60) : "");
    }

    function dayIndex(fields) {
        return Date.UTC(Number(fields.year), Number(fields.month) - 1, Number(fields.day));
    }

    function localDayIndex(at) {
        return Date.UTC(at.getFullYear(), at.getMonth(), at.getDate());
    }

    function dayDelta(fields, at) {
        return Math.round((dayIndex(fields) - localDayIndex(at)) / DAY_MS);
    }

    function dayMarkerKey(delta) {
        if (delta < 0) return "clock-day-previous";
        if (delta > 0) return "clock-day-next";
        return "";
    }

    function zoneTime(fields) {
        return fields.hour + ":" + fields.minute;
    }

    function zoneDate(fields) {
        return fields.year + "-" + fields.month + "-" + fields.day;
    }

    function formatLocalInput(at) {
        return at.getFullYear() + "-" + pad(at.getMonth() + 1) + "-" + pad(at.getDate()) +
            "T" + pad(at.getHours()) + ":" + pad(at.getMinutes());
    }

    function midnight(at) {
        return new Date(at.getFullYear(), at.getMonth(), at.getDate());
    }

    function dayMinutes(at) {
        var start = midnight(at);
        var next = new Date(at.getFullYear(), at.getMonth(), at.getDate() + 1);
        return Math.round((next.getTime() - start.getTime()) / 60000);
    }

    function minutesSinceMidnight(at) {
        return Math.max(0, Math.round((at.getTime() - midnight(at).getTime()) / 60000));
    }

    /* One row of 24 cells for a zone. The active cell is the zone's local hour
     * at the shared instant; the row carries the zone's date so the renderer
     * can mark a previous or next day without recomputing it. */
    function strip(zone, at) {
        var fields = zoneParts(zone, at);
        var active = Number(fields.hour);
        var cells = [];
        for (var hour = 0; hour < 24; hour += 1) {
            cells.push({ hour: hour, active: hour === active });
        }
        return {
            fields: fields,
            active: active,
            delta: dayDelta(fields, at),
            time: zoneTime(fields),
            date: zoneDate(fields),
            offset: offsetLabel(offsetMinutes(zone, at)),
            cells: cells,
        };
    }

    window.GBClockShared = {
        DAY_MS: DAY_MS,
        pad: pad,
        zoneParts: zoneParts,
        offsetMinutes: offsetMinutes,
        offsetLabel: offsetLabel,
        dayIndex: dayIndex,
        localDayIndex: localDayIndex,
        dayDelta: dayDelta,
        dayMarkerKey: dayMarkerKey,
        zoneTime: zoneTime,
        zoneDate: zoneDate,
        formatLocalInput: formatLocalInput,
        dayMinutes: dayMinutes,
        minutesSinceMidnight: minutesSinceMidnight,
        strip: strip,
    };
})(window);
