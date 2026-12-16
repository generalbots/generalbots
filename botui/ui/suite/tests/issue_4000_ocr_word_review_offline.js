#!/usr/bin/env node
"use strict";

// #4000 — offline regression for word-level OCR review and its correction trail.
// Drives the shipped evidence renderer and the new word-review module through a
// tiny DOM; no server, browser or network is used.

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");

function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }

class FakeElement {
    constructor(tag) {
        this.tagName = String(tag || "div").toUpperCase();
        this.attributes = {};
        this.style = {};
        this.hidden = false;
        this.value = "";
        this.parentNode = null;
    }
    setAttribute(name, value) { this.attributes[name] = String(value); }
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name); }
    addEventListener() {}
    querySelector() { return null; }
    querySelectorAll() { return []; }
    closest() { return null; }
    focus() {}
}

function boot() {
    const elements = {
        visionSourceFocus: new FakeElement("div"),
        visionRecognizedText: new FakeElement("textarea")
    };
    const listeners = {};
    const document = {
        createElement(tag) { return new FakeElement(tag); },
        getElementById(id) { return elements[id] || null; },
        addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); }
    };
    const sandbox = { console, document, setTimeout() { return 1; }, clearTimeout() {} };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(src("vision/modules/21_vision_evidence.js"), sandbox, { filename: "21_vision_evidence.js" });
    vm.runInContext(src("vision/modules/23_vision_word_review.js"), sandbox, { filename: "23_vision_word_review.js" });
    vm.runInContext(src("vision/modules/23b_vision_word_review_view.js"), sandbox, { filename: "23b_vision_word_review_view.js" });
    assert(sandbox.GBVisionEvidence, "the evidence module must load");
    assert(sandbox.GBVisionWordReview, "the word-review module must load");
    assert(sandbox.GBVisionEvidence.renderAnalysis.__gbWordReview, "renderAnalysis is decorated");
    return { sandbox, review: sandbox.GBVisionWordReview, elements, listeners };
}

const WORDS = [
    { id: "p1-w0", text: "Invoice", confidence: 0.99, box: { left: 10, top: 10, width: 80, height: 20 } },
    { id: "p1-w1", text: "AB1O", confidence: 0.42, box: { left: 100, top: 10, width: 60, height: 20 } },
    { id: "p1-w2", text: "due", confidence: 0.98, box: { left: 170, top: 10, width: 40, height: 20 } },
    { id: "p1-w3", text: "AB1O", confidence: 0.97, box: { left: 220, top: 10, width: 60, height: 20 } },
    { id: "p1-w4", text: "2026", confidence: 0.0, box: { left: 290, top: 10, width: 50, height: 20 } },
    { id: "p1-w5", text: "??", confidence: null, box: null }
];
const TEXT = "Invoice AB1O due AB1O 2026 ??";
const DIGEST = "a".repeat(64);

function record(id) {
    return {
        id,
        kind: "ocr",
        status: "completed",
        text: TEXT,
        evidence: { sha256: DIGEST, width: 600, height: 800, ocr_text: TEXT, ocr_words: WORDS },
        created_at: "2026-12-15T10:00:00Z"
    };
}

function testQueue(review) {
    const data = record("run-1");
    const words = review.normalizeWords(data);
    assert.strictEqual(words.length, 6, "all six engine words are carried");
    assert.strictEqual(words.filter((word) => word.text === "AB1O").length, 2,
        "two identical AB1O words stay separate");
    assert.notStrictEqual(words[1].id, words[3].id, "identical text gets distinct ids");
    assert.strictEqual(words[1].confidence, 0.42, "the uncertain word keeps its score");
    assert.strictEqual(words[4].confidence, 0, "a genuine zero score stays zero");
    assert.strictEqual(words[5].confidence, null, "a missing score stays null");
    assert.strictEqual(words[5].box, null, "a missing box stays null");
    assert.strictEqual(words[1].box.x, 100 / 600, "source pixels are normalised once");

    const state = review.stateFor(data);
    assert.strictEqual(review.pendingWords(words, state).length, 2,
        "uncertain AB1O and the genuine zero are queued");
    assert.strictEqual(review.pendingWords(words, state)
        .filter((word) => word.text === "AB1O").length, 1, "AB1O appears exactly once in the queue");
    assert.strictEqual(review.unscoredWords(words, state).length, 1,
        "the unscored word is listed for manual review");

    state.threshold = 0.4;
    assert.strictEqual(review.pendingWords(words, state).length, 1,
        "raising above AB1O's score removes it from the queue");
    state.threshold = 0.6;

    const serverShaped = {
        id: "run-3",
        status: "completed",
        text: "Total 9.00",
        words: [
            { id: "p1-w0", text: "Total", bbox: { x: 0.1, y: 0.2, width: 0.2, height: 0.05 }, confidence: 0.95, page: 1 },
            { id: "p1-w1", text: "9.00", bbox: { x: 0.4, y: 0.2, width: 0.1, height: 0.05 }, confidence: 0.3, page: 1 }
        ]
    };
    const fromService = review.normalizeWords(serverShaped);
    assert.strictEqual(fromService[1].box.y, 0.2, "an already-normalised service bbox is kept");
    assert.strictEqual(review.pendingWords(fromService, review.stateFor(serverShaped)).length, 1,
        "the service `words` field feeds the queue too");
    const noScores = {
        id: "run-4",
        text: "Legacy AB1O",
        words: [
            { id: "p1-w0", text: "Legacy", bbox: null, confidence: null, page: 1 },
            { id: "p1-w1", text: "AB1O", bbox: null, confidence: null, page: 1 }
        ]
    };
    review.stateFor(noScores);
    const unscoredHtml = review.render(noScores);
    assert(unscoredHtml.indexOf("These words have no engine score") !== -1,
        "a run with no scores offers manual review instead of a confidence queue");
    return data;
}

