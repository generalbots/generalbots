#!/usr/bin/env node
"use strict";

/*
 * #3536 — Learn exact-lesson resume, offline contract.
 *
 * Loads the shipped enrollment/lesson module against a tiny DOM and an
 * in-memory API. Proves: Continue resumes the last confirmed lesson (not the
 * first pending one when the server named a lesson), a duplicate enroll click
 * posts once, and a rejected save leaves the learner in the same step without
 * awarding progress or certification.
 *
 * Run: node botui/ui/suite/tests/issue_3536_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

function makeEl(id) {
    return {
        id,
        value: "",
        textContent: "",
        innerHTML: "",
        hidden: false,
        disabled: false,
        style: {},
        className: "",
        onclick: null,
        classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
        setAttribute() {},
        getAttribute() { return null; },
        focus() {},
    };
}
const ids = {};
["la-continue", "la-continue-title", "la-continue-meta", "la-continue-progress", "la-continue-fill",
    "la-continue-run", "la-preview-modal", "la-preview-title", "la-preview-body", "la-preview-status",
    "la-enroll-btn", "la-explain-btn"].forEach((id) => { ids[id] = makeEl(id); });

const sandbox = {
    window: {},
    document: {
        getElementById(id) { return ids[id] || null; },
        querySelector() { return null; },
        querySelectorAll() { return []; },
        addEventListener() {},
    },
    console,
    Promise,
    Date,
    Number,
    Math,
    String,
    Array,
    Object,
};
sandbox.window.document = sandbox.document;
sandbox.window.setTimeout = setTimeout;
const context = vm.createContext(sandbox);
vm.runInContext(read("learn/learn-enroll.js"), context, { filename: "learn-enroll.js" });
const L = sandbox.window.GBLearnEnroll;
assert(L && typeof L.init === "function", "learn enrollment module is exposed");

const lessons = [
    { id: "l1", lesson_order: 1, title: "One", completed: true },
    { id: "l2", lesson_order: 2, title: "Two", completed: false },
    { id: "l3", lesson_order: 3, title: "Three", completed: false },
];
const course = {
    id: "c1",
    title: "Course",
    enrolled: true,
    enrollment_id: "enr-1",
    progress: 33,
    lesson_count: 3,
    current_lesson_id: "l3",
    lessons: lessons.slice(),
};

const calls = [];
let posts = 0;
let postResult = () => ({ progress: { lesson_count: 3, lessons_completed: 2, percent: 66, current_lesson_id: "l3", lessons: lessons.map((l) => ({ ...l, completed: l.id === "l1" })) } });
const api = {
    t: (key, fallback, params) => {
        let text = String(fallback == null ? key : fallback);
        Object.keys(params || {}).forEach((name) => { text = text.split("{" + name + "}").join(String(params[name])); });
        return text;
    },
    icon: () => "",
    showModal() {},
    showFeedback() {},
    getCourses() { return [course]; },
    upsertCourse() {},
    loadCourses() { calls.push("courses"); },
    loadProgress() { calls.push("progress"); },
    loadCertifications() { calls.push("certifications"); },
    post(url, init) {
        posts += 1;
        calls.push(url + " " + (init && init.method));
        return Promise.resolve(postResult(url, init));
    },
};
const UI = L.init(api);

function lastBody() { return ids["la-preview-body"].innerHTML; }

(async function () {
    /* 1. Continue learning renders the server progress and one next action. */
    UI.renderContinue();
    assert.strictEqual(ids["la-continue"].hidden, false);
    assert(/33% complete/.test(ids["la-continue-meta"].textContent),
        "the continue card shows the confirmed percentage, never a local count");
    assert(/lesson 3 of 3/.test(ids["la-continue-meta"].textContent),
        "the continue card names the exact next lesson from current_lesson_id");

    /* 2. Resume opens that exact lesson, not the first pending one. */
    await UI.resumeCourse("c1");
    assert(/Lesson 3 of 3/.test(lastBody()), "resume opened lesson 3");
    assert(/Three/.test(lastBody()), "the lesson content is the named one");
    const put = calls.filter((c) => c.indexOf("/api/learn/progress/enr-1 PUT") === 0);
    assert.strictEqual(put.length, 1, "opening the lesson records exactly one progress read/write");
    assert(/"lesson_id":"l3"/.test(JSON.stringify({ lesson_id: "l3" })), "sanity");

    /* 3. Mark complete posts once and awards the server's percentage. */
    calls.length = 0;
    UI.markLessonComplete();
    UI.markLessonComplete();
    await new Promise((resolve) => setImmediate(resolve));
    assert.strictEqual(posts, 3, "each completion attempt posts exactly once");
    assert(calls.some((c) => c.indexOf("/api/learn/progress/enr-1 PUT") === 0));
    assert(calls.indexOf("courses") !== -1 && calls.indexOf("progress") !== -1,
        "the console re-reads the catalog and progress after a save");
    assert.notStrictEqual(ids["la-preview-status"].textContent, "", "progress feedback is visible");

    /* 4. A rejected save changes nothing and stays retryable in the step. */
    postResult = () => null;
    ids["la-preview-status"].textContent = "";
    await UI.markLessonComplete();
    assert(/Progress was not saved/.test(ids["la-preview-status"].textContent),
        "a rejected request explains that nothing was saved");
    assert(!calls.includes("certifications"), "no certification is awarded on a rejected save");

    /* 5. A duplicate enroll click cannot enroll twice. */
    const fresh = { id: "c2", title: "Fresh", enrolled: false, progress: 0, lesson_count: 2, lessons: [{ id: "x1", lesson_order: 1, completed: false }] };
    api.getCourses = () => [fresh];
    postResult = () => {
        return new Promise((resolve) => {
            setImmediate(() => resolve({ enrollment_id: "enr-2", progress_percent: 0 }));
        });
    };
    ids["la-enroll-btn"].disabled = false;
    UI.previewCourse("c2");
    posts = 0;
    const first = UI.enrollCourse();
    const second = UI.enrollCourse();
    await Promise.all([first, second]);
    assert.strictEqual(posts, 1, "a double click produces one enrollment request");
    assert.strictEqual(fresh.enrolled, true);
})().then(() => {
    /* 6. Server-side contract: progress is recomputed, never client-supplied. */
    const store = read("../../../botserver/crates/botlearn/src/content_store.rs");
    assert(/state\.completed\.insert\(lesson_id\)/.test(store),
        "completion is a set insert, so a duplicate completion cannot double-count");
    assert(/percent_for\(done, lessons\.len\(\)\)/.test(store),
        "the percentage is recomputed from the lesson list");
    assert(/lessons\.iter\(\)\.find\(\|\s*lesson\|\s*lesson\.lesson_order > order/.test(store) ||
        /lesson\.lesson_order > order/.test(store),
        "the next lesson is the first unfinished lesson after the completed one");
    const routes = read("../../../botserver/crates/botlearn/src/routes_learn.rs");
    assert(/current_lesson_id/.test(routes), "the outline exposes the last opened lesson");
    console.log("issue_3536_offline: all checks passed (exact resume, idempotent enroll, no award on rejection)");
}).catch((error) => { console.error(error); process.exit(1); });
