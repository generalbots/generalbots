"use strict";


window.GBClockApp = window.GBClockApp || {};

(function (app) {
  var FALLBACK_ZONES = [
    "UTC", "America/Sao_Paulo", "America/New_York", "America/Los_Angeles",
    "Europe/London", "Europe/Berlin", "Africa/Cairo", "Asia/Dubai",
    "Asia/Tokyo", "Australia/Sydney",
  ];

  var state = {
    tab: "time",
    clockTimer: null,
    swRunning: false,
    swStartTs: 0,
    swAccumulated: 0,
    swTimer: null,
    swLaps: [],
    tTotalMs: 0,
    tDeadline: 0,
    tRemainingMs: 0,
    tRunning: false,
    tTimer: null,
    audioCtx: null,
    visibilityBound: false,
    windowId: "",
    closeBound: false,
  };

  // #3426 — the app window and the desktop widget share this implementation,
  // so both detach paths have to release the shared timers. `GBAppLifecycle`
  // clears the interval bucket when the window id closes; the explicit
  // `gb-window-close` listener below also covers hosts that load this module
  // without the lifecycle helper.
  if (window.GBAppLifecycle) {
    window.GBAppLifecycle.begin("clock");
    if (typeof window.GBAppLifecycle.onCleanup === "function") {
      window.GBAppLifecycle.onCleanup("clock", function () { app.destroy(); });
    }
  }

  function windowIdOf(box) {
    var host = box && box.closest ? box.closest(".window-element, .window-element-glass, .window") : null;
    return host && host.id ? String(host.id).replace(/^window-/, "") : "";
  }

  function bindWindowDetach() {
    if (state.closeBound) return;
    state.closeBound = true;
    document.addEventListener("gb-window-close", function (event) {
      var id = event && event.detail && event.detail.id;
      if (!id || !state.windowId || id !== state.windowId) return;
      app.destroy();
    });
  }

  var TAB_KEY = "gb-clock-tab";

  function t(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    var value = window.gbT(key, fallback, params || {});
    return value == null ? fallback : String(value);
  }

  function root() {
    return document.getElementById("gb-clock-root") ||
      (document.currentScript ? document.currentScript.closest(".gb-clock") : null);
  }

  function modeLabel(tab) {
    if (tab === "stopwatch") return t("clock-tab-stopwatch", "Stopwatch");
    if (tab === "timer") return t("clock-tab-timer", "Timer");
    return t("label-time", "Time");
  }

  function readTab() {
    try {
      var saved = window.sessionStorage.getItem(TAB_KEY);
      if (saved === "time" || saved === "stopwatch" || saved === "timer") return saved;
    } catch (e) { /* storage disabled */ }
    return "time";
  }

  function writeTab(tab) {
    try { window.sessionStorage.setItem(TAB_KEY, tab); } catch (e) { /* storage disabled */ }
  }

  function pad(n, width) {
    var s = String(Math.floor(Math.abs(n)));
    while (s.length < (width || 2)) s = "0" + s;
    return n < 0 ? "-" + s : s;
  }


  function fillTimezones(select) {
    if (!select) return;
    var zones = FALLBACK_ZONES;
    try {
      if (Intl.supportedValuesOf) zones = Intl.supportedValuesOf("timeZone");
    } catch (e) {   }
    var guess = "";
    try { guess = Intl.DateTimeFormat().resolvedOptions().timeZone || ""; } catch (e) { window.gbLogError ? gbLogError(e, "fillTimezones") : console.error("fillTimezones", e); }
    if (guess && zones.indexOf(guess) === -1) zones = [guess].concat(zones);
    select.innerHTML = "";
    zones.forEach(function (zone) {
      var opt = document.createElement("option");
      opt.value = zone;
      var label = zone.split("/").pop().replace(/_/g, " ");
      opt.textContent = label + " (" + zone + ")";
      select.appendChild(opt);
    });
    if (guess) select.value = guess;
  }

  function zoneOffsetMinutes(zone, at) {
    if (!zone) return -at.getTimezoneOffset();
    try {
      var parts = new Intl.DateTimeFormat("en", {
        timeZone: zone, timeZoneName: "shortOffset", hour: "2-digit",
      }).formatToParts(at);
      for (var i = 0; i < parts.length; i += 1) {
        if (parts[i].type === "timeZoneName") {
          var parsed = parseOffsetLabel(parts[i].value);
          if (parsed !== null) return parsed;
        }
      }
    } catch (e) {   }
    try {
      var fields = {};
      new Intl.DateTimeFormat("en-US", {
        timeZone: zone, hour12: false, year: "numeric", month: "2-digit",
        day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit",
      }).formatToParts(at).forEach(function (part) { fields[part.type] = part.value; });
      if (!fields.year) return null;
      var wall = Date.UTC(
        parseInt(fields.year, 10), parseInt(fields.month, 10) - 1,
        parseInt(fields.day, 10), parseInt(fields.hour, 10) % 24,
        parseInt(fields.minute, 10), parseInt(fields.second, 10)
      );
      var whole = Math.floor(at.getTime() / 1000) * 1000;
      return Math.round((wall - whole) / 60000);
    } catch (e2) {
      return null;
    }
  }

  function parseOffsetLabel(label) {
    if (!label) return null;
    var m = String(label).match(/GMT([+-])(\d{1,2})(?::?(\d{2}))?/);
    if (!m) return /^\(?(GMT|UTC)\)?$/i.test(String(label).trim()) ? 0 : null;
    var sign = m[1] === "-" ? -1 : 1;
    return sign * (parseInt(m[2], 10) * 60 + parseInt(m[3] || "0", 10));
  }

  function offsetLabel(minutes) {
    var abs = Math.abs(minutes);
    var mm = abs % 60;
    return "GMT" + (minutes < 0 ? "-" : "+") + Math.floor(abs / 60) + (mm ? ":" + pad(mm) : "");
  }

  function timezoneDiff(zone, at) {
    var zoneMin = zoneOffsetMinutes(zone, at);
    if (zoneMin === null) return "";
    var localMin = zoneOffsetMinutes("", at);
    if (localMin === null) return offsetLabel(zoneMin);
    var diff = zoneMin - localMin;
    var abs = Math.abs(diff);
    var text = (diff < 0 ? "-" : "+") + Math.floor(abs / 60) + "h";
    if (abs % 60) text += " " + pad(abs % 60) + "m";
    return offsetLabel(zoneMin) + " \u00b7 " + text + " vs local";
  }

  function stopClock() {
    if (state.clockTimer) {
      clearInterval(state.clockTimer);
      state.clockTimer = null;
    }
  }

  function tickClock() {
    var box = root();
    // #3361 — a widget host can be removed (close/re-render) while the interval
    // is running; stop the timer instead of ticking a detached host forever.
    if (!box) { stopClock(); return; }
    var digital = box.querySelector("#gb-clock-digital");
    var dateEl = box.querySelector("#gb-clock-date");
    var diffEl = box.querySelector("#gb-clock-diff");
    var tz = box.querySelector("#gb-clock-tz");
    if (!digital) return;
    var zone = tz ? tz.value : undefined;
    try {
      var now = new Date();
      digital.textContent = new Intl.DateTimeFormat([], {
        hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false,
        timeZone: zone,
      }).format(now);
      var offsetMin = zoneOffsetMinutes(zone, now);
      var meta = offsetMin === null ? (zone || "") : offsetLabel(offsetMin);
      if (dateEl) {
        var dateText = new Intl.DateTimeFormat([], {
          weekday: "long", year: "numeric", month: "long", day: "numeric",
          timeZone: zone,
        }).format(now);
        if (meta) dateText += " (" + meta + (zone ? ", " + zone : "") + ")";
        dateEl.textContent = dateText;
      }
      if (diffEl) diffEl.textContent = timezoneDiff(zone, now);
    } catch (e) {
      digital.textContent = "--:--:--";
    }
  }

  function startClock() {
    if (state.clockTimer || document.hidden) return;
    if (!root()) return;
    tickClock();
    state.clockTimer = setInterval(tickClock, 1000);
    if (!state.visibilityBound) {
      state.visibilityBound = true;
      document.addEventListener("visibilitychange", function () {
        if (document.hidden) {
          stopClock();
        } else {
          startClock();
        }
      });
    }
  }

  app.destroy = function () {
    stopClock();
    if (state.swRunning) {
      state.swAccumulated += Date.now() - state.swStartTs;
      state.swRunning = false;
    }
    clearInterval(state.swTimer);
    state.swTimer = null;
    pauseTimer();
  };


  function formatStopwatch(ms) {
    var minutes = Math.floor(ms / 60000);
    var seconds = Math.floor((ms % 60000) / 1000);
    var tenths = Math.floor((ms % 1000) / 100);
    return pad(minutes) + ":" + pad(seconds) + "." + tenths;
  }

  function renderStopwatch() {
    var box = root();
    if (!box) return;
    var display = box.querySelector("#gb-clock-sw-display");
    if (!display) return;
    var elapsed = state.swAccumulated +
      (state.swRunning ? Date.now() - state.swStartTs : 0);
    display.textContent = formatStopwatch(elapsed);
  }

  function toggleStopwatch() {
    var box = root();
    var btn = box ? box.querySelector("#gb-clock-sw-start") : null;
    if (state.swRunning) {
      state.swAccumulated += Date.now() - state.swStartTs;
      state.swRunning = false;
      if (btn) btn.textContent = t("action-start", "Start");
      clearInterval(state.swTimer);
      state.swTimer = null;
    } else {
      state.swStartTs = Date.now();
      state.swRunning = true;
      if (btn) btn.textContent = t("action-pause", "Pause");
      state.swTimer = setInterval(renderStopwatch, 100);
    }
    renderStopwatch();
  }

  function resetStopwatch() {
    state.swRunning = false;
    state.swAccumulated = 0;
    state.swLaps = [];
    clearInterval(state.swTimer);
    state.swTimer = null;
    var box = root();
    var btn = box ? box.querySelector("#gb-clock-sw-start") : null;
    if (btn) btn.textContent = t("action-start", "Start");
    var laps = box ? box.querySelector("#gb-clock-sw-laps") : null;
    if (laps) laps.innerHTML = "";
    renderStopwatch();
  }

  function addLap() {
    if (!state.swRunning) return;
    var box = root();
    var lapsEl = box ? box.querySelector("#gb-clock-sw-laps") : null;
    if (!lapsEl) return;
    var total = state.swAccumulated + (Date.now() - state.swStartTs);
    var previous = state.swLaps.reduce(function (acc, lap) { return acc + lap.split; }, 0);
    var split = total - previous;
    state.swLaps.push({ split: split, total: total });
    var li = document.createElement("li");
    var name = document.createElement("span");
    name.textContent = t("clock-lap", "Lap {n}", { n: state.swLaps.length });
    var value = document.createElement("span");
    value.textContent = formatStopwatch(split);
    li.appendChild(name);
    li.appendChild(value);
    lapsEl.insertBefore(li, lapsEl.firstChild);
  }


  function beep(times) {
    try {
      if (!state.audioCtx) {
        var Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return;
        state.audioCtx = new Ctx();
      }
      var ctx = state.audioCtx;
      for (var i = 0; i < times; i++) {
        var osc = ctx.createOscillator();
        var gain = ctx.createGain();
        osc.type = "square";
        osc.frequency.value = 880;
        gain.gain.setValueAtTime(0.08, ctx.currentTime + i * 0.22);
        osc.connect(gain).connect(ctx.destination);
        osc.start(ctx.currentTime + i * 0.22);
        osc.stop(ctx.currentTime + i * 0.22 + 0.12);
      }
    } catch (e) {   }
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
      display.classList.toggle("done", state.tRunning === false && remainingMs === 0 && state.tTotalMs > 0);
    }
    if (fill && state.tTotalMs > 0) {
      fill.style.width = Math.max(0, Math.min(100, (remainingMs / state.tTotalMs) * 100)) + "%";
    }
  }

  function timerTick() {
    var remaining = Math.max(0, state.tDeadline - Date.now());
    state.tRemainingMs = remaining;
    if (remaining === 0) {
      pauseTimer();
      beep(3);
    }
    renderTimer(remaining);
  }

  function startPauseTimer() {
    var box = root();
    var btn = box ? box.querySelector("#gb-clock-t-start") : null;
    if (state.tRunning) {
      pauseTimer();
      return;
    }
    if (state.tRemainingMs <= 0) {
      state.tTotalMs = readTimerInputs();
      state.tRemainingMs = state.tTotalMs;
      if (state.tTotalMs <= 0) return;
    }
    state.tDeadline = Date.now() + state.tRemainingMs;
    state.tRunning = true;
    if (btn) btn.textContent = t("action-pause", "Pause");
    state.tTimer = setInterval(timerTick, 200);
    timerTick();
  }

  function pauseTimer() {
    state.tRunning = false;
    clearInterval(state.tTimer);
    state.tTimer = null;
    var box = root();
    var btn = box ? box.querySelector("#gb-clock-t-start") : null;
    if (btn) btn.textContent = t("action-start", "Start");
  }

  function resetTimer() {
    pauseTimer();
    state.tTotalMs = readTimerInputs();
    state.tRemainingMs = state.tTotalMs;
    renderTimer(state.tRemainingMs);
  }


  function renderTabs(box) {
    box.querySelectorAll(".gb-clock-tab").forEach(function (tab) {
      tab.classList.toggle("active", tab.getAttribute("data-tab") === state.tab);
    });
    box.querySelector("#gb-clock-time").hidden = state.tab !== "time";
    box.querySelector("#gb-clock-stopwatch").hidden = state.tab !== "stopwatch";
    box.querySelector("#gb-clock-timer").hidden = state.tab !== "timer";
  }

  app.zoneOffsetMinutes = zoneOffsetMinutes;
  app.timezoneDiff = timezoneDiff;

  app.init = function () {
    var box = root();
    if (!box || box.dataset.clockInit === "1") return;
    box.dataset.clockInit = "1";

    // #3424 — the desktop widget renders this same implementation at
    // `/suite/clock/clock.html?widget=1`: compact time + date, no tabs.
    var widgetView = false;
    try {
      widgetView = new URLSearchParams(window.location.search).get("widget") === "1";
    } catch (e) {
      widgetView = /[?&]widget=1(?:[&#]|$)/.test(window.location.search || "");
    }
    if (widgetView) {
      box.classList.add("gb-clock-compact-view");
      state.tab = "time";
    } else {
      state.tab = readTab();
    }

    fillTimezones(box.querySelector("#gb-clock-tz"));

    var tabs = Array.prototype.slice.call(box.querySelectorAll(".gb-clock-tab"));
    tabs.forEach(function (tab) {
      tab.addEventListener("click", function () {
        state.tab = tab.getAttribute("data-tab");
        writeTab(state.tab);
        renderTabs(box);
        tab.focus();
      });
    });
    // #3533 — keyboard equivalents for the tab strip: arrows move the
    // selection, Home/End jump to the edges, and focus returns to the tab.
    box.querySelector(".gb-clock-tabs").addEventListener("keydown", function (event) {
      var current = event.target.closest ? event.target.closest(".gb-clock-tab") : null;
      if (!current) return;
      var index = tabs.indexOf(current);
      if (index === -1) return;
      var next = null;
      if (event.key === "ArrowRight") next = tabs[(index + 1) % tabs.length];
      else if (event.key === "ArrowLeft") next = tabs[(index - 1 + tabs.length) % tabs.length];
      else if (event.key === "Home") next = tabs[0];
      else if (event.key === "End") next = tabs[tabs.length - 1];
      if (!next) return;
      event.preventDefault();
      state.tab = next.getAttribute("data-tab");
      writeTab(state.tab);
      renderTabs(box);
      next.focus();
    });

    box.querySelector("#gb-clock-tz").addEventListener("change", tickClock);

    var ask = box.querySelector("#gb-clock-ask");
    if (ask) {
      ask.addEventListener("click", function () {
        if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
          var status = box.querySelector("#gb-clock-status");
          if (status) {
            status.hidden = false;
            status.textContent = t("clock-chat-unavailable",
              "Chat is not available here. Open Chat from the desktop to ask about time zones.");
          }
          return;
        }
        window.GBEntityChat.open({
          app: "clock",
          title: t("clock-ask-title", "Time zone help"),
          question: t("clock-ask-question",
            "How do I change the time zone shown in Clock, and how do I read the offset versus my local time?"),
          // Only the selected mode leaves the app; no location or tool state.
          context: { label: t("clock-ask-context", "Clock · {mode}", { mode: modeLabel(state.tab) }) },
          resolve: function () {
            return { allowed: !!box.isConnected };
          }
        });
      });
    }

    box.querySelector("#gb-clock-sw-start").addEventListener("click", toggleStopwatch);
    box.querySelector("#gb-clock-sw-lap").addEventListener("click", addLap);
    box.querySelector("#gb-clock-sw-reset").addEventListener("click", resetStopwatch);

    box.querySelector("#gb-clock-t-start").addEventListener("click", startPauseTimer);
    box.querySelector("#gb-clock-t-reset").addEventListener("click", resetTimer);

    ["#gb-clock-t-min", "#gb-clock-t-sec"].forEach(function (sel) {
      box.querySelector(sel).addEventListener("input", function () {
        if (state.tRunning) return;
        state.tTotalMs = readTimerInputs();
        state.tRemainingMs = state.tTotalMs;
        renderTimer(state.tRemainingMs);
      });
    });

    state.windowId = windowIdOf(box);
    bindWindowDetach();
    startClock();
    // The desktop widget removes its host through `gb-widget-remove`; stop the
    // shared clock/stopwatch/timer intervals instead of leaving them detached.
    box.addEventListener("gb-widget-remove", function () { app.destroy(); });
    renderStopwatch();
    resetTimer();
  };
})(window.GBClockApp);

(function () {
  function boot() { window.GBClockApp.init(); }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
})();
