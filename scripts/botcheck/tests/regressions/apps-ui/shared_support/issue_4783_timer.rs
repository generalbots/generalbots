pub const SCENARIOS_JS: &str = r####"
(function () {
  var base = 1700000000000;
  var disk = {}, source = globalThis.__TIMER_SRC__;
  var alice = "sample|east|alice", bob = "sample|east|bob";
  function reopen(scope, elapsed, denied) {
    if (globalThis.GBTimer) {
      window.GBTimer.destroy();
      assert(!window.GBTimer && !activeIntervals().length, "desktop teardown releases timer");
    }
    globalThis.__TIMER_SRC__ = "";
    boot(null, null, base + elapsed);
    __storage = disk;
    disk["gb-local-identity"] = scope;
    __elements.timerLocalHint = new FakeElement("p");
    __elements.timerNotificationsDenied = new FakeElement("p");
    if (denied) {
      Notification.permission = "denied";
      localStorage.getItem = localStorage.setItem = function () { throw new Error("denied"); };
    }
    new Function(source)();
  }
  function saved(kind, scope) {
    return JSON.parse(disk["gb-timer-" + kind + "-v1:" + encodeURIComponent(scope)]);
  }
  reopen(alice, 0);
  var list = saved("routines", alice);
  assert(list.map(function (r) { return r.totalSeconds; }).join(",") === "1500,300,60", "starter presets");
  assert(__elements.timerDisplay.textContent === "25:00", "fresh focus");
  assert(window.GBTimer.useRoutine("test-1"), "load one minute");
  click("timerStart");
  clockAdvance(3);
  tick();
  click("timerPause");
  reopen(alice, 5000);
  assert(__elements.timerDisplay.textContent === "00:57", "pause survives reopening");
  assert(saved("routines", alice).length === 3, "no duplicate presets");
  click("timerResume");
  disk["gb-local-identity"] = bob;
  click("timerReset");
  assert(saved("state", alice).running, "old window cannot overwrite running session after switch");
  reopen(bob, 6000);
  assert(__elements.timerDisplay.textContent === "25:00", "independent account");
  reopen("sample|west|alice", 7000);
  assert(__elements.timerDisplay.textContent === "25:00", "independent branch");
  reopen(alice, 64000);
  assert(__elements.timerDisplay.textContent === "05:00", "arms break while away");
  assert(saved("state", alice).sessions === 1 && !saved("state", alice).running, "completion counted once");
  assert(__events.length === 1 && !__events[0].detail.optIn, "chat off by default");
  for (var i = 0; i < 3; i++) __elements.timerRoutineList.firstChild.children[1].click();
  reopen(alice, 65000);
  assert(saved("state", alice).sessions === 1 && !__events.length, "reload does not repeat completion");
  assert(!__elements.timerRoutinesEmpty.hidden && !__elements.timerRoutineList.firstChild, "empty stays empty");
  reopen(alice, 66000, true);
  assert(__elements.timerLocalHint.attributes["data-i18n"] === "error-storage-unavailable", "honest blocked storage");
  window.GBTimer.setCustomDuration(0, 1);
  click("timerStart");
  clockAdvance(2);
  tick();
  assert(__elements.timerDisplay.textContent === "05:00", "blocked storage still supports local handoff");
  assert(!__elements.timerNotificationsDenied.hidden && !__notifications.length, "denied permission visible and respected");
  globalThis.__TIMER_SRC__ = source;
  globalThis.__RESULT__ = "ok";
})();
"####;
