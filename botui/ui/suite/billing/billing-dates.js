"use strict";
/*
 * #3990 — Billing date defaults are civil days, not UTC slices.
 *
 * An invoice date, due date, quote date, valid-until date and payment date all
 * name a calendar day in the billing time zone. Slicing an instant with
 * `toISOString()` reads the UTC day, so a user in São Paulo at 22:30 on
 * February 28 was offered March 1 and a due date 30 days out landed in the
 * wrong month. The effective zone is the suite preference `gb-timezone` when
 * the user selected one, otherwise the browser's local zone.
 *
 * Human-facing formatting stays with `GBDateTime`; this module only computes
 * the YYYY-MM-DD values a date input expects.
 */
(function () {
    var DATE_ONLY_RE = /^(\d{4})-(\d{2})-(\d{2})$/;
    var DAY_MS = 86400000;

    function pad(value) {
        return value < 10 ? "0" + value : String(value);
    }

    function readPreferredZone() {
        var saved = "";
        try {
            saved = String(localStorage.getItem("gb-timezone") || "").trim();
        } catch (err) {
            return "";
        }
        if (!saved) return "";
        try {
            new Intl.DateTimeFormat("en-US", { timeZone: saved }).format(new Date());
            return saved;
        } catch (err) {
            // A saved-but-unknown zone must not silently shift the day; fall
            // back to the browser local zone exactly like "no preference".
            return "";
        }
    }

    function formatterFor(zone) {
        var options = { year: "numeric", month: "2-digit", day: "2-digit" };
        if (zone) options.timeZone = zone;
        return new Intl.DateTimeFormat("en-US", options);
    }

    function civilParts(value, zone) {
        var date = value instanceof Date ? value : new Date(value === undefined ? Date.now() : value);
        if (isNaN(date.getTime())) return null;
        var parts;
        try {
            parts = formatterFor(zone).formatToParts(date);
        } catch (err) {
            parts = formatterFor("").formatToParts(date);
        }
        var year = 0;
        var month = 0;
        var day = 0;
        parts.forEach(function (part) {
            if (part.type === "year") year = Number(part.value);
            else if (part.type === "month") month = Number(part.value);
            else if (part.type === "day") day = Number(part.value);
        });
        if (!year || !month || !day) return null;
        return { year: year, month: month, day: day };
    }

    function formatCivil(parts) {
        return parts.year + "-" + pad(parts.month) + "-" + pad(parts.day);
    }

    function parseCivil(value) {
        var match = DATE_ONLY_RE.exec(String(value || "").trim());
        if (!match) return null;
        var year = Number(match[1]);
        var month = Number(match[2]);
        var day = Number(match[3]);
        if (month < 1 || month > 12 || day < 1) return null;
        var leapYear = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
        var daysInMonth = [31, leapYear ? 29 : 28, 31, 30, 31, 30,
            31, 31, 30, 31, 30, 31][month - 1];
        if (day > daysInMonth) return null;
        return { year: year, month: month, day: day };
    }

    // The YYYY-MM-DD civil day of an instant in the effective billing zone.
    function today(value, zone) {
        var parts = civilParts(value, zone === undefined ? readPreferredZone() : zone);
        return parts ? formatCivil(parts) : "";
    }

    // Whole calendar days, independent of DST: a local noon anchor via the
    // suite civil-date helper (GBDateTime) when present, UTC day maths when
    // the helper is not loaded yet.
    function addDays(value, days) {
        var parts = parseCivil(value);
        var offset = Math.round(Number(days));
        if (!parts || !isFinite(offset)) return "";
        if (typeof window !== "undefined" && window.GBDateTime &&
            typeof window.GBDateTime.addDays === "function" &&
            typeof window.GBDateTime.dateOnly === "function") {
            var anchor = new Date(parts.year, parts.month - 1, parts.day, 12, 0, 0, 0);
            return window.GBDateTime.dateOnly(window.GBDateTime.addDays(anchor, offset));
        }
        var moved = new Date(Date.UTC(parts.year, parts.month - 1, parts.day) + offset * DAY_MS);
        return formatCivil({
            year: moved.getUTCFullYear(),
            month: moved.getUTCMonth() + 1,
            day: moved.getUTCDate()
        });
    }

    function defaultDates(days, options) {
        var opts = options || {};
        var zone = opts.zone === undefined ? readPreferredZone() : opts.zone;
        var base = today(opts.now, zone);
        return {
            today: base,
            due: base ? addDays(base, days === undefined ? 30 : days) : "",
            timeZone: zone || ""
        };
    }

    // Fill empty date inputs only: a date the operator typed (or a reopened
    // draft) is never overwritten by a default or by a totals recalculation.
    function applyDefaults(root, entries, options) {
        var doc = root || (typeof document !== "undefined" ? document : null);
        var list = Array.isArray(entries) ? entries : [];
        var applied = {};
        if (!doc || !list.length) return applied;
        var opts = options || {};
        var zone = opts.zone === undefined ? readPreferredZone() : opts.zone;
        var base = today(opts.now, zone);
        if (!base) return applied;
        list.forEach(function (entry) {
            if (!entry || !entry.selector) return;
            var input = doc.querySelector(entry.selector);
            if (!input || typeof input.value !== "string") return;
            if (input.value.trim() !== "") return;
            var days = typeof entry.days === "number" ? entry.days : 0;
            input.value = days ? addDays(base, days) : base;
            applied[entry.selector] = input.value;
        });
        return applied;
    }

    window.GBBillingDates = {
        timeZone: readPreferredZone,
        today: today,
        addDays: addDays,
        defaults: defaultDates,
        applyDefaults: applyDefaults
    };
})();
