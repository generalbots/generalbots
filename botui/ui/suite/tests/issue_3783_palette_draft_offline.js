#!/usr/bin/env node
"use strict";

/*
 * #3783 — the Office palette must never overwrite an unsent Chat draft.
 *
 * The shipped palette modules run in a Node vm (no server, no browser, no
 * cargo). A selected action with a non-empty composer opens a separate
 * preview: the draft, its selection and its focus stay intact until the user
 * chooses. Keep writing emits no input event; Insert at cursor keeps the
 * selected text; only Replace draft replaces the whole draft. An empty
 * composer keeps the normal one-shot handoff.
 *
 * Run: node botui/ui/suite/tests/issue_3783_palette_draft_offline.js
 */

const h = require("./webtest-office-search/00_harness");
const fx = require("./webtest-office-search/02_sandbox");

const ACTION_TEXT = "Execute POST /api/sheet/recalculate and summarize the result.";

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

function preview(fixture) {
  return fixture.doc.getElementById("gb-palette-draft");
}

function runAction(fixture, query) {
  fixture.ctrlK();
  fixture.typeQuery(query);
  const input = fixture.overlay().querySelector("#gb-palette-input");
  input.dispatchEvent(fixture.event({ type: "keydown", key: "Enter", target: input }));
}

function clickAction(fixture, dialog, action) {
  const button = dialog.querySelector('[data-draft-action="' + action + '"]');
  check(!!button, "the " + action + " button renders");
  if (button) button.dispatchEvent(fixture.event({ type: "click", target: button }));
  return button;
}

function countInputs(fixture) {
  let count = 0;
  fixture.chatInput.addEventListener("input", function () { count += 1; });
  return function () { return count; };
}

function setDraft(fixture, value, start, end) {
  // The shared fixture builds the composer before the document exists; give it
  // the owner document so focus() updates activeElement like the real input.
  fixture.chatInput._ownerDoc = fixture.doc;
  fixture.chatInput.value = value;
  fixture.chatInput.selectionStart = start;
  fixture.chatInput.selectionEnd = end;
  fixture.chatInput.focus();
}

(function main() {
  // 1. Existing draft: the action only opens the preview, and Keep writing is
  //    the default path that leaves text, selection and focus exactly as they
  //    were.
  {
    const f = fx.create();
    const original = "keep draft\nsegunda linha";
    setDraft(f, original, 5, 10);
    const inputs = countInputs(f);
    runAction(f, "Recalculate");

    const dialog = preview(f);
    check(!!dialog, "existing draft opens the prompt preview");
    check(f.chatInput.value === original, "the draft is untouched before a decision",
      { value: f.chatInput.value });
    check(inputs() === 0, "no input event is emitted before a decision", { events: inputs() });
    check(f.doc.activeElement !== f.chatInput, "focus moves to the preview, not the draft");
    if (dialog) {
      check(!!dialog.querySelector(".gb-palette-draft-preview"),
        "the proposed prompt is shown separately");
      check(dialog.innerHTML.indexOf(ACTION_TEXT) >= 0, "the preview names the exact prompt");
      check(!!dialog.querySelector('[data-draft-action="keep"]'),
        "Keep writing is offered");
    }

    if (dialog) clickAction(f, dialog, "keep");
    check(f.chatInput.value === original, "Keep writing preserves the draft",
      { value: f.chatInput.value });
    check(inputs() === 0, "Keep writing emits no input event", { events: inputs() });
    check(f.doc.activeElement === f.chatInput, "Keep writing returns focus to the composer");
    check(f.chatInput.selectionRange && f.chatInput.selectionRange.start === 5 &&
      f.chatInput.selectionRange.end === 10, "Keep writing restores the selection",
      f.chatInput.selectionRange);
    check(!preview(f), "Keep writing closes the preview");
    check(f.chatInput.value.indexOf("Execute POST") < 0,
      "Keep writing never stages the prompt over the draft");
  }

  // 2. Insert at cursor is explicit, emits one bubbling input event, and keeps
  //    the text that was selected at the time of the choice.
  {
    const f = fx.create();
    const original = "alpha beta";
    setDraft(f, original, 6, 10);
    const inputs = countInputs(f);
    runAction(f, "Recalculate");
    const dialog = preview(f);
    check(!!dialog, "preview opens before an explicit insert");
    if (dialog) clickAction(f, dialog, "insert");

    check(f.chatInput.value !== original, "Insert at cursor stages the approved prompt");
    check(f.chatInput.value.indexOf(ACTION_TEXT) >= 0, "the inserted prompt is the selected command",
      { value: f.chatInput.value });
    check(f.chatInput.value.indexOf("alpha ") === 0, "the text before the cursor is preserved");
    check(f.chatInput.value.slice(-4) === "beta", "the selected text is preserved on insert",
      { value: f.chatInput.value });
    check(inputs() === 1, "Insert at cursor emits exactly one input event", { events: inputs() });
    check(!preview(f), "Insert at cursor closes the preview");
    check(f.doc.activeElement === f.chatInput, "Insert at cursor focuses the composer");
    check(f.chatInput.selectionRange && f.chatInput.selectionRange.start === 6 + ACTION_TEXT.length,
      "the caret follows the inserted prompt", f.chatInput.selectionRange);
  }

  // 3. Replace draft is the only path that replaces the whole draft, and it
  //    also needs an explicit choice.
  {
    const f = fx.create();
    setDraft(f, "keep draft", 0, 10);
    const inputs = countInputs(f);
    runAction(f, "Recalculate");
    const dialog = preview(f);
    check(!!dialog, "preview opens before an explicit replace");
    if (dialog) clickAction(f, dialog, "replace");

    check(f.chatInput.value === ACTION_TEXT, "Replace draft replaces only when chosen",
      { value: f.chatInput.value });
    check(inputs() === 1, "Replace draft emits exactly one input event", { events: inputs() });
    check(!preview(f), "Replace draft closes the preview");
  }

  // 4. A blank composer keeps the normal one-shot handoff: no preview and one
  //    input event with the prompt as the new draft.
  {
    const f = fx.create();
    setDraft(f, "", 0, 0);
    const inputs = countInputs(f);
    runAction(f, "Recalculate");

    check(!preview(f), "an empty composer needs no preview");
    check(f.chatInput.value === ACTION_TEXT, "an empty composer receives the prompt",
      { value: f.chatInput.value });
    check(inputs() === 1, "normal handoff emits exactly one input event", { events: inputs() });
    check(f.doc.activeElement === f.chatInput, "normal handoff focuses the composer");
  }

  // 5. The composer is re-checked before an asynchronous choice: editing the
  //    draft while the preview is open prevents a stale insert.
  {
    const f = fx.create();
    setDraft(f, "draft one", 0, 9);
    const inputs = countInputs(f);
    runAction(f, "Recalculate");
    const dialog = preview(f);
    check(!!dialog, "preview opens for the stale-choice check");
    f.chatInput.value = "draft two";
    if (dialog) clickAction(f, dialog, "insert");

    check(f.chatInput.value === "draft two", "a changed composer is never overwritten",
      { value: f.chatInput.value });
    check(inputs() === 0, "a stale choice emits no input event", { events: inputs() });
    check(!!preview(f), "a stale choice leaves the preview visible");
    const hint = preview(f) && preview(f).querySelector("#gb-palette-draft-hint");
    check(!!hint && hint.textContent.indexOf("changed") >= 0,
      "the preview explains that the draft changed",
      hint ? hint.textContent : null);
  }

  console.log(`issue_3783_palette_draft_offline: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})();
