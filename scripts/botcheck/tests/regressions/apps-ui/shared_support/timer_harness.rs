pub const HARNESS_JS: &str = r####"
var __elements = {}, __modes = [], __storage = {}, __docListeners = {}, __intervals = [];
var __toasts = [], __notifications = [], __events = [], __clock = { at: 1700000000000 };
var __prevented = 0;
var __RealDate = globalThis.Date;
function assert(condition, message) {
  if (!condition) throw new Error("assertion failed: " + message);
}
function FakeDate() {
  var args = Array.prototype.slice.call(arguments);
  return args.length ? new __RealDate(args[0]) : new __RealDate(__clock.at);
}
FakeDate.now = function () { return __clock.at; };
FakeDate.parse = __RealDate.parse;
FakeDate.UTC = __RealDate.UTC;
function FakeClassList() { this._set = {}; }
FakeClassList.prototype.add = function (name) { this._set[name] = true; };
FakeClassList.prototype.remove = function (name) { delete this._set[name]; };
FakeClassList.prototype.toggle = function (name, force) {
  var on = force === undefined ? !this._set[name] : !!force;
  if (on) this._set[name] = true; else delete this._set[name];
  return on;
};
FakeClassList.prototype.contains = function (name) { return !!this._set[name]; };
function FakeElement(tag, id) {
  this.tagName = String(tag || "div").toUpperCase();
  this.id = id || "";
  this.textContent = "";
  this.value = "";
  this.hidden = false;
  this.checked = false;
  this.disabled = false;
  this.dataset = {};
  this.style = {};
  this.attributes = {};
  this.children = [];
  this.className = "";
  this.classList = new FakeClassList();
  this._listeners = {};
}
Object.defineProperty(FakeElement.prototype, "firstChild", {
  get: function () { return this.children.length ? this.children[0] : null; }
});
FakeElement.prototype.appendChild = function (child) { this.children.push(child); return child; };
FakeElement.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index !== -1) this.children.splice(index, 1);
  return child;
};
FakeElement.prototype.setAttribute = function (name, value) { this.attributes[name] = String(value); };
FakeElement.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
FakeElement.prototype.removeAttribute = function (name) { delete this.attributes[name]; };
FakeElement.prototype.addEventListener = function (type, fn) {
  (this._listeners[type] || (this._listeners[type] = [])).push(fn);
};
FakeElement.prototype.dispatchEvent = function (event) {
  var self = this;
  (this._listeners[event.type] || []).slice().forEach(function (fn) { fn.call(self, event); });
};
FakeElement.prototype.click = function () {
  this.dispatchEvent({ type: "click", target: this, currentTarget: this, preventDefault: function () {} });
};
function makeMode(min, label) {
  var el = new FakeElement("button", "mode-" + min);
  el.dataset.min = String(min);
  el.dataset.label = label;
  el.textContent = label;
  return el;
}
function boot(savedState, savedRoutines, at) {
  __clock.at = at == null ? 1700000000000 : at;
  __prevented = 0;
  __storage = {};
  if (savedState) __storage["gb-timer-state-v1"] = JSON.stringify(savedState);
  if (savedRoutines) __storage["gb-timer-routines-v1"] = JSON.stringify(savedRoutines);
  __intervals = [];
  __toasts = [];
  __notifications = [];
  __events = [];
  __docListeners = {};
  __elements = {};
  __modes = [makeMode(25, "Focus"), makeMode(5, "Short Break"), makeMode(15, "Long Break")];
  var custom = new FakeElement("button", "mode-custom");
  custom.dataset.mode = "custom";
  custom.textContent = "Custom";
  __modes.push(custom);
  [
    "timerDisplay", "timerStart", "timerPause", "timerResume", "timerSkip", "timerReset",
    "timerModePrompt", "timerModePromptText", "timerModeKeep", "timerModeSwitch",
    "timerPhase", "timerEnds", "timerNext", "timerPlan", "timerLabel", "timerNotifyChat",
    "timerSessions", "timerCustomForm", "timerCustomMinutes", "timerCustomSeconds",
    "timerRoutineName", "timerCustomApply", "timerRoutineSave", "timerCustomError",
    "timerRoutineStatus", "timerRoutinesEmpty", "timerRoutineList"
  ].forEach(function (id) { __elements[id] = new FakeElement("div", id); });
  __elements.timerModePrompt.hidden = true;
  __elements.timerPause.hidden = true;
  __elements.timerResume.hidden = true;
  __elements.timerCustomMinutes.value = "25";
  __elements.timerCustomSeconds.value = "0";
  globalThis.document = {
    readyState: "complete",
    hidden: false,
    title: "",
    addEventListener: function (type, fn) {
      (__docListeners[type] || (__docListeners[type] = [])).push(fn);
    },
    getElementById: function (id) {
      return Object.prototype.hasOwnProperty.call(__elements, id) ? __elements[id] : null;
    },
    createElement: function (tag) { return new FakeElement(tag); },
    querySelector: function (selector) {
      var match = /^\.timer-mode\[data-min="([^"]+)"\]$/.exec(selector);
      if (!match) return null;
      for (var i = 0; i < __modes.length; i += 1) {
        if (__modes[i].dataset.min === match[1]) return __modes[i];
      }
      return null;
    },
    querySelectorAll: function (selector) {
      return selector === ".timer-mode" ? __modes.slice() : [];
    }
  };
  globalThis.localStorage = {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(__storage, key) ? __storage[key] : null;
    },
    setItem: function (key, value) { __storage[key] = String(value); },
    removeItem: function (key) { delete __storage[key]; }
  };
  globalThis.setInterval = function (fn) {
    __intervals.push({ fn: fn, active: true });
    return __intervals.length;
  };
  globalThis.clearInterval = function (id) {
    if (id && __intervals[id - 1]) __intervals[id - 1].active = false;
  };
  globalThis.setTimeout = function () { return 0; };
  globalThis.clearTimeout = function () {};
  globalThis.CustomEvent = function (name, init) {
    this.type = name;
    this.detail = init && init.detail;
  };
  globalThis.Notification = function (title, init) {
    __notifications.push((init || {}).body || "");
  };
  globalThis.GBToasts = { show: function (title, body) { __toasts.push(body); } };
  globalThis.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  };
  globalThis.Date = FakeDate;
  globalThis.window = globalThis;
  globalThis.top = globalThis;
  globalThis.dispatchEvent = function (event) { __events.push(event); return true; };
  globalThis.gbLogError = function () {};
  globalThis.openDeepLink = function () {};
  delete globalThis.GBTimer;
  new Function(globalThis.__TIMER_SRC__)();
}
function state() { return JSON.parse(__storage["gb-timer-state-v1"]); }
function routines() { return JSON.parse(__storage["gb-timer-routines-v1"] || "[]"); }
function activeIntervals() {
  return __intervals.filter(function (item) { return item.active; });
}
function tick() {
  var active = activeIntervals();
  assert(active.length === 1, "expected one active interval, got " + active.length);
  active[0].fn();
}
function setCustom(minutes, seconds, name) {
  __elements.timerCustomMinutes.value = String(minutes);
  __elements.timerCustomSeconds.value = String(seconds);
  if (name !== undefined) __elements.timerRoutineName.value = name;
}
function click(id) { __elements[id].click(); }
function clickMode(min) {
  for (var i = 0; i < __modes.length; i += 1) {
    if (__modes[i].dataset.min === String(min)) { __modes[i].click(); return; }
  }
  throw new Error("mode " + min + " not found");
}
function escapeKey() {
  var list = (__docListeners.keydown || []).slice();
  assert(list.length > 0, "keydown listener registered");
  list.forEach(function (fn) {
    fn({ key: "Escape", preventDefault: function () { __prevented += 1; } });
  });
}
function clockAdvance(seconds) { __clock.at += seconds * 1000; }
function promptOpen() { return __elements.timerModePrompt.hidden === false; }
function snapshot() {
  var st = state();
  return JSON.stringify({
    modeMin: st.modeMin, modeLabel: st.modeLabel, modeType: st.modeType,
    totalSeconds: st.totalSeconds, remaining: st.remaining, running: st.running, paused: st.paused,
    endsAt: st.endsAt, sessions: st.sessions, transition: st.transition
  });
}
"####;