function testCorrection(review) {
    const data = record("run-1");
    const state = review.stateFor(data);
    let words = review.normalizeWords(data);
    assert.strictEqual(review.pendingWords(words, state).length, 2, "fresh run starts with two");

    const entry = review.correctWord(state, words, "p1-w1", "AB10");
    assert(entry, "the correction is recorded");
    assert.strictEqual(entry.original, "AB1O", "the engine text is preserved");
    assert.strictEqual(entry.current, "AB10", "the reviewer text is stored separately");
    assert.strictEqual(entry.digest, DIGEST, "the trail is bound to the source digest");
    assert.strictEqual(entry.runId, "run-1", "the trail is bound to the run");
    assert.strictEqual(review.pendingWords(words, state).length, 1, "the queue advances");
    assert(review.reviewedText(data, state).indexOf("Invoice AB10 due AB1O 2026") === 0,
        "only the corrected occurrence changes");
    assert.strictEqual(review.displayOf(words[1], state), "AB10", "current text is the correction");
    assert.strictEqual(words[1].text, "AB1O", "the normalized engine word is untouched");

    const rendered = review.render(data);
    assert(rendered.indexOf("data-vision-word-review") !== -1, "the review section renders");
    assert(rendered.indexOf("AB10") !== -1, "the correction appears in the trail");
    assert(rendered.indexOf("Original text") !== -1, "the original is shown next to the current text");
    assert(rendered.indexOf("Correction trail") !== -1, "the trail is visible");
    assert(rendered.indexOf("Source area: left") !== -1,
        "the selected word has a text equivalent of its source area");
    assert(rendered.indexOf('role="status" aria-live="polite"') !== -1, "the count is announced");
    assert(rendered.indexOf("1 to review") !== -1, "the remaining count is exact");

    review.undo(state);
    assert.strictEqual(review.displayOf(words[1], state), "AB1O", "undo restores the engine word");
    assert.strictEqual(review.pendingWords(words, state).length, 2, "undo re-queues the word");
    review.redo(state);
    assert.strictEqual(review.displayOf(words[1], state), "AB10", "redo re-applies the correction");

    const serialized = review.serialize(data, state);
    assert.strictEqual(serialized.corrections.length, 1, "one correction is exported");
    assert.strictEqual(serialized.corrections[0].original, "AB1O");
    assert.strictEqual(serialized.corrections[0].current, "AB10");
    assert(serialized.engine_text.indexOf("AB1O") !== -1, "engine text stays with the record");
    assert(serialized.reviewed_text.indexOf("AB10") !== -1, "reviewed text is exported");
    assert(!("telemetry" in serialized) && !("event" in serialized), "no telemetry payload");
    return data;
}

function testReopenAndIsolation(review) {
    const data = record("run-1");
    const state = review.stateFor(data);
    const words = review.normalizeWords(data);
    review.correctWord(state, words, "p1-w1", "AB10");
    const reopened = review.stateFor(record("run-1"));
    assert.strictEqual(reopened, state, "reopening the same run keeps the review state");
    assert.strictEqual(review.displayOf(review.normalizeWords(data)[1], reopened), "AB10",
        "the correction survives reopening");
    assert.strictEqual(review.pendingWords(review.normalizeWords(data), reopened).length, 1,
        "the remaining count survives reopening");

    const otherRun = record("run-2");
    const otherState = review.stateFor(otherRun);
    assert.notStrictEqual(otherState, state, "a different run gets its own state");
    assert.strictEqual(review.displayOf(review.normalizeWords(otherRun)[1], otherState), "AB1O",
        "corrections do not migrate across runs of the same file");
    assert.strictEqual(review.pendingWords(review.normalizeWords(otherRun), otherState).length, 2,
        "the other run starts with its own full queue");
    assert.strictEqual(review.serialize(otherRun, otherState).corrections.length, 0,
        "the other run has no inherited corrections");
}

