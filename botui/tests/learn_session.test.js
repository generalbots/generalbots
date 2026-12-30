"use strict";
const h = typeof process !== "undefined" && process.versions?.node
  ? require("../ui/suite/tests/shared_ui_harness")
  : require("./shared_ui_harness");
const sources = ["learn/learn-preview.js", "learn/learn-enroll.js", "learn/learn-app.js"]
  .map(file => h.src(file));

function fixture(useSession) {
  const calls = [];
  const elements = new Map();
  function element(id) {
    if (!elements.has(id)) {
      elements.set(id, {
        id, style: {}, hidden: false, disabled: false, textContent: "", innerHTML: "",
        classList: { add() {}, remove() {}, toggle() {} }, setAttribute() {},
      });
    }
    return elements.get(id);
  }
  const course = {
    id: "course-1", title: "Example course", duration_minutes: 25,
    lessons: [{ id: "lesson-1", lesson_order: 1, title: "Introduction", duration_minutes: 5 }],
  };
  async function request(url, options = {}, transport) {
    calls.push({ url, options, transport });
    let body = [];
    if (url.endsWith("/courses")) body = [course];
    else if (url.endsWith("/progress")) body = { courses_in_progress: 0 };
    else if (url.endsWith("/certifications")) body = [];
    else if (url.endsWith("/enroll")) {
      course.enrolled = true;
      course.enrollment_id = "enrollment-1";
      body = { id: "enrollment-1", progress_percent: 0 };
    }
    return { ok: true, status: 200, text: async () => JSON.stringify(body) };
  }
  const document = {
    addEventListener() {},
    cookie: "other=a; csrf_token=csrf%2Bvalue",
    getElementById: element,
    querySelector: element,
    querySelectorAll: () => [],
    createElement: () => ({ style: {}, setAttribute() {} }),
    body: { appendChild() {} },
  };
  const window = {};
  const sessionFetch = (url, options) => request(url, options, "session");
  const fallbackFetch = (url, options) => request(url, options, "fetch");
  if (useSession) window.GBSession = { fetch: sessionFetch };
  const sandbox = { window, document, fetch: fallbackFetch, setTimeout() {}, console };
  new Function("window", "document", "fetch", "setTimeout", sources.join("\n"))(
    window, document, fallbackFetch, sandbox.setTimeout,
  );
  return { calls, element, window, request };
}

for (const useSession of [true, false]) {
  h.test(`Learn enrollment uses ${useSession ? "GBSession" : "fetch"} and prevents duplicate writes`, async () => {
    const runtime = fixture(useSession);
    for (let i = 0; i < 8; i += 1) await Promise.resolve();
    runtime.window._learnApp.previewCourse("course-1");
    await Promise.all([
      runtime.window._learnApp.enrollCourse(),
      runtime.window._learnApp.enrollCourse(),
    ]);

    const writes = runtime.calls.filter(call => call.options.method === "POST");
    h.assert(writes.length === 1, "concurrent enrollment sends one write");
    h.assert(writes[0].url === "/api/learn/courses/course-1/enroll", "enrollment targets the selected course");
    for (let i = 0; i < 8; i += 1) await Promise.resolve();
    h.assert(runtime.element("la-preview-modal").style.display === "flex", "successful enrollment keeps the preview open");
    h.assert(/Enrolled/.test(runtime.element("la-preview-status").textContent), "successful enrollment is announced");
    h.assert(/Enrolled/.test(runtime.element("la-courses-grid").innerHTML), "catalog refresh renders enrolled state");
    h.assert(runtime.calls.length >= 3, "catalog, certification, and progress load");
    h.assert(runtime.calls.every(call => call.transport === (useSession ? "session" : "fetch")), "all Learn API calls use the configured client");
  });
}

h.finish();
