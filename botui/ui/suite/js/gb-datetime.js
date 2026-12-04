"use strict";
(function () {
    var DEFAULT_TIME_FORMAT = "24h";

    function readPref(key, fallback) {
        try {
            return localStorage.getItem(key) || fallback;
        } catch (err) {
            return fallback;
        }
    }

    function defaultDateFormat() {
        var locale = "";
        try {
            locale = localStorage.getItem("gb-locale") || navigator.language || "en";
        } catch (err) {
            locale = "en";
        }
        if (/^en-US/i.test(locale)) return "MM/DD/YYYY";
        if (/^(ja|zh|ko)/i.test(locale)) return "YYYY-MM-DD";
        return "DD/MM/YYYY";
    }

    function pad(value) {
        return value < 10 ? "0" + value : String(value);
    }

    function formatTime(date, format) {
        if (format === "12h") {
            var hours = date.getHours();
            var suffix = hours < 12 ? "AM" : "PM";
            var hour12 = hours % 12;
            if (hour12 === 0) hour12 = 12;
            return hour12 + ":" + pad(date.getMinutes()) + " " + suffix;
        }
        return pad(date.getHours()) + ":" + pad(date.getMinutes());
    }

    function formatDate(date, format) {
        var day = pad(date.getDate());
        var month = pad(date.getMonth() + 1);
        var year = date.getFullYear();
        if (format === "DD/MM/YYYY") return day + "/" + month + "/" + year;
        if (format === "YYYY-MM-DD") return year + "-" + month + "-" + day;
        return month + "/" + day + "/" + year;
    }

    function toDate(value) {
        return value instanceof Date ? value : new Date(value);
    }

    if (!window.gbFormatDate) {
        window.gbFormatDate = function (value) {
            var date = toDate(value);
            if (!date || isNaN(date.getTime())) return "";
            return formatDate(date, window.GBDateTime.dateFormat());
        };
        window.gbFormatTime = function (value) {
            var date = toDate(value);
            if (!date || isNaN(date.getTime())) return "";
            return formatTime(date, window.GBDateTime.timeFormat());
        };
        window.gbFormatDateTime = function (value) {
            var date = toDate(value);
            if (!date || isNaN(date.getTime())) return "";
            return window.gbFormatDate(date) + " " + window.gbFormatTime(date);
        };
    }

    window.GBDateTime = {
        timeFormat: function () {
            return readPref("gb-time-format", DEFAULT_TIME_FORMAT);
        },
        dateFormat: function () {
            return readPref("gb-date-format", defaultDateFormat());
        },
        formatTime: function (date) {
            return formatTime(date, this.timeFormat());
        },
        formatDate: function (date) {
            return formatDate(date, this.dateFormat());
        },
        formatDateTime: function (date) {
            return formatDate(date, this.dateFormat()) + " " + formatTime(date, this.timeFormat());
        },
        now: function () {
            var date = new Date();
            return {
                time: formatTime(date, this.timeFormat()),
                date: formatDate(date, this.dateFormat()),
            };
        },
    };
})();
