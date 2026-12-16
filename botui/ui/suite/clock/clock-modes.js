/* #3426/#3533 — stopwatch and timer modes of the single Clock surface.
 * They live here so clock.js stays focused on the shared time view and both
 * modes keep releasing their intervals when the host closes. */
(function (app) {
    "use strict";
    if (!app) return;
    function root() {
        return document.getElementById("gb-clock-root") ||
            (document.currentScript ? document.currentScript.closest(".gb-clock") : null);
    }

    function t(key, fallback, params) {
        if (typeof window.gbT !== "function") return fallback;
        var value = window.gbT(key, fallback, params || {});
        return value == null ? fallback : String(value);
    }

    function pad(n, width) {
        var text = String(Math.floor(Math.abs(n)));
        while (text.length < (width || 2)) text = "0" + text;
        return n < 0 ? "-" + text : text;
    }

    // #3532 — the stopwatch keeps counting while its window is closed, so the
    // durable record is the segment start timestamp, not the last painted
    // value. The key carries the session-isolation scope so a profile that
    // outlives a sign-out cannot hand this stopwatch to the next identity.
    var STOPWATCH_KEY = "gb-clock-stopwatch:";
    // #3572 — a write queued before an identity switch must not land under the
    // next account. The stopwatch keeps the scope it loaded under and refuses
    // to read or write after that scope changes.
    var capturedStopwatchScope = null;

    var stopwatch = {
        running: false,
        startedAt: 0,
        accumulated: 0,
        timer: null,
        laps: [],
    };

    function stopwatchStorage() {
        try { return window.localStorage; } catch (error) { return null; }
    }

    function stopwatchScope() {
        try {
            if (window.GBSessionIsolation &&
                typeof window.GBSessionIsolation.currentScope === "function") {
                return window.GBSessionIsolation.currentScope();
            }
            return window.localStorage.getItem("gb-local-identity") || "";
        } catch (error) {
            return "";
        }
    }

    function stopwatchScopeIsCurrent() {
        var current = stopwatchScope();
        if (!capturedStopwatchScope) {
            capturedStopwatchScope = current;
            return true;
        }
        if (!current) return false;
        if (window.GBSessionIsolation &&
            typeof window.GBSessionIsolation.writeAllowed === "function") {
            return window.GBSessionIsolation.writeAllowed(capturedStopwatchScope);
        }
        return capturedStopwatchScope === current;
    }

    function stopwatchKey(scope) {
        return STOPWATCH_KEY + (scope || "anonymous");
    }

    function loadStopwatch() {
        var storage = stopwatchStorage();
        if (!storage) return null;
        if (!stopwatchScopeIsCurrent()) return null;
        var scope = capturedStopwatchScope || "";
        try {
            var raw = storage.getItem(stopwatchKey(scope));
            if (!raw) return null;
            var saved = JSON.parse(raw);
            if (!saved || typeof saved !== "object") return null;
            if (saved.s !== undefined && String(saved.s) !== scope) return null;
            var accumulated = Number(saved.accumulated);
            var startedAt = Number(saved.startedAt);
            if (!Number.isFinite(accumulated) || accumulated < 0) {
                accumulated = 0;
            }
            var running = saved.running === true &&
                Number.isFinite(startedAt) && startedAt > 0;
            var lapTotal = 0;
            var laps = Array.isArray(saved.laps) ? saved.laps.reduce(function (valid, lap) {
                if (!lap || typeof lap !== "object") return valid;
                var split = Number(lap.split);
                var total = Number(lap.total);
                if (!Number.isFinite(split) || split < 0) {
                    return valid;
                }
                if (!Number.isFinite(total) || total < lapTotal) total = lapTotal + split;
                lapTotal = total;
                valid.push({ split: split, total: total });
                return valid;
            }, []) : [];
            return {
                running: running,
                startedAt: running ? startedAt : 0,
                accumulated: accumulated,
                laps: laps,
            };
        } catch (error) {
            return null;
        }
    }

    function saveStopwatch() {
        var storage = stopwatchStorage();
        if (!storage) return false;
        if (!stopwatchScopeIsCurrent()) return false;
        var scope = capturedStopwatchScope || "";
        try {
            storage.setItem(stopwatchKey(scope), JSON.stringify({
                running: stopwatch.running,
                startedAt: stopwatch.startedAt,
                accumulated: stopwatch.accumulated,
                laps_version: 1,
                laps: stopwatch.laps.map(function (lap) {
                    return { split: lap.split, total: lap.total };
                }),
                s: scope,
            }));
            return true;
        } catch (error) {
            return false;
        }
    }

    function clearStopwatch() {
        var storage = stopwatchStorage();
        if (!storage) return;
        if (!stopwatchScopeIsCurrent()) return;
        try {
            storage.removeItem(stopwatchKey(capturedStopwatchScope || ""));
        } catch (error) {
            void error;
        }
    }

    function restoreStopwatch() {
        if (stopwatch.timer) {
            clearInterval(stopwatch.timer);
            stopwatch.timer = null;
        }
        var saved = loadStopwatch();
        stopwatch.running = !!saved && saved.running;
        stopwatch.startedAt = saved ? saved.startedAt : 0;
        stopwatch.accumulated = saved ? saved.accumulated : 0;
        stopwatch.laps = saved ? saved.laps : [];
        var box = root();
        var button = box ? box.querySelector("#gb-clock-sw-start") : null;
        if (button) {
            button.textContent = stopwatch.running ?
                t("action-pause", "Pause") : t("action-start", "Start");
        }
        renderLaps();
        if (stopwatch.running) stopwatch.timer = setInterval(renderStopwatch, 100);
    }

    function formatStopwatch(ms) {
        var minutes = Math.floor(ms / 60000);
        var seconds = Math.floor((ms % 60000) / 1000);
        var tenths = Math.floor((ms % 1000) / 100);
        return pad(minutes) + ":" + pad(seconds) + "." + tenths;
    }

    function renderStopwatch() {
        var box = root();
        var display = box ? box.querySelector("#gb-clock-sw-display") : null;
        if (!display) return;
        var runningMs = stopwatch.running ?
            Math.max(0, Date.now() - stopwatch.startedAt) : 0;
        var elapsed = stopwatch.accumulated + runningMs;
        display.textContent = formatStopwatch(elapsed);
    }

    function toggleStopwatch() {
        var box = root();
        var button = box ? box.querySelector("#gb-clock-sw-start") : null;
        if (stopwatch.running) {
            stopwatch.accumulated += Math.max(0, Date.now() - stopwatch.startedAt);
            stopwatch.running = false;
            stopwatch.startedAt = 0;
            if (button) button.textContent = t("action-start", "Start");
            clearInterval(stopwatch.timer);
            stopwatch.timer = null;
        } else {
            stopwatch.startedAt = Date.now();
            stopwatch.running = true;
            if (button) button.textContent = t("action-pause", "Pause");
            stopwatch.timer = setInterval(renderStopwatch, 100);
        }
        saveStopwatch();
        renderStopwatch();
    }

    function resetStopwatch() {
        stopwatch.running = false;
        stopwatch.startedAt = 0;
        stopwatch.accumulated = 0;
        stopwatch.laps = [];
        clearInterval(stopwatch.timer);
        stopwatch.timer = null;
        clearStopwatch();
        var box = root();
        var button = box ? box.querySelector("#gb-clock-sw-start") : null;
        if (button) button.textContent = t("action-start", "Start");
        var laps = box ? box.querySelector("#gb-clock-sw-laps") : null;
        if (laps) laps.innerHTML = "";
        renderStopwatch();
    }

    function renderLaps() {
        var box = root();
        var lapsEl = box ? box.querySelector("#gb-clock-sw-laps") : null;
        if (!lapsEl) return;
        lapsEl.innerHTML = "";
        stopwatch.laps.slice().reverse().forEach(function (lap, index) {
            var item = document.createElement("li");
            var name = document.createElement("span");
            name.textContent = t("clock-lap", "Lap {n}", { n: stopwatch.laps.length - index });
            var value = document.createElement("span");
            value.textContent = formatStopwatch(lap.split);
            item.appendChild(name);
            item.appendChild(value);
            lapsEl.appendChild(item);
        });
    }

    function addLap() {
        if (!stopwatch.running) return;
        var box = root();
        var lapsEl = box ? box.querySelector("#gb-clock-sw-laps") : null;
        if (!lapsEl) return;
        var total = stopwatch.accumulated + (Date.now() - stopwatch.startedAt);
        var previous = stopwatch.laps.reduce(function (acc, lap) { return acc + lap.split; }, 0);
        var split = total - previous;
        stopwatch.laps.push({ split: split, total: total });
        var item = document.createElement("li");
        var name = document.createElement("span");
        name.textContent = t("clock-lap", "Lap {n}", { n: stopwatch.laps.length });
        var value = document.createElement("span");
        value.textContent = formatStopwatch(split);
        item.appendChild(name);
        item.appendChild(value);
        lapsEl.insertBefore(item, lapsEl.firstChild);
        saveStopwatch();
    }

    stopwatch.bind = function (box) {
        if (!box) return;
        box.querySelector("#gb-clock-sw-start").addEventListener("click", toggleStopwatch);
        box.querySelector("#gb-clock-sw-lap").addEventListener("click", addLap);
        box.querySelector("#gb-clock-sw-reset").addEventListener("click", resetStopwatch);
        restoreStopwatch();
        renderStopwatch();
    };

    stopwatch.destroy = function () {
        // The running segment is not folded into `accumulated`: `startedAt`
        // stays the durable anchor so the next bind keeps counting from the
        // real elapsed time instead of freezing at the close value.
        clearInterval(stopwatch.timer);
        stopwatch.timer = null;
        saveStopwatch();
    };

    var timer = {
        totalMs: 0,
        deadline: 0,
        remainingMs: 0,
        running: false,
        handle: null,
        audioCtx: null,
    };

    function beep(times) {
        try {
            if (!timer.audioCtx) {
                var Ctx = window.AudioContext || window.webkitAudioContext;
                if (!Ctx) return;
                timer.audioCtx = new Ctx();
            }
            var ctx = timer.audioCtx;
            for (var i = 0; i < times; i += 1) {
                var osc = ctx.createOscillator();
                var gain = ctx.createGain();
                osc.type = "square";
                osc.frequency.value = 880;
                gain.gain.setValueAtTime(0.08, ctx.currentTime + i * 0.22);
                osc.connect(gain).connect(ctx.destination);
                osc.start(ctx.currentTime + i * 0.22);
                osc.stop(ctx.currentTime + i * 0.22 + 0.12);
            }
        } catch (error) { void error; }
    }

    function readWholeField(input, min, max) {
        var raw = input ? String(input.value).trim() : "";
        if (!/^-?\d+$/.test(raw)) return { ok: false, reason: "number", field: input };
        var value = Number(raw);
        if (!Number.isSafeInteger(value) || value < min || value > max) {
            return { ok: false, reason: "range", field: input };
        }
        return { ok: true, value: value, field: input };
    }

    function readTimerInputs() {
        var box = root();
        if (!box) return { ok: false, totalMs: 0, error: "", field: null };
        var minEl = box.querySelector("#gb-clock-t-min");
        var secEl = box.querySelector("#gb-clock-t-sec");
        var minutes = readWholeField(minEl, 0, 999);
        if (!minutes.ok) {
            return {
                ok: false,
                totalMs: 0,
                field: minEl,
                error: minutes.reason === "number"
                    ? t("clock-timer-whole-number", "Enter whole numbers for minutes and seconds.")
                    : t("clock-timer-minutes-range", "Minutes must be a whole number between 0 and 999."),
            };
        }
        var seconds = readWholeField(secEl, 0, 59);
        if (!seconds.ok) {
            return {
                ok: false,
                totalMs: 0,
                field: secEl,
                error: seconds.reason === "number"
                    ? t("clock-timer-whole-number", "Enter whole numbers for minutes and seconds.")
                    : t("clock-timer-seconds-range", "Seconds must be a whole number between 0 and 59."),
            };
        }
        var totalMs = minutes.value * 60000 + seconds.value * 1000;
        if (totalMs <= 0) {
            return {
                ok: false,
                totalMs: 0,
                field: minEl,
                error: t("clock-timer-positive-duration", "Enter a duration greater than zero."),
            };
        }
        return { ok: true, totalMs: totalMs, minutes: minutes.value, seconds: seconds.value, error: "", field: null };
    }

    function showTimerError(result) {
        var box = root();
        if (!box) return;
        var error = box.querySelector("#gb-clock-t-error");
        var minEl = box.querySelector("#gb-clock-t-min");
        var secEl = box.querySelector("#gb-clock-t-sec");
        if (minEl) minEl.setAttribute("aria-invalid", result.ok ? "false" : String(result.field === minEl));
        if (secEl) secEl.setAttribute("aria-invalid", result.ok ? "false" : String(result.field === secEl));
        if (!error) return;
        error.textContent = result.ok ? "" : result.error;
        error.hidden = result.ok;
    }

    function applyTimerInputs() {
        var box = root();
        var result = readTimerInputs();
        showTimerError(result);
        timer.totalMs = result.ok ? result.totalMs : 0;
        timer.remainingMs = timer.totalMs;
        if (!box) return result;
        var display = box.querySelector("#gb-clock-t-display");
        var fill = box.querySelector("#gb-clock-t-fill");
        if (!result.ok) {
            if (display) {
                display.textContent = "--:--";
                display.classList.remove("done");
            }
            if (fill) fill.style.width = "0%";
            return result;
        }
        renderTimer(timer.remainingMs);
        return result;
    }

    function renderTimer(remainingMs) {
        var box = root();
        if (!box) return;
        var display = box.querySelector("#gb-clock-t-display");
        var fill = box.querySelector("#gb-clock-t-fill");
        if (display) {
            var totalSeconds = Math.ceil(remainingMs / 1000);
            display.textContent = pad(totalSeconds / 60) + ":" + pad(totalSeconds % 60);
            display.classList.toggle("done",
                timer.running === false && remainingMs === 0 && timer.totalMs > 0);
        }
        if (fill && timer.totalMs > 0) {
            fill.style.width = Math.max(0, Math.min(100,
                (remainingMs / timer.totalMs) * 100)) + "%";
        }
    }

    function timerTick() {
        var remaining = Math.max(0, timer.deadline - Date.now());
        timer.remainingMs = remaining;
        if (remaining === 0) {
            pauseTimer();
            beep(3);
        }
        renderTimer(remaining);
    }

    function pauseTimer() {
        timer.running = false;
        clearInterval(timer.handle);
        timer.handle = null;
        var box = root();
        var button = box ? box.querySelector("#gb-clock-t-start") : null;
        if (button) button.textContent = t("action-start", "Start");
    }

    function startPauseTimer() {
        var box = root();
        var button = box ? box.querySelector("#gb-clock-t-start") : null;
        if (timer.running) {
            pauseTimer();
            return;
        }
        if (timer.remainingMs <= 0) {
            var result = applyTimerInputs();
            if (!result.ok) {
                if (result.field && typeof result.field.focus === "function") result.field.focus();
                return;
            }
        }
        timer.deadline = Date.now() + timer.remainingMs;
        timer.running = true;
        if (button) button.textContent = t("action-pause", "Pause");
        timer.handle = setInterval(timerTick, 200);
        timerTick();
    }

    timer.resetFromInputs = function () {
        pauseTimer();
        applyTimerInputs();
    };

    timer.pause = pauseTimer;

    timer.bind = function (box) {
        if (!box) return;
        box.querySelector("#gb-clock-t-start").addEventListener("click", startPauseTimer);
        box.querySelector("#gb-clock-t-reset").addEventListener("click", timer.resetFromInputs);
        ["#gb-clock-t-min", "#gb-clock-t-sec"].forEach(function (selector) {
            box.querySelector(selector).addEventListener("input", function () {
                if (timer.running) return;
                applyTimerInputs();
            });
        });
        timer.resetFromInputs();
    };

    app.stopwatch = stopwatch;
    app.timer = timer;
    app.formatStopwatch = formatStopwatch;
})(window.GBClockApp = window.GBClockApp || {});
