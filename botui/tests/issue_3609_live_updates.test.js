"use strict";

/*
 * #3609 — pause noisy updates without losing the selected item or the latest
 * status.
 *
 * These checks drive the shipped `live-updates.js` with a controlled stream:
 * a burst while paused coalesces into one pending count and one resume apply,
 * the focused row/action and the visible anchor are restored when the list is
 * re-rendered, and announcements are batched, deduplicated and assertive only
 * for critical service states.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/live-updates.js");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

const document = createDocument();
document.readyState = "loading";
let timers = [];
let timerId = 0;
const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Number,
};
sandbox.window = sandbox;
sandbox.setTimeout = (fn) => { timerId += 1; timers.push({ id: timerId, fn }); return timerId; };
sandbox.clearTimeout = (id) => { timers = timers.filter((timer) => timer.id !== id); };
sandbox.gbT = (key, fallback, params) => {
  let text = fallback || key;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
      text = text.split("{$" + name + "}").join(String(params[name]));
    });
  }
  return text;
};
sandbox.matchMedia = () => ({ matches: false });
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "live-updates.js" });

const live = sandbox.GBLiveUpdates;
check(!!live && typeof live.create === "function", "module exposes GBLiveUpdates.create");
const flushTimers = () => { while (timers.length) timers.shift().fn(); };

// A controlled live view: root, list, pause button and pending indicator.
const root = document.createElement("div");
const list = document.createElement("ul");
const pause = document.createElement("button");
pause.setAttribute("aria-pressed", "false");
const pending = document.createElement("span");
document.body.appendChild(root);
document.body.appendChild(list);
document.body.appendChild(pause);
document.body.appendChild(pending);

const applied = [];
const resumed = [];
const paused = [];
const view = live.create({
  root,
  list,
  pause,
  pending,
  onApply: (payload) => applied.push(payload),
  onResume: (count) => resumed.push(count),
  onPause: () => paused.push(true),
});

check(root.getAttribute("data-live-paused") === "false", "the view starts live");
check(pause.getAttribute("aria-pressed") === "false", "the pause control starts unpressed");
check(pending.hidden === true, "no pending indicator before anything arrives");

check(view.offer("first") === true && applied.join(",") === "first", "a live payload is applied immediately");

view.setPaused(true);
check(view.isPaused() === true, "the view can be paused");
check(root.getAttribute("data-live-paused") === "true", "paused state is reflected on the root");
check(pause.getAttribute("aria-pressed") === "true", "the control exposes pressed state");
check(pause.textContent === "Resume updates", "the control names the resume action");
check(paused.length === 1, "pausing is reported once");

// The stream keeps running while the view is paused: three payloads arrive,
// none is applied, and the user sees one coalesced pending count.
check(view.offer("second") === false, "paused offers are accepted, not lost");
view.offer("third");
view.offer("fourth");
check(applied.join(",") === "first", "nothing is applied while paused");
check(pending.hidden === false, "the pending indicator appears");
check(pending.textContent === "3 updates pending", "pending updates are coalesced into one count");

view.setPaused(false);
check(applied.join(",") === "first,fourth", "resume applies only the latest coalesced payload");
check(pending.hidden === true, "the pending indicator clears after resume");
check(pause.textContent === "Pause updates", "the control names the pause action again");
check(resumed.length === 1 && resumed[0] === 3, "resume reports how many updates were collected");
flushTimers();

// A non-coalescing view applies every queued item in order on resume.
const ordered = [];
const view2 = live.create({ onApply: (payload) => ordered.push(payload), coalesce: false });
view2.setPaused(true);
view2.offer(1);
view2.offer(2);
view2.setPaused(false);
check(ordered.join(",") === "1,2", "non-coalescing resume drains the queue in order");
flushTimers();

// Focus and the visible anchor survive a reorder/insertion.
function row(key, top, bottom) {
  const item = document.createElement("li");
  item.setAttribute("data-live-key", key);
  item._rect = { top, bottom, height: bottom - top, width: 100, left: 0, right: 100 };
  return item;
}
const list2 = document.createElement("ul");
list2._rect = { top: 0, bottom: 200, height: 200, width: 100, left: 0, right: 100 };
const rowA = row("a", -50, -10);
const rowB = row("b", 10, 50);
const actionB = document.createElement("button");
actionB.setAttribute("data-live-action", "open");
rowB.appendChild(actionB);
list2.appendChild(rowA);
list2.appendChild(rowB);
document.body.appendChild(list2);
list2.scrollTop = 5;

document.activeElement = actionB;
let focusedAfter = null;
live.withList(list2, function () {
  const rowN = row("n", -40, 0);
  const newA = row("a", -50, -10);
  const newB = row("b", 80, 120);
  const newAction = document.createElement("button");
  newAction.setAttribute("data-live-action", "open");
  newB.appendChild(newAction);
  list2.innerHTML = "";
  list2.appendChild(rowN);
  list2.appendChild(newA);
  list2.appendChild(newB);
  focusedAfter = newAction;
});
check(document.activeElement === focusedAfter, "focus returns to the same row action after a reorder",
  document.activeElement && document.activeElement.getAttribute("data-live-action"));
check(document.activeElement.closest("[data-live-key]").getAttribute("data-live-key") === "b",
  "the focused row is still the selected item");
check(list2.scrollTop === 75, "the visible anchor keeps its offset after rows are inserted, got " + list2.scrollTop);

// Announcements: low priority updates batch and deduplicate.
const announcer = () => document.getElementById("gb-live-announcer");
live.announce("queued one");
flushTimers();
check(announcer() && announcer().textContent === "queued one", "a low-priority update is announced once");
live.announce("queued one");
flushTimers();
check(announcer().textContent === "queued one", "an identical update inside the dedupe window is not repeated");

live.announce("alpha");
live.announce("beta");
live.announce("gamma");
flushTimers();
check(announcer().textContent === "alpha · beta · +1 more", "a burst is batched into one announcement",
  announcer().textContent);

// A critical service state clears the queued batch and is assertive.
live.announce("queued low");
live.announce("Database unavailable — critical", "critical");
flushTimers();
check(announcer().textContent === "Database unavailable — critical", "a critical state wins over queued chatter");
check(announcer().getAttribute("aria-live") === "assertive", "critical service states are assertive");
live.announce("back to normal");
flushTimers();
check(announcer().getAttribute("aria-live") === "polite", "ordinary updates return to polite announcements");

// Reduced motion is exposed to the surfaces without blocking updates.
sandbox.matchMedia = (query) => ({ matches: query.indexOf("prefers-reduced-motion: reduce") !== -1 });
check(live.prefersReducedMotion() === true, "reduced-motion preference is reported");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
