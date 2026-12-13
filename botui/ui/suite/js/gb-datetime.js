"use strict";
(function () {
    var DEFAULT_TIME_FORMAT = "24h";
    var DATE_ONLY_RE = /^(\d{4})-(\d{2})-(\d{2})$/;
    var WALL_TIME_RE = /^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?$/;
    var HAS_OFFSET_RE = /(?:Z|[+-]\d{2}:?\d{2})$/i;

    function readPref(key, fallback) {
        try {
            return localStorage.getItem(key) || fallback;
        } catch (err) {
            return fallback;
        }
    }

    function activeLocale() {
        var locale = "";
        try {
            locale =
                (window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale()) ||
                localStorage.getItem("gb-locale") ||
                navigator.language ||
                "en";
        } catch (err) {
            locale = "en";
        }
        return locale || "en";
    }

    function defaultDateFormat() {
        var locale = activeLocale();
        if (/^en-US/i.test(locale)) return "MM/DD/YYYY";
        if (/^(ja|zh|ko)/i.test(locale)) return "YYYY-MM-DD";
        return "DD/MM/YYYY";
    }

    function pad(value) {
        return value < 10 ? "0" + value : String(value);
    }

    function validParts(year, month, day, hour, minute, second) {
        if (month < 1 || month > 12 || day < 1 || day > 31) return null;
        if (hour > 23 || minute > 59 || (second || 0) > 59) return null;
        var probe = new Date(year, month - 1, day, 12, 0, 0, 0);
        if (
            probe.getFullYear() !== year ||
            probe.getMonth() !== month - 1 ||
            probe.getDate() !== day
        ) {
            return null;
        }
        return {
            year: year,
            month: month,
            day: day,
            hour: hour || 0,
            minute: minute || 0,
            second: second || 0,
        };
    }

    // A date-only value ("2026-12-31") names a civil day, not an instant.
    // Parsing it with `new Date()` treats it as UTC midnight and shifts the
    // displayed day in every time zone west of UTC.
    function parseDateOnly(value) {
        if (typeof value !== "string") return null;
        var match = DATE_ONLY_RE.exec(value.trim());
        if (!match) return null;
        return validParts(Number(match[1]), Number(match[2]), Number(match[3]), 0, 0, 0);
    }

    function parseWallTime(value) {
        if (typeof value !== "string") return null;
        var text = value.trim();
        if (HAS_OFFSET_RE.test(text)) return null;
        var match = WALL_TIME_RE.exec(text);
        if (!match) return null;
        return validParts(
            Number(match[1]),
            Number(match[2]),
            Number(match[3]),
            Number(match[4]),
            Number(match[5]),
            Number(match[6] || 0)
        );
    }

    function kindOf(value) {
        if (value === null || value === undefined || value === "") return "";
        if (value instanceof Date) return isNaN(value.getTime()) ? "" : "instant";
        if (typeof value === "number") return isFinite(value) ? "instant" : "";
        if (typeof value !== "string") return "";
        var text = value.trim();
        if (!text) return "";
        if (parseDateOnly(text)) return "date";
        if (parseWallTime(text)) return "wall";
        if (HAS_OFFSET_RE.test(text)) return isNaN(new Date(text).getTime()) ? "" : "instant";
        return isNaN(new Date(text).getTime()) ? "" : "instant";
    }

    // Date-only and floating wall times keep their wall-clock meaning; they
    // must not be re-anchored to UTC. Noon is used for date-only so a DST gap
    // at local midnight can never move the civil day.
    function toDate(value) {
        var dateOnly = parseDateOnly(value);
        if (dateOnly) {
            return new Date(dateOnly.year, dateOnly.month - 1, dateOnly.day, 12, 0, 0, 0);
        }
        var wall = parseWallTime(value);
        if (wall) {
            return new Date(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute, wall.second, 0);
        }
        return value instanceof Date ? value : new Date(value);
    }

    function validDate(value) {
        var date = toDate(value);
        return date && !isNaN(date.getTime()) ? date : null;
    }

    function formatDateParts(parts, format) {
        var day = pad(parts.day);
        var month = pad(parts.month);
        var year = parts.year;
        if (format === "YYYY-MM-DD") return year + "-" + month + "-" + day;
        if (format === "MM/DD/YYYY") return month + "/" + day + "/" + year;
        return day + "/" + month + "/" + year;
    }

    function formatDateValue(value, format) {
        var dateOnly = parseDateOnly(value);
        if (dateOnly) return formatDateParts(dateOnly, format);
        var date = validDate(value);
        if (!date) return "";
        return formatDateParts(
            { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() },
            format
        );
    }

    function formatTimeValue(date, format, withSeconds) {
        if (format === "12h") {
            var hours = date.getHours();
            var suffix = hours < 12 ? "AM" : "PM";
            var hour12 = hours % 12;
            if (hour12 === 0) hour12 = 12;
            var text = hour12 + ":" + pad(date.getMinutes());
            if (withSeconds) text += ":" + pad(date.getSeconds());
            return text + " " + suffix;
        }
        var clock = pad(date.getHours()) + ":" + pad(date.getMinutes());
        if (withSeconds) clock += ":" + pad(date.getSeconds());
        return clock;
    }

    function timeZoneName(value) {
        var date = validDate(value) || new Date();
        try {
            var parts = new Intl.DateTimeFormat(activeLocale(), {
                timeZoneName: "short",
            }).formatToParts(date);
            for (var i = 0; i < parts.length; i++) {
                if (parts[i].type === "timeZoneName") return parts[i].value;
            }
        } catch (err) {
            return "";
        }
        return "";
    }

    function dayNumber(value) {
        var dateOnly = parseDateOnly(value);
        if (dateOnly) {
            return Math.round(Date.UTC(dateOnly.year, dateOnly.month - 1, dateOnly.day) / 86400000);
        }
        var date = validDate(value);
        if (!date) return NaN;
        return Math.round(
            Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86400000
        );
    }

    function dateOnlyValue(value) {
        var dateOnly = parseDateOnly(value);
        if (dateOnly) return formatDateParts(dateOnly, "YYYY-MM-DD");
        var date = validDate(value);
        if (!date) return "";
        return formatDateParts(
            { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() },
            "YYYY-MM-DD"
        );
    }

    function localInputValue(value) {
        var date = validDate(value);
        if (!date) return "";
        return (
            date.getFullYear() +
            "-" +
            pad(date.getMonth() + 1) +
            "-" +
            pad(date.getDate()) +
            "T" +
            pad(date.getHours()) +
            ":" +
            pad(date.getMinutes())
        );
    }

    function relativeDays(value, now) {
        var today = now === undefined ? dayNumber(new Date()) : dayNumber(now);
        var target = dayNumber(value);
        if (isNaN(target) || isNaN(today)) return NaN;
        return target - today;
    }

    function formatRelative(value, now) {
        var days = relativeDays(value, now);
        if (isNaN(days)) return "";
        try {
            return new Intl.RelativeTimeFormat(activeLocale(), { numeric: "auto" }).format(
                days,
                "day"
            );
        } catch (err) {
            return "";
        }
    }

    function formatDuration(minutes) {
        var total = Math.round(Number(minutes));
        if (!isFinite(total)) return "";
        var sign = total < 0 ? "-" : "";
        var absolute = Math.abs(total);
        var hours = Math.floor(absolute / 60);
        var rest = absolute % 60;
        try {
            var hourFormat = new Intl.NumberFormat(activeLocale(), {
                style: "unit",
                unit: "hour",
                unitDisplay: "short",
            });
            var minuteFormat = new Intl.NumberFormat(activeLocale(), {
                style: "unit",
                unit: "minute",
                unitDisplay: "short",
            });
            var chunks = [];
            if (hours) chunks.push(hourFormat.format(hours));
            if (rest || !hours) chunks.push(minuteFormat.format(rest));
            return sign + chunks.join(" ");
        } catch (err) {
            return sign + (hours ? hours + ":" + pad(rest) : String(rest));
        }
    }

    function weekStartDay() {
        var configured = readPref("gb-week-start", "");
        if (configured === "sunday" || configured === "0") return 0;
        if (configured === "monday" || configured === "1") return 1;
        try {
            var locale = new Intl.Locale(activeLocale());
            var info =
                typeof locale.getWeekInfo === "function" ? locale.getWeekInfo() : locale.weekInfo;
            if (info && typeof info.firstDay === "number") return info.firstDay % 7;
        } catch (err) {
            // fall through to the regional default below
        }
        return /^en-US/i.test(activeLocale()) ? 0 : 1;
    }

    function startOfDay(value) {
        var date = validDate(value);
        if (!date) return null;
        return new Date(date.getFullYear(), date.getMonth(), date.getDate(), 0, 0, 0, 0);
    }

    function addDays(value, days) {
        var date = validDate(value);
        if (!date) return null;
        return new Date(
            date.getFullYear(),
            date.getMonth(),
            date.getDate() + days,
            date.getHours(),
            date.getMinutes(),
            date.getSeconds(),
            0
        );
    }

    function toInputValue(value) {
        var kind = kindOf(value);
        if (kind === "date") return dateOnlyValue(value);
        return localInputValue(value);
    }

    function fromInputValue(value, kind) {
        if (!value) return null;
        if (kind === "date") {
            var dateOnly = parseDateOnly(value);
            return dateOnly ? formatDateParts(dateOnly, "YYYY-MM-DD") : null;
        }
        if (kind === "wall") {
            var wall = parseWallTime(value);
            return wall
                ? localInputValue(new Date(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute))
                : null;
        }
        var date = validDate(value);
        return date ? date.toISOString() : null;
    }

    function serialize(value, kind) {
        if (kind === "date") return dateOnlyValue(value) || null;
        if (kind === "wall") {
            return localInputValue(value) || null;
        }
        var date = validDate(value);
        return date ? date.toISOString() : null;
    }

    if (!window.gbFormatDate) {
        window.gbFormatDate = function (value) {
            return formatDateValue(value, window.GBDateTime.dateFormat());
        };
        window.gbFormatTime = function (value) {
            var date = validDate(value);
            if (!date) return "";
            return formatTimeValue(date, window.GBDateTime.timeFormat(), false);
        };
        window.gbFormatDateTime = function (value) {
            var date = validDate(value);
            if (!date) return "";
            return formatDateValue(value, window.GBDateTime.dateFormat()) + " " +
                formatTimeValue(date, window.GBDateTime.timeFormat(), false);
        };
    }

    window.GBDateTime = {
        kindOf: kindOf,
        isDateOnly: function (value) { return kindOf(value) === "date"; },
        toDate: toDate,
        dateOnly: dateOnlyValue,
        dayNumber: dayNumber,
        relativeDays: relativeDays,
        weekStartDay: weekStartDay,
        startOfDay: startOfDay,
        addDays: addDays,
        toInputValue: toInputValue,
        fromInputValue: fromInputValue,
        serialize: serialize,
        timeZoneName: timeZoneName,
        formatDuration: formatDuration,
        timeFormat: function () {
            return readPref("gb-time-format", DEFAULT_TIME_FORMAT);
        },
        dateFormat: function () {
            return readPref("gb-date-format", defaultDateFormat());
        },
        formatTime: function (value, withSeconds) {
            var date = validDate(value);
            if (!date) return "";
            return formatTimeValue(date, this.timeFormat(), withSeconds === true);
        },
        formatClock: function (value) {
            return this.formatTime(value, true);
        },
        formatDate: function (value) {
            return formatDateValue(value, this.dateFormat());
        },
        formatDateLong: function (value) {
            var date = validDate(value);
            if (!date) return "";
            try {
                return new Intl.DateTimeFormat(activeLocale(), {
                    weekday: "long",
                    year: "numeric",
                    month: "long",
                    day: "numeric",
                }).format(date);
            } catch (err) {
                return this.formatDate(value);
            }
        },
        formatDateTime: function (value) {
            var date = validDate(value);
            if (!date) return "";
            return formatDateValue(value, this.dateFormat()) + " " +
                formatTimeValue(date, this.timeFormat(), false);
        },
        // Appointments are instants: the display carries the zone so two
        // viewers in different zones do not read the same wall time.
        formatInstant: function (value) {
            var date = validDate(value);
            if (!date) return "";
            var formatted =
                formatDateValue(value, this.dateFormat()) + " " +
                formatTimeValue(date, this.timeFormat(), false);
            var zone = timeZoneName(date);
            return zone ? formatted + " (" + zone + ")" : formatted;
        },
        formatDeadline: function (value, now) {
            var kind = kindOf(value);
            if (!kind) return { date: "", relative: "", absolute: "", days: NaN, allDay: false };
            var date = this.formatDate(value);
            var days = relativeDays(value, now);
            return {
                date: date,
                relative: formatRelative(value, now),
                absolute: kind === "date" ? date : this.formatInstant(value),
                days: days,
                allDay: kind === "date",
            };
        },
        formatRelative: function (value, now) {
            return formatRelative(value, now);
        },
        formatRelativeTime: function (value, unit) {
            try {
                return new Intl.RelativeTimeFormat(activeLocale(), { numeric: "auto" }).format(
                    value,
                    unit || "day"
                );
            } catch (err) {
                return "";
            }
        },
        now: function () {
            var date = new Date();
            return {
                time: formatTimeValue(date, this.timeFormat(), false),
                date: formatDateValue(date, this.dateFormat()),
            };
        },
    };
})();