pub const SCENARIOS_JS: &str = r####"
(function () {
  var base = 1700000000000;

  // Running session: Use countdown opens the decision path and retains deadline.
  boot(null, null, base);
  click("timerStart");
  assert(activeIntervals().length === 1, "start arms one interval");
  clockAdvance(3);
  tick();
  assert(__elements.timerDisplay.textContent === "24:57", "running focus displays 24:57");
  var before = snapshot();
  click("timerCustomApply");
  assert(promptOpen(), "Use countdown opens decision prompt while running");
  assert(__elements.timerDisplay.textContent === "24:57", "display stays on original session");
  assert(__elements.timerStart.hidden && !__elements.timerPause.hidden, "Pause remains available");
  assert(snapshot() === before, "prompt does not mutate running state or persistence");
  assert(activeIntervals().length === 1, "prompt adds no interval");
  click("timerModeKeep");
  assert(!promptOpen(), "Keep closes prompt");
  assert(snapshot() === before, "Keep retains running deadline and persistence");
  assert(activeIntervals().length === 1, "Keep keeps one interval");
  assert(__events.length === 0 && __notifications.length === 0, "Keep emits no notification");
  click("timerCustomApply");
  assert(promptOpen(), "prompt reopens");
  escapeKey();
  assert(!promptOpen(), "Escape closes prompt");
  assert(__prevented === 1, "Escape is intercepted");
  assert(snapshot() === before, "Escape retains running deadline and persistence");
  assert(__elements.timerDisplay.textContent === "24:57", "display unchanged by Keep/Escape");

  // Repeated clicks and time passing during confirmation; Switch applies once.
  click("timerCustomApply");
  setCustom(0, 20, "Quick");
  click("timerCustomApply");
  assert(promptOpen(), "repeated alternative clicks keep one prompt");
  assert(snapshot() === before, "repeated clicks retain deadline");
  clockAdvance(3);
  tick();
  assert(__elements.timerDisplay.textContent === "24:54", "time passes during prompt");
  assert(state().endsAt === JSON.parse(before).endsAt, "deadline stays original while time passes");
  assert(activeIntervals().length === 1, "still one interval during prompt");
  click("timerModeSwitch");
  assert(!promptOpen(), "Switch closes prompt");
  assert(__elements.timerDisplay.textContent === "00:20", "Switch applies chosen duration once");
  var switched = state();
  assert(switched.running === false && switched.totalSeconds === 20 && switched.remaining === 20,
    "switched duration persisted idle");
  assert(switched.modeType === "routine" && switched.modeLabel === "Quick", "chosen label and type applied");
  assert(activeIntervals().length === 0, "Switch clears interval");
  assert(__toasts.length === 0 && __notifications.length === 0 && __events.length === 0,
    "Switch emits no notification");
  var switchedSnapshot = snapshot();
  click("timerModeSwitch");
  click("timerModeKeep");
  assert(snapshot() === switchedSnapshot, "stale prompt button clicks are no-ops");

  // Paused session: Use countdown, Keep and Escape retain remainder/mode/label/state.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(24 * 60 + 6);
  tick();
  click("timerPause");
  assert(__elements.timerDisplay.textContent === "00:54", "paused at 00:54");
  assert(__elements.timerLabel.textContent === "Focus · Paused", "paused label");
  var pausedBefore = snapshot();
  setCustom(0, 20, "Quick");
  click("timerCustomApply");
  assert(promptOpen(), "Use countdown prompts when paused");
  assert(__elements.timerDisplay.textContent === "00:54", "paused remainder retained");
  assert(snapshot() === pausedBefore, "paused mode, label, state and persistence retained");
  assert(__elements.timerLabel.textContent === "Focus · Paused", "paused label retained");
  assert(__elements.timerModePromptText.textContent.indexOf("Focus · Paused") === 0,
    "paused prompt names paused session");
  assert(__elements.timerModeKeep.textContent === "Cancel", "paused prompt offers Cancel");
  click("timerModeKeep");
  assert(!promptOpen(), "paused Keep closes prompt");
  assert(snapshot() === pausedBefore, "Keep retains paused remainder");
  click("timerCustomApply");
  escapeKey();
  assert(!promptOpen(), "paused Escape closes prompt");
  assert(snapshot() === pausedBefore, "Escape retains paused remainder");

  // Custom mode button follows the same decision path.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(2);
  tick();
  setCustom(1, 30, "");
  __modes[3].click();
  assert(promptOpen(), "Custom mode button prompts while running");
  assert(__elements.timerDisplay.textContent === "24:58", "Custom button retains countdown");
  click("timerModeKeep");

  // Fixed mode follows same decision path and applies once.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(5);
  tick();
  var runningFixed = snapshot();
  clickMode(5);
  assert(promptOpen(), "Short Break prompts while running");
  assert(__elements.timerModePromptText.textContent.indexOf("Short Break") !== -1,
    "fixed prompt names target mode");
  assert(snapshot() === runningFixed, "fixed prompt retains running state");
  click("timerModeSwitch");
  assert(__elements.timerDisplay.textContent === "05:00", "fixed Switch applies once");
  var fixedState = state();
  assert(fixedState.modeMin === 5 && fixedState.running === false && activeIntervals().length === 0,
    "fixed Switch state persists idle");
  assert(__toasts.length === 0 && __notifications.length === 0 && __events.length === 0,
    "fixed Switch emits no notification");

  // Pausing before the first tick still protects the entire session.
  boot(null, null, base);
  click("timerStart");
  click("timerPause");
  assert(!__elements.timerResume.hidden, "resume is available before the first tick");
  boot(JSON.parse(JSON.stringify(state())), null, base);
  setCustom(0, 20, "Quick");
  click("timerCustomApply");
  assert(promptOpen(), "immediate pause survives reload and asks before switching");
  click("timerModeKeep");
  assert(__elements.timerDisplay.textContent === "25:00", "keep the full paused duration");
  click("timerReset");
  click("timerCustomApply");
  assert(!promptOpen(), "reset releases the paused session");

  // Saving a preset alone never replaces a paused or idle session.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(24 * 60 + 6);
  tick();
  click("timerPause");
  var pausedForSave = snapshot();
  setCustom(0, 20, "Quick");
  click("timerRoutineSave");
  assert(__elements.timerRoutineStatus.textContent === "Saved Quick.", "routine saved status");
  var savedRoutine = routines();
  assert(savedRoutine.length === 1 && savedRoutine[0].name === "Quick" && savedRoutine[0].totalSeconds === 20,
    "routine persisted locally");
  assert(snapshot() === pausedForSave, "saving routine does not replace paused session");
  assert(__elements.timerDisplay.textContent === "00:54", "paused timer unchanged by save");
  assert(__elements.timerLabel.textContent === "Focus · Paused", "paused label unchanged by save");
  assert(!promptOpen(), "save alone does not open switch prompt");
  setCustom(0, 40, "Quick");
  __elements.timerRoutineName.dispatchEvent({ type: "keydown", key: "Enter", preventDefault() {} });
  assert(routines().length === 1 && routines()[0].id === savedRoutine[0].id && routines()[0].totalSeconds === 40,
    "Enter on the name saves changes without creating a duplicate");
  assert(snapshot() === pausedForSave && !promptOpen(), "saving by keyboard leaves the session alone");
  const originalSet = localStorage.setItem;
  localStorage.setItem = function () { throw {name: "QuotaExceededError"}; };
  setCustom(0, 50, "Quick");
  assert(!GBTimer.saveRoutine(), "storage failure must not report a successful edit");
  assert(__elements.timerRoutineStatus.textContent === "Storage quota exceeded.", "storage failure is visible");
  __elements.timerRoutineList.children[0].children[1].click();
  assert(__elements.timerRoutineList.children.length === 1, "failed delete keeps the saved row");
  localStorage.setItem = originalSet;
  __elements.timerRoutineList.children[0].children[0].click();
  click("timerModeSwitch");
  assert(__elements.timerDisplay.textContent === "00:40", "failed edit and delete retain the saved duration");
  boot(null, null, base);
  var idleBefore = snapshot();
  setCustom(0, 20, "Quick");
  click("timerRoutineSave");
  assert(snapshot() === idleBefore, "saving preset alone does not replace idle session");

  // Saved routine reuse uses the decision path while active.
  boot(null, [{ id: "r-quick", name: "Quick", totalSeconds: 20, updatedAt: 1 }], base);
  click("timerStart");
  clockAdvance(3);
  tick();
  var beforeRoutine = state();
  var list = __elements.timerRoutineList;
  assert(list.children.length === 1, "saved routine rendered");
  var useButton = list.children[0].children[0];
  assert(useButton.className === "timer-routine-use", "routine use button present");
  useButton.click();
  assert(promptOpen(), "saved routine prompts while running");
  assert(state().endsAt === beforeRoutine.endsAt, "routine prompt retains deadline");
  assert(__elements.timerDisplay.textContent === "24:57", "routine prompt retains display");
  click("timerModeKeep");
  assert(state().endsAt === beforeRoutine.endsAt, "Keep retains deadline after routine use");

  // Natural completion during the prompt dismisses it and notifies exactly once.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(3);
  tick();
  click("timerCustomApply");
  assert(promptOpen(), "prompt open before natural completion");
  clockAdvance(25 * 60);
  tick();
  assert(__elements.timerDisplay.textContent === "05:00", "completion arms Short Break");
  assert(__elements.timerLabel.textContent === "Short Break", "completion shows break label");
  assert(state().sessions === 1, "completion counted once");
  assert(__toasts.length === 1 && __notifications.length === 1 && __events.length === 1,
    "completion notifies exactly once");
  assert(!promptOpen(), "completion dismisses pending prompt");
  assert(activeIntervals().length === 0, "completion clears interval");
  var afterComplete = snapshot();
  click("timerModeSwitch");
  click("timerModeKeep");
  assert(snapshot() === afterComplete, "stale prompt buttons after completion are no-ops");
  assert(__toasts.length === 1 && __notifications.length === 1 && __events.length === 1,
    "stale clicks add no notification");

  // Reload and close/reopen while a prompt was open preserve original state.
  boot(null, null, base);
  click("timerStart");
  clockAdvance(3);
  tick();
  click("timerCustomApply");
  assert(promptOpen(), "running prompt before reload");
  var savedRunning = JSON.parse(JSON.stringify(state()));
  boot(savedRunning, null, __clock.at);
  assert(!promptOpen(), "reload drops transient prompt");
  assert(__elements.timerDisplay.textContent === "24:57", "reload keeps running deadline display");
  assert(state().running === true && state().endsAt === savedRunning.endsAt, "reload keeps deadline");
  assert(activeIntervals().length === 1, "reload arms one interval");
  var reloadSnapshot = snapshot();
  click("timerModeSwitch");
  assert(snapshot() === reloadSnapshot, "no stale pending switch after reload");
  clockAdvance(2);
  tick();
  var beforeClose = state();
  globalThis.GBTimer.destroy();
  assert(activeIntervals().length === 0, "destroy clears interval");
  assert(state().running === true && state().endsAt === beforeClose.endsAt, "destroy persists deadline");
  var closedState = JSON.parse(JSON.stringify(state()));
  boot(closedState, null, __clock.at);
  assert(__elements.timerDisplay.textContent === "24:55", "reopen restores deadline remainder");
  assert(state().endsAt === beforeClose.endsAt, "reopen keeps deadline");

  boot(null, null, base);
  click("timerStart");
  clockAdvance(24 * 60 + 6);
  tick();
  click("timerPause");
  setCustom(0, 20, "Quick");
  click("timerCustomApply");
  assert(promptOpen(), "paused prompt before reload");
  var savedPaused = JSON.parse(JSON.stringify(state()));
  boot(savedPaused, null, __clock.at);
  assert(!promptOpen(), "reload drops paused prompt");
  assert(__elements.timerDisplay.textContent === "00:54", "reload keeps paused remainder");
  assert(__elements.timerLabel.textContent === "Focus · Paused", "reload keeps paused label");
  assert(state().remaining === 54 && state().running === false && state().modeType === "fixed",
    "reload keeps paused persistence");

  globalThis.__RESULT__ = "ok";
})();
"####;
