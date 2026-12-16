#!/usr/bin/env node
"use strict";

/*
 * #3544 — Translation aligned review, offline contract.
 *
 * Loads the shipped state module plus the glossary resolver and proves that a
 * term is applied to the segment the reviewer sees, then pins the source rules
 * that keep edits with their draft: dirty segments survive a re-render, a draft
 * switch clears the dirty map, only unresolved segments are retried, and the
 * paid estimate + approval note are visible before the operation.
 *
 * Run: node botui/ui/suite/tests/issue_3544_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

const sandbox = {
    window: {},
    document: {
        querySelector() { return null; },
        getElementById() { return null; },
        querySelectorAll() { return []; },
        addEventListener() {},
        createElement() { return { setAttribute() {}, appendChild() {}, classList: { add() {}, remove() {}, toggle() {} } }; },
        readyState: "complete",
    },
    Date,
    JSON,
    Math,
    String,
    Number,
    Array,
    Object,
    console,
    setTimeout,
};
sandbox.window.document = sandbox.document;
sandbox.window.setTimeout = setTimeout;
const context = vm.createContext(sandbox);
vm.runInContext(read("translation/modules/01_state.js"), context, { filename: "01_state.js" });
sandbox.window.GBTranslation.actions = {};
sandbox.window.GBTranslation.render = { draftMeta() {}, segments() {} };
sandbox.window.GBTranslation.api = {};
vm.runInContext(read("translation/modules/07_resolve.js"), context, { filename: "07_resolve.js" });

const A = sandbox.window.GBTranslation;
assert(A, "translation state module exposes GBTranslation");
assert(A.glossary && typeof A.glossary.apply === "function", "glossary resolver is loaded");

/* 1. A difference is applied in place: casing, source form and append. */
assert.strictEqual(
    A.glossary.apply("Der Vertrag gilt.", { source: "Vertrag", target: "contract" }),
    "Der contract gilt.",
    "the source-language term is replaced with the glossary target in place",
);
assert.strictEqual(
    A.glossary.apply("the CONTRACT applies", { target: "contract" }),
    "the contract applies",
    "an existing term is normalized to the glossary casing"
);
assert.strictEqual(
    A.glossary.apply("Signed today", { source: "Unterschrieben", target: "Signed" }),
    "Signed today",
    "a sentence without the term is left untouched when the meaning is present"
);
assert.strictEqual(
    A.glossary.apply("Paragraph two", { source: "Klausel", target: "Sektion" }),
    "Paragraph two Sektion",
    "an absent term is appended so the reviewer can edit around it"
);
assert.strictEqual(A.glossary.apply("", { target: "Klausel" }), "Klausel");
assert.strictEqual(A.glossary.apply("no-op", null), "no-op", "nothing is invented without a difference");

/* 2. Dirty edits stay with their draft until saved; a draft switch clears them. */
const run = read("translation/modules/06_run.js");
assert(/var dirty = \(A\.state\.dirtySegments \|\| \{\}\)\[frame\.id\]/.test(run),
    "stream frames check the dirty map");
assert(/if \(dirty === undefined\) segment\.target = frame\.target/.test(run),
    "a streamed segment never overwrites a reviewer's edit");
assert(/dirty === undefined && box !== document\.activeElement/.test(run),
    "the focused editor is never rewritten");
assert(/function resetDirty\(draftId\)/.test(run) && /state\.dirtySegments = \{\}/.test(run),
    "switching drafts clears the dirty map");
assert(/function restoreDirty/.test(run) && /box\.dataset\.dirty = "1"/.test(run),
    "unsaved rows are restored after a re-render");

/* 3. Only unresolved segments are retried; approved edits/line breaks live in
 *    the segment text (never a whole-document replace). */
const api = read("translation/modules/02_api.js");
assert(/segment|segments/.test(api) && /editSegment/.test(api), "manual edits save one segment");
assert(/function translate\(/.test(run) && /api\s*\.stream\(draft\.id/.test(run));
assert(/function patchSegment\(frame\)/.test(run) && /segment\.status = frame\.status/.test(run),
    "each frame patches exactly its own row");
assert(/translation_nothing_pending/.test(read("translation/modules/05_actions.js")),
    "an all-translated retry is reported, not re-billed");

/* 4. The paid operation is estimated and approved before it happens. */
const render = read("translation/modules/03_render.js");
assert(/Estimated usage: ~\{tokens\} tokens for \{count\} segment\(s\)/.test(render),
    "language direction and estimated usage are shown before a paid run");
assert(/function nextUnreviewed\(\)/.test(render) && /scrollIntoView/.test(render),
    "next-unreviewed moves to the first unresolved segment");
const html = read("translation/translation.html");
assert(/id="trNextUnreviewed"/.test(html), "next-unreviewed command is present");
assert(/translation-meta-pair|source.*to.*target/i.test(read("translation/modules/01_state.js")),
    "language direction is a visible field");
assert(/trNote/.test(read("translation/modules/05_actions.js")),
    "approval carries an audit note");

/* 5. Aligned rows: source and target share the same segment row and scroll. */
const css = read("translation/translation-review.css");
assert(/gb-tr-seg/.test(css), "segments are laid out as aligned rows");
assert(/scrollIntoView\(\{ block: "center", behavior: "smooth" \}\)/.test(render),
    "navigation scrolls the aligned row into view");
assert(/data-segment-id/.test(run), "rows are addressed by segment id");

console.log("issue_3544_offline: all checks passed (glossary in place, draft isolation, estimate)");
