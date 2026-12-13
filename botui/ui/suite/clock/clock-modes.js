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

    var stopwatch = {
        running: false,
        startedAt: 0,
        accumulated: 0,
        timer: null,
        laps: [],
    };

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
        var elapsed = stopwatch.accumulated +
            (stopwatch.running ? Date.now() - stopwatch.startedAt : 0);
        display.textContent = formatStopwatch(elapsed);
    }

    function toggleStopwatch() {
        var box = root();
        var button = box ? box.querySelector("#gb-clock-sw-start") : null;
        if (stopwatch.running) {
            stopwatch.accumulated += Date.now() - stopwatch.startedAt;
            stopwatch.running = false;
            if (button) button.textContent = t("action-start", "Start");
            clearInterval(stopwatch.timer);
            stopwatch.timer = null;
        } else {
            stopwatch.startedAt = Date.now();
            stopwatch.running = true;
            if (button) button.textContent = t("action-pause", "Pause");
            stopwatch.timer = setInterval(renderStopwatch, 100);
        }
        renderStopwatch();
    }

    function resetStopwatch() {
        stopwatch.running = false;
        stopwatch.accumulated = 0;
        stopwatch.laps = [];
        clearInterval(stopwatch.timer);
        stopwatch.timer = null;
        var box = root();
        var button = box ? box.querySelector("#gb-clock-sw-start") : null;
        if (button) button.textContent = t("action-start", "Start");
        var laps = box ? box.querySelector("#gb-clock-sw-laps") : null;
        if (laps) laps.innerHTML = "";
        renderStopwatch();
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
    }

    stopwatch.bind = function (box) {
        if (!box) return;
        box.querySelector("#gb-clock-sw-start").addEventListener("click", toggleStopwatch);
        box.querySelector("#gb-clock-sw-lap").addEventListener("click", addLap);
        box.querySelector("#gb-clock-sw-reset").addEventListener("click", resetStopwatch);
        renderStopwatch();
    };

    stopwatch.destroy = function () {
        if (stopwatch.running) {
            stopwatch.accumulated += Date.now() - stopwatch.startedAt;
            stopwatch.running = false;
        }
        clearInterval(stopwatch.timer);
        stopwatch.timer = null;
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

    function readTimerInputs() {
        var box = root();
        if (!box) return 0;
        var minutes = parseInt(box.querySelector("#gb-clock-t-min").value, 10) || 0;
        var seconds = parseInt(box.querySelector("#gb-clock-t-sec").value, 10) || 0;
        return Math.max(0, minutes * 60000 + seconds * 1000);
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
            timer.totalMs = readTimerInputs();
            timer.remainingMs = timer.totalMs;
            if (timer.totalMs <= 0) return;
        }
        timer.deadline = Date.now() + timer.remainingMs;
        timer.running = true;
        if (button) button.textContent = t("action-pause", "Pause");
        timer.handle = setInterval(timerTick, 200);
        timerTick();
    }

    timer.resetFromInputs = function () {
        pauseTimer();
        timer.totalMs = readTimerInputs();
        timer.remainingMs = timer.totalMs;
        renderTimer(timer.remainingMs);
    };

    timer.pause = pauseTimer;

    timer.bind = function (box) {
        if (!box) return;
        box.querySelector("#gb-clock-t-start").addEventListener("click", startPauseTimer);
        box.querySelector("#gb-clock-t-reset").addEventListener("click", timer.resetFromInputs);
        ["#gb-clock-t-min", "#gb-clock-t-sec"].forEach(function (selector) {
            box.querySelector(selector).addEventListener("input", function () {
                if (timer.running) return;
                timer.totalMs = readTimerInputs();
                timer.remainingMs = timer.totalMs;
                renderTimer(timer.remainingMs);
            });
        });
        timer.resetFromInputs();
    };

    app.stopwatch = stopwatch;
    app.timer = timer;
    app.formatStopwatch = formatStopwatch;
})(window.GBClockApp = window.GBClockApp || {});
