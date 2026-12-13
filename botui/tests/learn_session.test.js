"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const app = fs.readFileSync(path.join(__dirname, "../ui/suite/learn/learn-app.js"), "utf8");

for (const session of [true, false]) {
    test("Learn enrolls once and reloads authenticated progress via " + (session ? "GBSession" : "fetch"), async () => {
        const calls = [];
        const nodes = {};
        const node = id => nodes[id] ||= { style: {}, setAttribute() {} };
        const document = {
            cookie: "other=a; csrf_token=csrf%2Bvalue",
            getElementById: node, querySelector: node,
            createElement: () => ({ get innerHTML() { return this.textContent.replaceAll("<", "&lt;"); } })
        };
        const course = { id: "course-1", title: "<example>", duration_minutes: 25 };
        const enrollments = [];
        async function fetch(url, options) {
            calls.push({url, options});
            let body = [];
            if (url.endsWith("/courses")) body = [course];
            if (url.endsWith("/progress")) body = {enrollments};
            if (url.endsWith("/enroll")) {
                body = {course_id: course.id, status: "in_progress"};
                enrollments.push(body);
            }
            return {ok: true, text: async () => JSON.stringify(body)};
        }
        const window = session ? {GBSession: {fetch}} : {};
        vm.runInNewContext(app, {window, document, fetch: session ? undefined : fetch, setTimeout() {}});
        await new Promise(resolve => setImmediate(resolve));
        window._learnApp.previewCourse(course.id);
        await Promise.all([window._learnApp.enrollCourse(), window._learnApp.enrollCourse()]);
        const posts = calls.filter(c => c.options.method === "POST");
        assert.equal(posts.length, 1);
        assert.equal(posts[0].options.headers["X-CSRF-Token"], "csrf+value");
        assert.equal(posts[0].url, "/api/learn/courses/course-1/enroll");
        assert.ok(calls.every(c => c.options.credentials === "same-origin"));
        assert.equal(node("la-preview-modal").style.display, "none");
        assert.match(node("la-courses-grid").innerHTML, /Enrolled/);
        assert.doesNotMatch(node("la-courses-grid").innerHTML, /<example>/);
        window._learnApp.previewCourse(course.id);
        assert.equal(node("#la-preview-modal .learn-app-btn-primary").hidden, true);
    });
}
