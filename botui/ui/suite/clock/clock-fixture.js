/* #4735 — deterministic localStorage fixture for the Clock MVP flows.
 * The clock app has no server rows; the fixture seeds a timezone preference and
 * a paused stopwatch with two laps under the current identity scope. Seeding is
 * idempotent: existing keys are kept and reruns never duplicate laps. */
(function (window) {
    "use strict";
    if (window.GBClockFixture) return;

    var TIMEZONE_KEY = "gb-timezone";
    var STOPWATCH_KEY = "gb-clock-stopwatch:";
    var DEFAULT_TIMEZONE = "America/New_York";
    var DEFAULT_STOPWATCH = {
        running: false,
        startedAt: 0,
        accumulated: 12000,
        laps_version: 1,
        laps: [
            { split: 5000, total: 5000 },
            { split: 7000, total: 12000 }
        ]
    };

    function storageFor() {
        try { return window.localStorage; } catch (error) { return null; }
    }

    function currentScope(storage) {
        try {
            if (window.GBSessionIsolation &&
                typeof window.GBSessionIsolation.currentScope === "function") {
                return window.GBSessionIsolation.currentScope();
            }
            return storage ? (storage.getItem("gb-local-identity") || "") : "";
        } catch (error) {
            return "";
        }
    }

    function validTimezone(zone) {
        if (!zone || typeof zone !== "string") return "";
        try {
            new Intl.DateTimeFormat("en", { timeZone: zone }).format(new Date());
            return zone;
        } catch (error) {
            return "";
        }
    }

    function seed(options, storage, scope) {
        options = options || {};
        storage = storage || storageFor();
        if (!storage) return { seededTimezone: false, seededStopwatch: false };
        if (scope === undefined || scope === null) scope = currentScope(storage);
        var timezone = validTimezone(options.timezone === undefined
            ? DEFAULT_TIMEZONE : options.timezone);
        var seededTimezone = false;
        try {
            if (timezone && !storage.getItem(TIMEZONE_KEY)) {
                storage.setItem(TIMEZONE_KEY, timezone);
                seededTimezone = true;
            }
        } catch (error) { void error; }
        var seededStopwatch = false;
        var key = STOPWATCH_KEY + (scope || "anonymous");
        try {
            if (!storage.getItem(key)) {
                var record = {
                    running: DEFAULT_STOPWATCH.running,
                    startedAt: DEFAULT_STOPWATCH.startedAt,
                    accumulated: DEFAULT_STOPWATCH.accumulated,
                    laps_version: DEFAULT_STOPWATCH.laps_version,
                    laps: DEFAULT_STOPWATCH.laps.map(function (lap) {
                        return { split: lap.split, total: lap.total };
                    }),
                    s: scope
                };
                storage.setItem(key, JSON.stringify(record));
                seededStopwatch = true;
            }
        } catch (error2) { void error2; }
        return { seededTimezone: seededTimezone, seededStopwatch: seededStopwatch };
    }

    function wantsFixture(search) {
        return /[?&]fixture=1(?:[&#]|$)/.test(String(search || ""));
    }

    window.GBClockFixture = {
        TIMEZONE_KEY: TIMEZONE_KEY,
        STOPWATCH_KEY: STOPWATCH_KEY,
        DEFAULT_TIMEZONE: DEFAULT_TIMEZONE,
        DEFAULT_STOPWATCH: DEFAULT_STOPWATCH,
        validTimezone: validTimezone,
        seed: seed,
        wantsFixture: wantsFixture
    };
})(window);