function testUnscoredAndFocus(review, elements) {
    const data = record("run-1");
    const state = review.stateFor(data);
    state.current = "p1-w5";
    const rendered = review.render(data);
    assert(rendered.indexOf("No source area was recorded for this word.") !== -1,
        "a word without a box says so instead of drawing a fake region");
    assert(rendered.indexOf("left 0%") === -1,
        "a word without a box never draws a fake top-left region");
    assert(rendered.indexOf("Words without a score") !== -1, "unscored words are listed");
    assert(rendered.indexOf("??") !== -1, "the unscored text is shown for manual review");
    review.focusBox(data);
    assert.strictEqual(elements.visionSourceFocus.hidden, true,
        "the overlay is hidden for a word with no box");

    state.current = "p1-w1";
    review.focusBox(data);
    assert.strictEqual(elements.visionSourceFocus.hidden, false, "the uncertain word is highlighted");
    assert(elements.visionSourceFocus.style.left.endsWith("%"), "the overlay is placed in percent");
    assert(elements.visionSourceFocus.style.width.endsWith("%"), "the overlay carries a width");
}

function testRenderIntegration(sandbox) {
    const html = sandbox.GBVisionEvidence.renderAnalysis(record("run-1"), {});
    assert.strictEqual((html.match(/data-vision-word-review/g) || []).length, 1,
        "the word review is appended exactly once");
    const reviewAt = html.indexOf("data-vision-word-review");
    const rawAt = html.indexOf("vision-raw");
    if (rawAt !== -1) assert(reviewAt < rawAt, "the review sits before the raw server record");
    assert(html.indexOf("<textarea") !== -1, "the existing text review is still rendered");
    const noWords = sandbox.GBVisionEvidence.renderAnalysis({ id: "legacy", status: "completed" }, {});
    assert.strictEqual(noWords.indexOf("data-vision-word-review"), -1,
        "a run without words adds no empty section");
}

function parseCatalog(file) {
    const values = {};
    for (const line of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
        const match = /^([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
        if (match) values[match[1]] = match[2];
    }
    return values;
}

function testCatalogs() {
    const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
    const keys = Object.keys(parseCatalog(path.join(ROOT, "botlib/locales/en/ui-apps-runtime.ftl")))
        .filter((key) => key.indexOf("vision-word-review-") === 0);
    assert.strictEqual(keys.length, 22, "all 22 word-review keys are in English");
    const english = parseCatalog(path.join(ROOT, "botlib/locales/en/ui-apps-runtime.ftl"));
    for (const locale of locales) {
        const catalog = parseCatalog(path.join(ROOT, "botlib/locales", locale, "ui-apps-runtime.ftl"));
        for (const key of keys) {
            assert(catalog[key] && catalog[key].trim(), `${locale} translates ${key}`);
            assert(catalog[key].indexOf("auto-") === -1, `${locale} ${key} is not a machine key`);
        }
        const placeholders = (value) => (value.match(/\{[a-z]+\}/g) || []).sort().join(",");
        for (const key of keys) {
            assert.strictEqual(placeholders(catalog[key]), placeholders(english[key]),
                `${locale} keeps the placeholders of ${key}`);
        }
    }
    const pt = parseCatalog(path.join(ROOT, "botlib/locales/pt-BR/ui-apps-runtime.ftl"));
    assert.notStrictEqual(pt["vision-word-review-heading"], english["vision-word-review-heading"],
        "pt-BR is a real translation, not an English alias");
    assert(pt["vision-word-review-heading"].length > 10, "pt-BR long labels are supported");
}

function testStyles() {
    const css = src("vision/vision-word-review.css");
    assert(css.indexOf(".vision-word-review") !== -1, "the section is styled");
    assert(css.indexOf("flex-wrap: wrap") !== -1, "actions wrap instead of scrolling horizontally");
    assert(css.indexOf("min-block-size: 44px") !== -1, "touch targets are 44 px");
    assert(css.indexOf("@container vision-content (max-width: 550px)") !== -1,
        "a 550 px app window has its own layout");
    const body = css.replace(/\/\*[\s\S]*?\*\//g, "");
    assert(body.indexOf("--id-") !== -1 && body.indexOf("#") === -1, "only identity tokens are used");
}

function main() {
    const booted = boot();
    const data = testQueue(booted.review);
    booted.review.reset();
    testCorrection(booted.review);
    booted.review.reset();
    testReopenAndIsolation(booted.review);
    booted.review.reset();
    testUnscoredAndFocus(booted.review, booted.elements);
    booted.review.reset();
    testRenderIntegration(booted.sandbox);
    testCatalogs();
    testStyles();
    const source = src("vision/modules/23_vision_word_review.js") +
        src("vision/modules/23b_vision_word_review_view.js");
    assert(!/sendBeacon|gtag|analytics|trackEvent/.test(source), "corrections stay out of telemetry");
    assert(source.indexOf("vision-word-review-") !== -1, "copy comes from catalog keys");
    assert(data, "fixture built");
    console.log("issue_4000_ocr_word_review_offline: PASS");
}

main();
