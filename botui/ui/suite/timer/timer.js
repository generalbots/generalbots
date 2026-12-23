"use strict";

(function () {
  if (window.GBTimer) return;
  var STORAGE_KEY = "gb-timer-state-v1";
  var ROUTINES_KEY = "gb-timer-routines-v1";
  var NOTIFY_KEY = "gb-timer-notify-chat";
  var MAX_CUSTOM_SECONDS = 24 * 60 * 60;
  var totalSeconds = 25 * 60;
  var remaining = totalSeconds;
  var running = false;
  var paused = false;
  var interval = null;
  var sessions = 0;
  var endsAt = null;
  var currentModeMin = 25;
  var currentModeLabel = null;
  var currentModeType = "fixed";
  var currentRoutineId = null;
  var pendingRequest = null;
  var completedKey = null;
  var transition = null;
  var routines = [];
  // #3426 — a detached window must not keep ticking; state is saved first.
  if (window.GBAppLifecycle) {
    window.GBAppLifecycle.begin("timer");
    if (typeof window.GBAppLifecycle.onCleanup === "function") {
      window.GBAppLifecycle.onCleanup("timer", function () { destroy(); });
    }
  }
  function t(key, fallback, params) {
    var value = window.gbT && window.gbT(key, fallback, params || {});
    if (value != null) return String(value);
    return fallback.replace(/\{(\w+)\}/g, function (match, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name) ? params[name] : match;
    });
  }
  function parseWholeNumber(value) {
    if (typeof value === "number") {
      return Number.isSafeInteger(value) && value >= 0 ? value : null;
    }
    if (typeof value !== "string") return null;
    var text = value.trim();
    if (!/^[0-9]+$/.test(text)) return null;
    var parsed = Number(text);
    return Number.isSafeInteger(parsed) && parsed >= 0 ? parsed : null;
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
  function loadRoutines() {
    try {
      var raw = localStorage.getItem(ROUTINES_KEY);
      var parsed = raw ? JSON.parse(raw) : [];
      if (!Array.isArray(parsed)) return [];
      return parsed.map(function (item) {
        if (!item || typeof item !== "object") return null;
        var seconds = parseWholeNumber(item.totalSeconds);
        var name = String(item.name || "").trim().slice(0, 60);
        if (!name || seconds == null || seconds < 1 || seconds > MAX_CUSTOM_SECONDS) return null;
        return {
          id: String(item.id || ""),
          name: name,
          totalSeconds: seconds,
          updatedAt: parseInt(item.updatedAt, 10) || 0
        };
      }).filter(function (item) { return item && item.id; });
    } catch (e) { return []; }
  }
  function saveRoutines(next) {
    try {
      localStorage.setItem(ROUTINES_KEY, JSON.stringify(next));
      routines = next;
      return true;
    } catch (error) {
      routineStatus(error.name === "QuotaExceededError"
        ? t("error-storage-full", "Storage quota exceeded.")
        : t("error-storage-unavailable", "Storage service is unavailable."));
      return false;
    }
  }
  function saveState() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({
        totalSeconds: totalSeconds,
        remaining: running && endsAt ? Math.max(0, Math.ceil((endsAt - Date.now()) / 1000)) : remaining,
        running: running,
        paused: paused,
        endsAt: endsAt,
        sessions: sessions,
        modeMin: currentModeMin,
        modeLabel: currentModeLabel,
        modeType: currentModeType,
        routineId: currentRoutineId,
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
  function getCurrentModeLabel() {
    return currentModeLabel || getLabelForMin(currentModeMin);
  }
  function nextModeMin(min) {
    if (min === 5) return 15;
    if (min === 15) return 25;
    return 5;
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
      from: item.fromLabel || getLabelForMin(item.fromMin),
      to: item.toLabel || getLabelForMin(item.toMin)
    });
  }
  function readTransition(raw) {
    if (!raw || typeof raw !== "object") return null;
    var fromMin = parseFloat(raw.fromMin);
    var toMin = parseFloat(raw.toMin);
    if (!isFinite(fromMin) || fromMin <= 0) return null;
    if (nextModeMin(fromMin) !== toMin) return null;
    return {
      fromMin: fromMin,
      toMin: toMin,
      fromLabel: raw.fromLabel ? String(raw.fromLabel) : null,
      toLabel: raw.toLabel ? String(raw.toLabel) : null,
      at: parseInt(raw.at, 10) || 0,
      away: raw.away === true
    };
  }
  function syncSessions() {
    var el = document.getElementById("timerSessions");
    if (el && sessions > 0) {
      el.textContent = sessions === 1
        ? t("timer-session-one", "1 session completed")
        : t("timer-session-many", "{count} sessions completed", { count: sessions });
    }
  }
  function updateChrome() {
    var labelEl = document.getElementById("timerLabel");
    if (labelEl) labelEl.textContent = paused
      ? t("timer-mode-paused", "{mode} · Paused", { mode: getCurrentModeLabel() })
      : getCurrentModeLabel();
    var phase = document.getElementById("timerPhase");
    if (phase) {
      phase.textContent = transition
        ? transitionText(transition)
        : t("timer-phase-active", "Active phase: {mode}", { mode: getCurrentModeLabel() });
    }
    var ends = document.getElementById("timerEnds");
    if (ends) {
      if (transition) ends.textContent = t("timer-ready-hint", "Tap Start when you are ready.");
      else if (running && endsAt) ends.textContent = t("timer-expected-finish", "Expected to finish at {time}", { time: formatClock(endsAt) });
      else if (paused) ends.textContent = t("timer-paused-at", "Paused with {time} left", { time: formatDuration(remaining) });
      else ends.textContent = "";
    }
    var next = document.getElementById("timerNext");
    if (next) {
      var upcoming = transition ? currentModeMin : nextModeMin(currentModeMin);
      next.textContent = t("timer-next-interval", "Next interval: {mode} ({minutes} min)", {
        mode: getLabelForMin(upcoming),
        minutes: upcoming
      });
    }
    var startBtn = document.getElementById("timerStart"), pauseBtn = document.getElementById("timerPause"), resumeBtn = document.getElementById("timerResume");
    if (startBtn) startBtn.hidden = running || paused;
    if (pauseBtn) pauseBtn.hidden = !running;
    if (resumeBtn) resumeBtn.hidden = !paused;
    document.querySelectorAll(".timer-mode").forEach(function (m) {
      var isCustom = m.dataset.mode === "custom";
      m.classList.toggle("active", isCustom
        ? currentModeType !== "fixed"
        : parseInt(m.dataset.min, 10) === currentModeMin && currentModeType === "fixed");
    });
  }
  function applyMode(min) {
    var mins = parseInt(min, 10) || 25;
    clearModePrompt();
    currentModeMin = mins;
    currentModeLabel = null;
    currentModeType = "fixed";
    currentRoutineId = null;
    totalSeconds = mins * 60;
    remaining = totalSeconds;
    running = false;
    paused = false;
    endsAt = null;
    completedKey = null;
    transition = null;
    if (interval) { clearInterval(interval); interval = null; }
    updateDisplay();
    updateChrome();
    saveState();
  }
  function applyDuration(seconds, label, routineId, type) {
    var value = parseWholeNumber(seconds);
    if (value == null || value < 1 || value > MAX_CUSTOM_SECONDS) return false;
    clearModePrompt();
    currentModeMin = Math.max(1, Math.round(value / 60));
    currentModeLabel = String(label || t("timer-mode-custom", "Custom"));
    currentModeType = type || "custom";
    currentRoutineId = routineId || null;
    totalSeconds = value;
    remaining = totalSeconds;
    running = false;
    paused = false;
    endsAt = null;
    completedKey = null;
    transition = null;
    if (interval) { clearInterval(interval); interval = null; }
    updateCustomInputs();
    updateDisplay();
    updateChrome();
    saveState();
    return true;
  }
  function hasActiveSession() {
    return running || paused;
  }
  function clearModePrompt() {
    pendingRequest = null;
    var prompt = document.getElementById("timerModePrompt");
    if (prompt) prompt.hidden = true;
  }
  function updateModePrompt() {
    var prompt = document.getElementById("timerModePrompt");
    if (!pendingRequest) {
      if (prompt) prompt.hidden = true;
      return;
    }
    var text = document.getElementById("timerModePromptText");
    var keep = document.getElementById("timerModeKeep");
    var targetLabel = pendingRequest.targetLabel || (pendingRequest.kind === "fixed"
      ? getLabelForMin(pendingRequest.min)
      : (pendingRequest.label || t("timer-mode-custom", "Custom")));
    if (keep) {
      var key = running ? "timer-mode-keep" : "action-cancel";
      keep.dataset.i18n = key;
      keep.textContent = t(key, running ? "Keep running" : "Cancel");
    }
    if (text) {
      text.textContent = running
        ? t("timer-mode-switch-question",
          "Switch to {mode}? The current {current} session will keep running until you choose Switch.", {
            mode: targetLabel, current: getCurrentModeLabel()
          })
        : t("timer-mode-paused", "{mode} · Paused", { mode: getCurrentModeLabel() }) +
          " → " + targetLabel;
    }
    if (prompt) prompt.hidden = false;
  }
  function applyRequest(request) {
    if (!request) return false;
    clearModePrompt();
    if (request.kind === "fixed") {
      applyMode(request.min);
      return true;
    }
    return applyDuration(request.seconds, request.label, request.routineId, request.type);
  }
  function requestAlternative(request) {
    if (!request) return false;
    if (!hasActiveSession()) return applyRequest(request);
    pendingRequest = request;
    updateModePrompt();
    var keep = document.getElementById("timerModeKeep");
    if (keep && keep.focus) keep.focus();
    return false;
  }
  function keepSession() {
    if (!pendingRequest) return false;
    clearModePrompt();
    return true;
  }
  function setMode(min) {
    var mins = parseInt(min, 10) || 25;
    if (mins === currentModeMin && currentModeType === "fixed") return true;
    // Tapping another mode keeps a running session until an explicit switch.
    return requestAlternative({
      kind: "fixed",
      min: mins,
      targetLabel: getLabelForMin(mins)
    });
  }
  function requestCustomDuration(seconds, label, routineId, type) {
    var value = parseWholeNumber(seconds);
    if (value == null || value < 1 || value > MAX_CUSTOM_SECONDS) return false;
    var name = String(label || t("timer-mode-custom", "Custom"));
    return requestAlternative({
      kind: "duration",
      seconds: value,
      label: name,
      routineId: routineId || null,
      type: type || "custom",
      targetLabel: name
    });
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
  // so the transition is visible and survives sleep or a reopen.
  function enterReady(fromMin, at, away) {
    var toMin = nextModeMin(fromMin);
    var fromLabel = getCurrentModeLabel();
    currentModeMin = toMin;
    currentModeLabel = null;
    currentModeType = "fixed";
    currentRoutineId = null;
    totalSeconds = toMin * 60;
    remaining = totalSeconds;
    running = false;
    paused = false;
    endsAt = null;
    clearModePrompt();
    if (interval) { clearInterval(interval); interval = null; }
    transition = {
      fromMin: fromMin,
      toMin: toMin,
      fromLabel: fromLabel,
      toLabel: getLabelForMin(toMin),
      at: at || Date.now(),
      away: !!away
    };
    updateDisplay();
    updateChrome();
    saveState();
  }
  function updateCustomInputs() {
    var minutes = document.getElementById("timerCustomMinutes");
    var seconds = document.getElementById("timerCustomSeconds");
    if (currentModeType === "fixed") return;
    if (minutes) minutes.value = String(Math.floor(totalSeconds / 60));
    if (seconds) seconds.value = String(totalSeconds % 60);
  }
  function routineStatus(message) {
    var el = document.getElementById("timerRoutineStatus");
    if (el) el.textContent = message || "";
  }
  function customErrorStatus(message, invalidFields) {
    var el = document.getElementById("timerCustomError");
    if (el) el.textContent = message || "";
    ["timerCustomMinutes", "timerCustomSeconds"].forEach(function (id) {
      var field = document.getElementById(id);
      if (!field) return;
      if (invalidFields && invalidFields.indexOf(id) !== -1) field.setAttribute("aria-invalid", "true");
      else field.removeAttribute("aria-invalid");
    });
  }
  function readCustomDurationInput() {
    var minutesEl = document.getElementById("timerCustomMinutes");
    var secondsEl = document.getElementById("timerCustomSeconds");
    if (!minutesEl || !secondsEl) {
      return { ok: false, reason: "format", invalid: [] };
    }
    var minutes = parseWholeNumber(minutesEl.value);
    var seconds = parseWholeNumber(secondsEl.value);
    var invalid = [];
    if (minutes == null) invalid.push("timerCustomMinutes");
    if (seconds == null) invalid.push("timerCustomSeconds");
    if (invalid.length) return { ok: false, reason: "format", invalid: invalid };
    if (seconds > 59) return { ok: false, reason: "seconds", invalid: ["timerCustomSeconds"] };
    var value = minutes * 60 + seconds;
    if (value < 1 || value > MAX_CUSTOM_SECONDS) {
      return { ok: false, reason: "range", invalid: ["timerCustomMinutes", "timerCustomSeconds"] };
    }
    return { ok: true, seconds: value, invalid: [] };
  }
  function readCustomDuration() {
    var state = readCustomDurationInput();
    return state.ok ? state.seconds : 0;
  }
  function durationErrorText(state) {
    if (state && state.reason === "range") {
      return t("timer-routine-invalid-duration", "Enter a duration between 1 second and 24 hours.");
    }
    return t("timer-custom-invalid-duration",
      "Enter whole numbers only for minutes and seconds (0–59 seconds); decimals and exponents are not accepted.");
  }
  function applyCustomFromInputs() {
    var state = readCustomDurationInput();
    if (!state.ok) {
      clearModePrompt();
      customErrorStatus(durationErrorText(state), state.invalid);
      return false;
    }
    var nameEl = document.getElementById("timerRoutineName");
    var name = nameEl && String(nameEl.value || "").trim();
    var label = name || t("timer-mode-custom", "Custom");
    customErrorStatus("");
    return requestCustomDuration(state.seconds, label, null, name ? "routine" : "custom");
  }
  function findRoutine(id) {
    return routines.filter(function (item) { return item.id === String(id); })[0] || null;
  }
  function renderRoutines() {
    var list = document.getElementById("timerRoutineList");
    var empty = document.getElementById("timerRoutinesEmpty");
    if (!list) return;
    while (list.firstChild) list.removeChild(list.firstChild);
    if (empty) empty.hidden = routines.length > 0;
    routines.forEach(function (routine) {
      var item = document.createElement("li");
      item.className = "timer-routine" + (currentRoutineId === routine.id ? " active" : "");
      var use = document.createElement("button");
      use.type = "button";
      use.className = "timer-routine-use";
      use.setAttribute("aria-label", t("timer-routine-use-label", "Use {name}", { name: routine.name }));
      var name = document.createElement("span");
      name.textContent = routine.name;
      var duration = document.createElement("span");
      duration.className = "timer-routine-duration";
      duration.textContent = formatDuration(routine.totalSeconds);
      use.appendChild(name);
      use.appendChild(duration);
      use.addEventListener("click", function () { useRoutine(routine.id); });
      var remove = document.createElement("button");
      remove.type = "button";
      remove.className = "timer-routine-delete";
      remove.textContent = t("timer-routine-delete", "Delete");
      remove.setAttribute("aria-label", t("timer-routine-delete-label", "Delete {name}", { name: routine.name }));
      remove.addEventListener("click", function () { deleteRoutine(routine.id); });
      item.appendChild(use);
      item.appendChild(remove);
      list.appendChild(item);
    });
  }
  function useRoutine(id) {
    var routine = findRoutine(id);
    if (!routine) return false;
    var nameEl = document.getElementById("timerRoutineName");
    if (nameEl) nameEl.value = routine.name;
    var applied = requestCustomDuration(routine.totalSeconds, routine.name, routine.id, "routine");
    routineStatus(applied ? t("timer-routine-loaded", "Loaded {name}.", { name: routine.name }) : "");
    return applied;
  }
  function saveRoutine() {
    var nameEl = document.getElementById("timerRoutineName");
    var name = nameEl && String(nameEl.value || "").trim().slice(0, 60);
    if (!name) {
      routineStatus(t("timer-routine-name-required", "Enter a name for this routine."));
      return false;
    }
    var duration = readCustomDurationInput();
    if (!duration.ok) {
      routineStatus(durationErrorText(duration));
      return false;
    }
    var seconds = duration.seconds;
    var next = routines.slice();
    var index = next.findIndex(item => item.name.toLowerCase() === name.toLowerCase());
    var id = index < 0 ? "routine-" + Date.now() + "-" + Math.random().toString(36).slice(2, 8) : next[index].id;
    next[index < 0 ? next.length : index] = { id, name, totalSeconds: seconds, updatedAt: Date.now() };
    if (!saveRoutines(next)) return false;
    renderRoutines();
    routineStatus(t("timer-routine-saved", "Saved {name}.", { name: name }));
    return true;
  }
  function deleteRoutine(id) {
    var routine = findRoutine(id);
    if (!routine) return false;
    if (!saveRoutines(routines.filter(item => item.id !== routine.id))) return false;
    if (currentRoutineId === routine.id) currentRoutineId = null;
    renderRoutines();
    saveState();
    routineStatus(t("timer-routine-deleted", "Deleted {name}.", { name: routine.name }));
    return true;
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
      var attempts = 0, retry = setInterval(function () {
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
    var fromMin = currentModeMin, minutes = Math.ceil(totalSeconds / 60), label = getCurrentModeLabel();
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
    if (running && endsAt) remaining = Math.max(0, Math.ceil((endsAt - Date.now()) / 1000));
    else remaining -= 1;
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
    paused = false;
    endsAt = Date.now() + remaining * 1000;
    if (interval) clearInterval(interval);
    interval = setInterval(tick, 1000);
    updateDisplay();
    if (pendingRequest) updateModePrompt();
    updateChrome();
    saveState();
  }
  function pause() {
    if (!running) return;
    running = false;
    if (endsAt && remaining > 0) remaining = Math.max(0, Math.ceil((endsAt - Date.now()) / 1000));
    paused = remaining > 0;
    endsAt = null;
    if (interval) { clearInterval(interval); interval = null; }
    if (pendingRequest) updateModePrompt();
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
    paused = false;
    endsAt = null;
    completedKey = null;
    transition = null;
    clearModePrompt();
    if (interval) { clearInterval(interval); interval = null; }
    updateDisplay();
    updateChrome();
    saveState();
  }
  function skip() {
    var wasRunning = running;
    var next = nextModeMin(currentModeMin);
    running = false;
    paused = false;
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
    currentModeMin = parseFloat(st.modeMin) || 25;
    currentModeLabel = st.modeLabel ? String(st.modeLabel) : null;
    currentModeType = st.modeType || (currentModeMin === 5 || currentModeMin === 15 || currentModeMin === 25 ? "fixed" : "custom");
    currentRoutineId = st.routineId ? String(st.routineId) : null;
    var restoredTotal = parseWholeNumber(st.totalSeconds);
    totalSeconds = restoredTotal != null && restoredTotal >= 1 && restoredTotal <= MAX_CUSTOM_SECONDS
      ? restoredTotal
      : (currentModeMin * 60);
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
        updateCustomInputs();
        updateDisplay();
        updateChrome();
        if (interval) clearInterval(interval);
        interval = setInterval(tick, 1000);
        return;
      }
      // #3547 — slept or closed across the deadline: complete exactly once.
      remaining = 0; running = false; endsAt = deadline;
      updateDisplay();
      completePhase(deadline, true);
      return;
    }
    running = false;
    paused = false;
    endsAt = null;
    remaining = parseInt(st.remaining, 10);
    if (isNaN(remaining) || remaining < 0) remaining = totalSeconds;
    // Older snapshots only implied pause through elapsed whole seconds.
    paused = remaining > 0 && (st.paused === true || remaining < totalSeconds);
    if (transition) {
      totalSeconds = currentModeMin * 60;
      remaining = totalSeconds;
    } else if (remaining === 0) {
      // #3547 — legacy 00:00 state: show the next phase, not a stale zero.
      enterReady(currentModeMin, Date.now(), false);
      return;
    }
    updateDisplay();
    updateChrome();
    updateCustomInputs();
  }
  function openPlan() {
    var opened = window.GBTimerPlan && window.GBTimerPlan.open({
      mode: getCurrentModeLabel(),
      minutes: Math.ceil(totalSeconds / 60),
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
    var actions = {
      timerStart: start, timerPause: pause, timerResume: start,
      timerSkip: skip, timerReset: reset,
      timerCustomApply: applyCustomFromInputs, timerRoutineSave: saveRoutine, timerPlan: openPlan
    };
    Object.keys(actions).forEach(function (id) {
      var el = document.getElementById(id);
      if (el) el.addEventListener("click", actions[id]);
    });
    document.querySelectorAll(".timer-mode").forEach(function (m) {
      m.addEventListener("click", function () {
        if (m.dataset.mode === "custom") applyCustomFromInputs();
        else setMode(parseInt(m.dataset.min, 10), m.dataset.label);
      });
    });
    var keepBtn = document.getElementById("timerModeKeep");
    if (keepBtn) keepBtn.addEventListener("click", keepSession);
    var switchBtn = document.getElementById("timerModeSwitch");
    if (switchBtn) switchBtn.addEventListener("click", function () {
      if (!pendingRequest) return;
      applyRequest(pendingRequest);
    });
    document.addEventListener("keydown", function (event) {
      if (!pendingRequest) return;
      if (event.key !== "Escape" && event.key !== "Esc") return;
      if (typeof event.preventDefault === "function") event.preventDefault();
      keepSession();
    });
    var customForm = document.getElementById("timerCustomForm");
    if (customForm) customForm.addEventListener("submit", function (event) {
      event.preventDefault();
      applyCustomFromInputs();
    });
    ["timerCustomMinutes", "timerCustomSeconds", "timerRoutineName"].forEach(function (id) {
      var field = document.getElementById(id);
      if (field) field.addEventListener("keydown", function (event) {
        if (event.key !== "Enter") return;
        event.preventDefault();
        if (id === "timerRoutineName") saveRoutine();
        else applyCustomFromInputs();
      });
    });
    var notifyToggle = document.getElementById("timerNotifyChat");
    if (notifyToggle) {
      notifyToggle.checked = chatNotifyEnabled();
      notifyToggle.addEventListener("change", function () {
        try {
          localStorage.setItem(NOTIFY_KEY, notifyToggle.checked ? "true" : "false");
        } catch (e) { log(e, "timerNotifyChat"); }
      });
    }
    routines = loadRoutines();
    renderRoutines();
    restoreState();
    renderRoutines();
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
  window.GBTimer = {
    start: start,
    pause: pause,
    reset: reset,
    setMode: setMode,
    setCustomDuration: function (minutes, seconds, label) {
      var mins = parseWholeNumber(minutes);
      var secs = seconds === undefined ? 0 : parseWholeNumber(seconds);
      if (mins == null || secs == null || secs > 59) return false;
      var value = mins * 60 + secs;
      if (!isFinite(value) || value < 1 || value > MAX_CUSTOM_SECONDS) return false;
      return requestCustomDuration(value, label, null, "custom");
    },
    saveRoutine: saveRoutine,
    useRoutine: useRoutine,
    notify: notifyBot,
    destroy: destroy
  };
})();
