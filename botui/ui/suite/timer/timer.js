"use strict";

(function () {
  if (window.GBTimer) return;

  var STORAGE_KEY = "gb-timer-state-v1";
  var NOTIFY_KEY = "gb-timer-notify-chat";
  var totalSeconds = 25 * 60;
  var remaining = totalSeconds;
  var running = false;
  var interval = null;
  var sessions = 0;
  var endsAt = null;
  var currentModeMin = 25;
  var pendingModeMin = null;
  var completedKey = null;
  // #3547 — the phase that just ended and the one now armed. Persisted so a
  // wake or reopen explains the transition instead of showing a stale 00:00.
  var transition = null;

  // #3426 — a detached Timer window must not keep ticking. The state is
  // persisted first, so reopening restores the same remaining time.
  if (window.GBAppLifecycle) {
    window.GBAppLifecycle.begin("timer");
    if (typeof window.GBAppLifecycle.onCleanup === "function") {
      window.GBAppLifecycle.onCleanup("timer", function () { destroy(); });
    }
  }

  function t(key, fallback, params) {
    if (!window.gbT) return fallback;
    var value = window.gbT(key, fallback, params || {});
    return value == null ? fallback : String(value);
  }

  function log(error, where) {
    if (window.gbLogError) window.gbLogError(error, where);
    else console.error(where, error);
  }

  function loadState() {
    try {
      var raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return null;
      return JSON.parse(raw);
    } catch (e) { return null; }
  }

  function saveState() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({
        totalSeconds: totalSeconds,
        remaining: running && endsAt ? Math.max(0, Math.ceil((endsAt - Date.now()) / 1000)) : remaining,
        running: running,
        endsAt: endsAt,
        sessions: sessions,
        modeMin: currentModeMin,
        transition: transition
      }));
    } catch (e) {   }
  }

  function getLabelForMin(min) {
    var btn = document.querySelector('.timer-mode[data-min="' + String(min) + '"]');
    if (btn) {
      var lbl = (btn.textContent || '').trim();
      if (lbl) return lbl;
      if (btn.getAttribute('data-label')) return btn.getAttribute('data-label');
    }
    if (min === 5) return (window.gbT ? window.gbT('timer-mode-short-break', 'Short Break') : 'Short Break');
    if (min === 15) return (window.gbT ? window.gbT('timer-mode-long-break', 'Long Break') : 'Long Break');
    return (window.gbT ? window.gbT('timer-mode-focus', 'Focus') : 'Focus');
  }

  function nextModeMin(min) {
    if (min === 25) return 5;
    if (min === 5) return 15;
    return 25;
  }

  function formatClock(ts) {
    if (!ts) return "";
    try {
      return new Date(ts).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    } catch (e) {
      return "";
    }
  }

  function formatDuration(seconds) {
    var value = Math.max(0, Math.floor(seconds));
    return String(Math.floor(value / 60)).padStart(2, "0") + ":" + String(value % 60).padStart(2, "0");
  }

  function transitionText(item) {
    var fallback = item.away
      ? "{from} finished while you were away — {to} is ready"
      : "{from} complete — {to} is ready";
    return t(item.away ? "timer-transition-away" : "timer-transition-complete", fallback, {
      from: getLabelForMin(item.fromMin),
      to: getLabelForMin(item.toMin)
    });
  }

  function readTransition(raw) {
    if (!raw || typeof raw !== "object") return null;
    var fromMin = parseInt(raw.fromMin, 10);
    var toMin = parseInt(raw.toMin, 10);
    if (nextModeMin(fromMin) !== toMin) return null;
    return { fromMin: fromMin, toMin: toMin, at: parseInt(raw.at, 10) || 0, away: raw.away === true };
  }

  function syncSessions() {
    var el = document.getElementById("timerSessions");
    if (el && sessions > 0) el.textContent = sessions + " session" + (sessions === 1 ? "" : "s") + " completed";
  }

  function updateChrome() {
    var labelEl = document.getElementById("timerLabel");
    if (labelEl) labelEl.textContent = getLabelForMin(currentModeMin);
    var phase = document.getElementById("timerPhase");
    if (phase) {
      phase.textContent = transition
        ? transitionText(transition)
        : t("timer-phase-active", "Active phase: {mode}", { mode: getLabelForMin(currentModeMin) });
    }
    var ends = document.getElementById("timerEnds");
    if (ends) {
      if (transition) {
        ends.textContent = t("timer-ready-hint", "Tap Start when you are ready.");
      } else if (running && endsAt) {
        ends.textContent = t("timer-expected-finish", "Expected to finish at {time}", { time: formatClock(endsAt) });
      } else {
        ends.textContent = remaining > 0 && remaining < totalSeconds
          ? t("timer-paused-at", "Paused with {time} left", { time: formatDuration(remaining) })
          : "";
      }
    }
    var next = document.getElementById("timerNext");
    if (next) {
      var upcoming = transition ? currentModeMin : nextModeMin(currentModeMin);
      next.textContent = t("timer-next-interval", "Next interval: {mode} ({minutes} min)", {
        mode: getLabelForMin(upcoming),
        minutes: upcoming
      });
    }
    var startBtn = document.getElementById("timerStart");
    var pauseBtn = document.getElementById("timerPause");
    var resumeBtn = document.getElementById("timerResume");
    var paused = !running && remaining > 0 && remaining < totalSeconds;
    if (startBtn) startBtn.hidden = running || paused;
    if (pauseBtn) pauseBtn.hidden = !running;
    if (resumeBtn) resumeBtn.hidden = !paused;
    document.querySelectorAll(".timer-mode").forEach(function (m) {
      m.classList.toggle("active", parseInt(m.dataset.min, 10) === currentModeMin);
    });
  }

  function applyMode(min) {
    var mins = parseInt(min, 10) || 25;
    currentModeMin = mins;
    totalSeconds = mins * 60;
    remaining = totalSeconds;
    running = false;
    endsAt = null;
    completedKey = null;
    pendingModeMin = null;
    transition = null;
    if (interval) { clearInterval(interval); interval = null; }
    updateDisplay();
    updateChrome();
    saveState();
  }

  function setMode(min) {
    var mins = parseInt(min, 10) || 25;
    // Tapping another mode keeps a running session until an explicit switch.
    if ((running || (remaining > 0 && remaining < totalSeconds)) && mins !== currentModeMin) {
      pendingModeMin = mins;
      var prompt = document.getElementById("timerModePrompt");
      var text = document.getElementById("timerModePromptText");
      if (text) {
        text.textContent = t("timer-mode-switch-question",
          "Switch to {mode}? The current {current} session will keep running until you choose Switch.", {
            mode: getLabelForMin(mins),
            current: getLabelForMin(currentModeMin)
          });
      }
      if (prompt) prompt.hidden = false;
      return false;
    }
    applyMode(mins);
    return true;
  }

  function updateDisplay() {
    var el = document.getElementById("timerDisplay");
    if (!el) return;
    var r = remaining < 0 ? 0 : remaining;
    el.textContent = String(Math.floor(r / 60)).padStart(2, "0") + ":" + String(r % 60).padStart(2, "0");
    if (window.top === window) {
      try { document.title = el.textContent + " - Timer"; } catch (e) { log(e, "updateDisplay"); }
    }
  }

  // #3547 — a completed interval arms the next phase without auto-starting it,
  // so the transition is visible before the user commits to the break (or back
  // to focus) and survives a sleep or a reopen.
  function enterReady(fromMin, at, away) {
    var toMin = nextModeMin(fromMin);
    currentModeMin = toMin;
    totalSeconds = toMin * 60;
    remaining = totalSeconds;
    running = false;
    endsAt = null;
    if (interval) { clearInterval(interval); interval = null; }
    transition = { fromMin: fromMin, toMin: toMin, at: at || Date.now(), away: !!away };
    updateDisplay();
    updateChrome();
    saveState();
  }

  function timerMessage(label, minutes) {
    return "[Timer] " + label + " finished (" + minutes + " min). " +
      "Please confirm the session is over and suggest the next step.";
  }

  function chatComposerReady() {
    return typeof window.sendMessage === "function" && !!document.getElementById("messageInput");
  }

  function chatNotifyEnabled() {
    try {
      return localStorage.getItem(NOTIFY_KEY) === "true";
    } catch (e) {
      return false;
    }
  }

  function notifyBot(text) {
    var delivered = false;
    if (!chatNotifyEnabled()) {
      try {
        window.dispatchEvent(new CustomEvent("gb-timer-complete", {
          detail: { text: text, delivered: false, optIn: false },
        }));
      } catch (e) { log(e, "notifyBot"); }
      return false;
    }
    if (chatComposerReady()) {
      try {
        window.sendMessage(text);
        delivered = true;
      } catch (e) { delivered = false; }
    }
    if (!delivered) {
      try {
        if (typeof window.openDeepLink === "function") window.openDeepLink("chat", {});
      } catch (e) { log(e, "notifyBot"); }
      var attempts = 0;
      var retry = setInterval(function () {
        attempts += 1;
        if (chatComposerReady()) {
          clearInterval(retry);
          try { window.sendMessage(text); } catch (e) { log(e, "notifyBot"); }
          return;
        }
        if (attempts >= 20) clearInterval(retry);
      }, 250);
    }
    try {
      window.dispatchEvent(new CustomEvent("gb-timer-complete", {
        detail: { text: text, delivered: delivered },
      }));
    } catch (e) { log(e, "notifyBot"); }
    return delivered;
  }

  function completePhase(finishedAt, away) {
    var key = finishedAt || endsAt || Date.now();
    if (completedKey === key) return;
    completedKey = key;
    var fromMin = currentModeMin;
    var minutes = Math.round(totalSeconds / 60);
    var label = getLabelForMin(fromMin);
    sessions += 1;
    syncSessions();
    enterReady(fromMin, key, away);
    var text = transitionText(transition);
    if (window.GBToasts) window.GBToasts.show("Timer", text, "success");
    notifyBot(timerMessage(label, minutes));
    var notifAllowed = typeof window.gbDesktopNotificationsEnabled === "function"
      ? window.gbDesktopNotificationsEnabled()
      : localStorage.getItem("gb-desktop-notifications") !== "false";
    if (notifAllowed) {
      try { new Notification("Timer", { body: text }); } catch (e) { log(e, "completePhase"); }
    }
  }

  function tick() {
    if (running && endsAt) {
      remaining = Math.max(0, Math.ceil((endsAt - Date.now()) / 1000));
    } else {
      remaining -= 1;
    }
    if (remaining <= 0) {
      remaining = 0;
      updateDisplay();
      completePhase(endsAt, false);
      return;
    }
    updateDisplay();
    updateChrome();
    saveState();
  }

  function start() {
    if (running) return;
    transition = null;
    if (remaining <= 0) remaining = totalSeconds;
    running = true;
    endsAt = Date.now() + remaining * 1000;
    if (interval) clearInterval(interval);
    interval = setInterval(tick, 1000);
    updateDisplay();
    updateChrome();
    saveState();
  }

  function pause() {
    running = false;
    if (endsAt && remaining > 0) {
      remaining = Math.max(0, Math.ceil((endsAt - Date.now()) / 1000));
    }
    endsAt = null;
    if (interval) { clearInterval(interval); interval = null; }
    updateChrome();
    saveState();
  }

  function destroy() {
    saveState();
    if (interval) { clearInterval(interval); interval = null; }
  }

  function reset() {
    remaining = totalSeconds;
    running = false;
    endsAt = null;
    completedKey = null;
    transition = null;
    if (interval) { clearInterval(interval); interval = null; }
    updateDisplay();
    updateChrome();
    saveState();
  }

  function skip() {
    var wasRunning = running;
    var next = nextModeMin(currentModeMin);
    running = false;
    endsAt = null;
    completedKey = null;
    if (interval) { clearInterval(interval); interval = null; }
    applyMode(next);
    if (wasRunning) start();
    var announce = document.getElementById("timerPhase");
    if (announce) {
      announce.textContent = t("timer-skipped", "Skipped. Active phase: {mode}", {
        mode: getLabelForMin(currentModeMin)
      });
    }
  }

  function restoreState() {
    var st = loadState();
    if (!st || typeof st !== 'object') {
      applyMode(25);
      return;
    }
    currentModeMin = parseInt(st.modeMin, 10) || 25;
    totalSeconds = parseInt(st.totalSeconds, 10) || (currentModeMin * 60);
    sessions = parseInt(st.sessions, 10) || 0;
    syncSessions();
    transition = readTransition(st.transition);
    if (transition && transition.toMin !== currentModeMin) transition = null;
    if (transition && Date.now() - transition.at > 60000) transition.away = true;
    if (st.running && st.endsAt) {
      var deadline = parseInt(st.endsAt, 10);
      var rem = Math.ceil((deadline - Date.now()) / 1000);
      if (rem > 0) {
        transition = null;
        remaining = rem;
        running = true;
        endsAt = deadline;
        updateDisplay();
        updateChrome();
        if (interval) clearInterval(interval);
        interval = setInterval(tick, 1000);
        return;
      }
      // #3547 — the tab slept (or was closed) across the deadline. Complete
      // the interval exactly once, then arm the next phase for a clear handoff.
      remaining = 0;
      running = false;
      endsAt = deadline;
      updateDisplay();
      completePhase(deadline, true);
      return;
    }
    running = false;
    endsAt = null;
    remaining = parseInt(st.remaining, 10);
    if (isNaN(remaining) || remaining < 0) remaining = totalSeconds;
    if (transition) {
      remaining = totalSeconds;
    } else if (remaining === 0) {
      // #3547 — legacy state saved at 00:00 by the previous completion path:
      // show the next phase instead of a stale, unexplained zero.
      enterReady(currentModeMin, Date.now(), false);
      return;
    }
    updateDisplay();
    updateChrome();
  }

  function openPlan() {
    var opened = window.GBTimerPlan && window.GBTimerPlan.open({
      mode: getLabelForMin(currentModeMin),
      minutes: Math.round(totalSeconds / 60),
      anchorId: "gb-timer"
    });
    if (opened) return;
    var phase = document.getElementById("timerPhase");
    if (phase) {
      phase.textContent = t("timer-chat-unavailable",
        "Chat is not available here. Open Chat from the desktop to plan a focus block.");
    }
  }

  function boot() {
    document.querySelectorAll(".timer-mode").forEach(function (m) {
      m.addEventListener("click", function () {
        setMode(parseInt(m.dataset.min, 10), m.dataset.label);
      });
    });
    var startBtn = document.getElementById("timerStart");
    if (startBtn) startBtn.addEventListener("click", start);
    var pauseBtn = document.getElementById("timerPause");
    if (pauseBtn) pauseBtn.addEventListener("click", pause);
    var resumeBtn = document.getElementById("timerResume");
    if (resumeBtn) resumeBtn.addEventListener("click", start);
    var skipBtn = document.getElementById("timerSkip");
    if (skipBtn) skipBtn.addEventListener("click", skip);
    var resetBtn = document.getElementById("timerReset");
    if (resetBtn) resetBtn.addEventListener("click", reset);
    var keepBtn = document.getElementById("timerModeKeep");
    if (keepBtn) keepBtn.addEventListener("click", function () {
      pendingModeMin = null;
      var prompt = document.getElementById("timerModePrompt");
      if (prompt) prompt.hidden = true;
    });
    var switchBtn = document.getElementById("timerModeSwitch");
    if (switchBtn) switchBtn.addEventListener("click", function () {
      var next = pendingModeMin;
      var prompt = document.getElementById("timerModePrompt");
      if (prompt) prompt.hidden = true;
      if (next != null) applyMode(next);
    });
    var planBtn = document.getElementById("timerPlan");
    if (planBtn) planBtn.addEventListener("click", openPlan);
    var notifyToggle = document.getElementById("timerNotifyChat");
    if (notifyToggle) {
      notifyToggle.checked = chatNotifyEnabled();
      notifyToggle.addEventListener("change", function () {
        try {
          localStorage.setItem(NOTIFY_KEY, notifyToggle.checked ? "true" : "false");
        } catch (e) { log(e, "timerNotifyChat"); }
      });
    }
    restoreState();
    updateChrome();
    // Reconcile a suspended tab that crossed the deadline on return.
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) return;
      if (!running || !endsAt) return;
      var left = Math.ceil((endsAt - Date.now()) / 1000);
      if (left > 0) {
        remaining = left;
        updateDisplay();
        updateChrome();
        return;
      }
      remaining = 0;
      updateDisplay();
      completePhase(endsAt, true);
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }

  window.GBTimer = { start: start, pause: pause, reset: reset, setMode: setMode, notify: notifyBot, destroy: destroy };
})();
