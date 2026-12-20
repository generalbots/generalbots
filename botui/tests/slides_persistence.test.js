"use strict";
const h = require("./shared_ui_harness");
const persistence = h.src("slides/modules/01_persistence.js");

function fixture(fetch) {
  const handlers = {};
  const title = { value: "Q1", addEventListener() {} };
  const status = {};
  const button = { addEventListener(event, fn) { handlers[event] = fn; } };
  const root = {
    isConnected: true, dataset: {}, addEventListener() {},
    querySelector(selector) {
      return { "#presTitle": title, "#saveStatus": status, "#slidesSaveBtn": button }[selector];
    },
  };
  const document = { getElementById: () => root, readyState: "loading" };
  const window = { addEventListener() {}, getSlidesPresentationId: () => "a", __SLIDES_PRESENTATION_ID: "a" };
  new Function("window", "document", "fetch", persistence)(window, document, fetch);
  return { window, root, title, status, handlers };
}

h.test("first edit creates a blank deck and serializes style, text, then explicit Save", async () => {
  const calls = [];
  const app = fixture(async (url, options) => {
    calls.push([url, JSON.parse(options.body)]);
    return { ok: true, json: async () => ({ id: "a", success: true }) };
  });
  app.root.dataset.newDeck = "a";
  const edit = data => app.window.gbSlidesWrite("/api/slides/element/update", {
    body: JSON.stringify({ presentation_id: "a", ...data }),
  });
  await Promise.all([edit({ style: { font_weight: "bold" } }), edit({ text: "Title" }), app.handlers.click()]);
  h.assert(calls[0][1].new_blank === true, "first edit creates the new blank deck");
  h.assert(calls[1][1].style.font_weight === "bold", "style edit is serialized");
  h.assert(calls[2][1].text === "Title", "text edit is serialized");
  h.assert(JSON.stringify(calls[3][1]) === JSON.stringify({ id: "a", name: "Q1", new_blank: false }),
    "explicit Save follows both edits and persists the deck");
  h.assert(app.status.textContent === "Saved", "the completed save reports Saved");
});

h.test("failed style request never displays Saved", async () => {
  const app = fixture(async () => ({ ok: false, status: 403 }));
  let rejected = false;
  try {
    await app.window.gbSlidesWrite("/api/slides/element/update", {
      body: JSON.stringify({ presentation_id: "a" }),
    });
  } catch (_) { rejected = true; }
  h.assert(rejected, "a failed server response is returned to the caller");
  h.assert(await app.handlers.click() === false, "failed Save reports failure");
  h.assert(/failed/i.test(app.status.textContent), "failed write cannot display Saved");
});

h.finish();
