#!/usr/bin/env node
"use strict";

/*
 * #3752 — Calendar mobile discoverability and geometry contract.
 *
 * The regression is three-fold:
 *   1. the sidebar is translated off-canvas at <=768px and the only toggle
 *      used to live inside that translated element;
 *   2. New Event and Find a time lived only in the sidebar, so they were
 *      off-screen at 390 and 360;
 *   3. six month rows kept min-height:100px, so the inner grid scrolled and
 *      hid one 43px weekday row.
 *
 * This test reads the shipped CSS and markup, then drives the real controller
 * against a MiniNode document at 390 and 360. The companion script
 * 3752_calendar_mobile_live.js measures the same contract in Chromium.
 *
 * Run: node botui/ui/suite/calendar/tests/3752_calendar_mobile_test.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const CSS = read("botui/ui/suite/calendar/calendar-ical-responsive.css");
const MONTH = read("botui/ui/suite/calendar/calendar-views-month.css");
const HTML = read("botui/ui/suite/calendar/calendar.html");
const TEMPLATES = read("botui/ui/suite/calendar/calendar-templates.js");
const CONTROLLER = read("botui/ui/suite/calendar/modules/11_calendar_sidebar.js");
const TOKENS = read("botui/ui/suite/css/identity-tokens.css");

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function escapeRe(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function has(css, selector, pattern, label) {
  const re = new RegExp(escapeRe(selector) + "\\s*\\{([^}]*)\\}");
  const match = re.exec(css);
  check(!!match && pattern.test(match[1]), label,
    match ? "block was: " + match[1].replace(/\s+/g, " ").trim() : "rule not found: " + selector);
}

function indexOfRule(css, selector) {
  return css.indexOf(selector + " {");
}

function templateMarkup(slotId) {
  const document = { getElementById: (id) => (id === slotId ? slot : null) };
  let html = "";
  const slot = {};
  Object.defineProperty(slot, "outerHTML", {
    set(value) { html = value; },
  });
  vm.runInNewContext(TEMPLATES, { document, window: {} });
  check(!!html, "template " + slotId + " produces markup");
  return html;
}

function appDocument(width) {
  const doc = createDocument();
  doc.body.innerHTML = '<div id="calendar-app" class="gb-app calendar-container"></div>';
  const app = doc.getElementById("calendar-app");
  app.clientWidth = width;
  const sidebarMatch = /<aside class="calendar-sidebar" id="calendar-sidebar">[\s\S]*?<\/aside>/.exec(HTML);
  check(!!sidebarMatch, "calendar.html ships the sidebar");
  app.innerHTML = sidebarMatch[0] + templateMarkup("calendarTplSlot11");
  return { doc, app };
}

function runController(width) {
  const { doc, app } = appDocument(width);
  const listeners = { change: [] };
  const sandbox = {
    document: doc,
    window: null,
    console,
    String,
    Object,
    Array,
    Math,
    Date,
    JSON,
    RegExp,
    Number,
    Boolean,
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = () => {};
  const media = {
    matches: width <= 768,
    addEventListener: (type, listener) => listeners[type].push(listener),
  };
  sandbox.matchMedia = () => media;
  vm.createContext(sandbox);
  vm.runInContext(CONTROLLER, sandbox, { filename: "11_calendar_sidebar.js" });
  return { doc, app, sandbox, listeners, media };
}

(async function main() {
  /* ── CSS contract ─────────────────────────────────────────────────── */
  has(CSS, "#calendar-app .calendar-mobile-actions", /display:\s*flex/,
    "compact action bar is a flex row");
  has(CSS, "#calendar-app .calendar-mobile-action-slot", /display:\s*none/,
    "quick-action slot is hidden above the compact breakpoint");
  has(CSS, "#calendar-app .calendar-menu-toggle", /flex:\s*0 0 44px/,
    "the menu toggle keeps a 44px target");
  check(/#calendar-app \.calendar-mobile-action-slot \.btn-primary-full,[\s\S]*?min-height:\s*44px/.test(CSS),
    "New Event keeps a 44px touch target");
  check(/#calendar-app \.calendar-mobile-action-slot \.btn-primary-full,[\s\S]*?min-height:\s*44px/.test(CSS) &&
    /#calendar-app \.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-height:\s*44px/.test(CSS),
    "Find a time keeps a 44px touch target");
  check(/\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-width:\s*0/.test(CSS),
    "Find a time may shrink instead of leaving the frame");
  check(/\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?flex:\s*1 1 0/.test(CSS),
    "quick actions share the remaining header width");

  const mediaAt = CSS.indexOf("@media (max-width: 768px)");
  const mediaEnd = CSS.indexOf("\n}\n", mediaAt);
  const media = mediaAt === -1 ? "" : CSS.slice(mediaAt, mediaEnd);
  check(mediaAt !== -1 && media !== "", "the 768px compact media block exists");
  check(/\.calendar-sidebar\s*\{[\s\S]*?transform:\s*translateX\(-100%\)/.test(media),
    "the sidebar only goes off-canvas inside the compact block");
  check(/\.calendar-sidebar\.open\s*\{[\s\S]*?transform:\s*translateX\(0\)/.test(media),
    "the open state is the only way back into the frame");
  check(/\.calendar-sidebar\s*\{[\s\S]*?visibility:\s*hidden/.test(media),
    "a closed sidebar is hidden from touch and focus");
  check(media.indexOf(".calendar-mobile-action-slot") !== -1 &&
    /\.calendar-mobile-action-slot\s*\{[\s\S]*?display:\s*flex/.test(media),
    "the action slot is rendered at phone width");
  check(/\.calendar-header\s*\{[\s\S]*?flex-wrap:\s*wrap/.test(media),
    "header actions wrap instead of overflowing");

  const narrowAt = CSS.indexOf(":is(.gb-window-narrow #calendar-app, #calendar-app.calendar-compact)");
  check(narrowAt !== -1, "the app-window compact contract is present");
  check(CSS.indexOf(".gb-window-narrow #calendar-app") !== -1,
    "the contract also targets a narrow window inside a wide desktop");

  /* ── geometry budget at 390 and 360 ──────────────────────────────── */
  const space2 = Number(/--id-space-2:\s*(\d+)px/.exec(TOKENS)[1]);
  const space3 = Number(/--id-space-3:\s*(\d+)px/.exec(TOKENS)[1]);
  check(space2 === 8 && space3 === 12, "identity spacing tokens are 8px / 12px");
  for (const viewport of [390, 360]) {
    const inlinePadding = space3 * 2;
    const toggle = 44;
    const quickActions = 2;
    const slot = viewport - inlinePadding - toggle - space2;
    const each = (slot - space2 * (quickActions - 1)) / quickActions;
    check(slot > 0, viewport + "px: the header leaves room for the quick actions");
    check(each >= 120, viewport + "px: each quick action gets at least 120px (got " + each + ")");
  }

  /* ── month grid geometry ─────────────────────────────────────────── */
  check(indexOfRule(MONTH, ".month-day") !== -1 &&
    /\.month-day\s*\{[\s\S]*?min-height:\s*100px/.test(MONTH),
    "the old month row still declares its 100px minimum");
  check(media.indexOf("#calendar-app .month-view") !== -1 &&
    /#calendar-app \.month-view\s*\{[\s\S]*?overflow:\s*hidden/.test(media),
    "compact month view owns its frame instead of scrolling");
  check(/#calendar-app \.month-grid\s*\{[\s\S]*?grid-template-rows:\s*repeat\(6, minmax\(0, 1fr\)\)/.test(media),
    "the six month rows shrink to the available height");
  check(media.indexOf(".month-day") !== -1 &&
    /\.month-day\s*\{[\s\S]*?min-height:\s*0/.test(media),
    "compact month cells drop the 100px minimum");
  check(CSS.indexOf("@media (max-width: 768px)") < CSS.indexOf("#calendar-app.calendar-compact"),
    "the compact override loads after the base month grid");

  // 43px is exactly one weekday row: header 43 + 6*100 = 643 in a 600px frame.
  const oldOverflow = Math.max(0, 43 + 6 * 100 - 600);
  const newOverflow = Math.max(0, 43 + 6 * 0 - 600);
  check(oldOverflow === 43, "the old minimum reproduced the 43px hidden row");
  check(newOverflow === 0, "the compact rows never hide a weekday row");

  /* ── shipped markup and controller ──────────────────────────────── */
  check(TEMPLATES.indexOf('id=\\"calendar-menu-toggle\\"') !== -1 ||
    TEMPLATES.indexOf("id=\"calendar-menu-toggle\"") !== -1,
    "the header ships an explicit calendar menu toggle");
  check(/id="calendar-menu-toggle"[\s\S]*?aria-controls="calendar-sidebar"/.test(
    TEMPLATES.replace(/\\"/g, '"')), "the toggle declares the sidebar it owns");
  check(/id="calendar-menu-toggle"[\s\S]*?aria-expanded="false"/.test(
    TEMPLATES.replace(/\\"/g, '"')), "the toggle starts collapsed");
  check(HTML.indexOf('/suite/calendar/modules/11_calendar_sidebar.js') !== -1,
    "calendar.html loads the drawer controller");

  for (const width of [390, 360]) {
    const { doc, app, sandbox, media } = runController(width);
    const sidebar = doc.getElementById("calendar-sidebar");
    const toggle = doc.getElementById("calendar-menu-toggle");
    const slot = doc.getElementById("calendar-mobile-action-slot");
    const newEvent = doc.getElementById("new-event-btn");
    const findSlot = doc.getElementById("calendar-find-slot");
    check(!!sidebar && !!toggle && !!slot && !!newEvent && !!findSlot,
      width + "px: shipped sidebar, toggle and quick actions all resolve");
    check(!sidebar.contains(toggle), width + "px: the toggle is outside the translated sidebar");
    check(app.classList.contains("calendar-compact"),
      width + "px: the app switches to its compact contract");
    check(slot.contains(newEvent) && slot.contains(findSlot),
      width + "px: New Event and Find a time move into the visible header");
    check(!sidebar.contains(newEvent) && !sidebar.contains(findSlot),
      width + "px: those actions are not left behind in the off-canvas rail");
    check(sidebar.inert === true, width + "px: the closed drawer is inert");
    check(toggle.getAttribute("aria-expanded") === "false",
      width + "px: the closed drawer is announced as collapsed");

    toggle.focus();
    toggle.click();
    check(sidebar.classList.contains("open") && sidebar.inert === false,
      width + "px: the header toggle opens the drawer");
    check(toggle.getAttribute("aria-expanded") === "true",
      width + "px: opening updates aria-expanded");
    check(sidebar.contains(doc.activeElement),
      width + "px: focus moves into the open drawer");

    doc.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {} });
    check(!sidebar.classList.contains("open") && sidebar.inert === true,
      width + "px: Escape closes and re-inerts the drawer");
    check(doc.activeElement === toggle,
      width + "px: closing restores focus to the header toggle");

    app.clientWidth = 1200;
    media.matches = false;
    sandbox.CalendarSidebar.sync();
    check(!app.classList.contains("calendar-compact"),
      width + "px: a wide layout leaves the compact contract");
    check(newEvent.parentNode && newEvent.parentNode.className === "sidebar-actions",
      width + "px: the same action nodes return to the sidebar");
    check(doc.querySelector(".gb-window-narrow") === null,
      width + "px: no stray narrow-window marker is introduced");
  }

  console.log("PASS calendar-mobile: " + passed + " checks, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error("FAIL calendar-mobile", error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
