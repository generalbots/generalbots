#!/usr/bin/env node
"use strict";

/*
 * #3782 — the command palette keeps its keyboard across a results re-render.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). The fixture loads gb-keyboard.js too, because the real desktop does:
 * the palette input is an editable layer, so its handler must opt into the
 * editor precedence or every key is dropped.
 *
 * Contract:
 *   - the search input is the same DOM node (and keeps focus) after each
 *     re-render, however many times the list renders;
 *   - keydown is delegated once on the stable overlay root;
 *   - ArrowDown moves the active option, Enter runs the selected row exactly
 *     once, Escape closes the palette — after typing and locale re-renders.
 *
 * Run: node botui/ui/suite/tests/issue_3782_palette_keyboard_offline.js
 */

const fs = require("fs");
const path = require("path");
const h = require("./webtest-office-search/00_harness");
const fx = require("./webtest-office-search/02_sandbox");

const KEYBOARD_JS = path.resolve(__dirname, "../js/gb-keyboard.js");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function loadKeyboard(fixture) {
  h.vm.runInContext(fs.readFileSync(KEYBOARD_JS, "utf8"), fixture.ctx, {
    filename: "js/gb-keyboard.js",
  });
}

function keydown(fixture, input, key) {
  input.dispatchEvent(fixture.event({ type: "keydown", key: key, target: input }));
}

function inputOf(fixture) {
  return fixture.overlay().querySelector("#gb-palette-input");
}

function activeIndex(fixture) {
  const active = fixture.overlay().querySelector(".gb-palette-item-active");
  return active ? active.getAttribute("data-index") : null;
}

(function main() {
  const fixture = fx.create();
  loadKeyboard(fixture);
  check(!!fixture.win.GBKeyboard, "the real gb-keyboard precedence module is loaded");

  fixture.ctrlK();
  const overlay = fixture.overlay();
  check(!!overlay, "Ctrl+K opens the palette");
  if (!overlay) {
    console.log(`issue_3782_palette_keyboard_offline: ${passed} passed, ${failed} failed`);
    process.exit(1);
  }

  const input = inputOf(fixture);
  check(!!input, "the palette search input renders");
  check(fixture.doc.activeElement === input, "opening focuses the search input");
  check((overlay.listeners.keydown || []).length === 1,
    "keydown is bound exactly once on the stable overlay root",
    { bound: (overlay.listeners.keydown || []).length });
  check(!(input.listeners.keydown || []).length,
    "the input does not carry its own keydown listener (delegation only)");

  // Render the result list twice by typing, then once more through the locale
  // refresh path: every re-render must leave the same focused input node.
  fixture.typeQuery("n");
  check(inputOf(fixture) === input, "first re-render keeps the same input node");
  check(fixture.doc.activeElement === input, "first re-render keeps focus in the input");

  fixture.typeQuery("new");
  check(inputOf(fixture) === input, "second re-render keeps the same input node");
  check(fixture.doc.activeElement === input, "second re-render keeps focus in the input");

  fixture.win.dispatchEvent({ type: "localeChanged" });
  check(inputOf(fixture) === input, "locale re-render keeps the same input node");
  check(fixture.doc.activeElement === input, "locale re-render keeps focus in the input");

  check((overlay.listeners.keydown || []).length === 1,
    "re-renders never add a second keydown listener to the root",
    { bound: (overlay.listeners.keydown || []).length });
  check(fixture.items().length === 2, "query 'new' keeps two action rows", fixture.items().length);
  check(activeIndex(fixture) === "0", "the first row starts active");

  // ArrowDown is dispatched on the input and must bubble to the delegated
  // root handler even though the list has re-rendered three times.
  keydown(fixture, input, "ArrowDown");
  check(activeIndex(fixture) === "1", "ArrowDown moves the active option after re-renders",
    { active: activeIndex(fixture) });
  check(input.getAttribute("aria-activedescendant") === "gb-palette-option-1",
    "the input points at the newly active option",
    { activeDescendant: input.getAttribute("aria-activedescendant") });
  check(fixture.doc.activeElement === input, "ArrowDown keeps focus in the input");

  // Enter must run the selected row exactly once and close the palette.
  check(fixture.deepLinks.length === 0, "typing and navigating never run a command");
  keydown(fixture, input, "Enter");
  check(fixture.deepLinks.length === 1, "Enter runs the selected command exactly once",
    { runs: fixture.deepLinks.length });
  check(fixture.deepLinks[0] && fixture.deepLinks[0].app === "docs",
    "the active row (New document) is the one that ran", fixture.deepLinks[0]);
  check(!fixture.overlay(), "Enter closes the palette after running the command");

  // Escape still works on a freshly reopened palette.
  if (!fixture.overlay()) fixture.ctrlK();
  const reopened = inputOf(fixture);
  check(!!reopened, "Ctrl+K reopens the palette");
  check(reopened.value === "new", "the typed query survives reopening", { value: reopened.value });
  check(fixture.doc.activeElement === reopened, "the reopened input is focused");
  keydown(fixture, reopened, "Escape");
  check(!fixture.overlay(), "Escape closes the palette after a re-render");
  check(fixture.deepLinks.length === 1, "Escape never runs the selected command",
    { runs: fixture.deepLinks.length });

  console.log(`issue_3782_palette_keyboard_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
