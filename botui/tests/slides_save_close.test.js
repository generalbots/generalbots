"use strict";
// #4700 — save/close guards for versioned slide candidates.
const h = require("../ui/suite/tests/shared_ui_harness");
const closeSource = h.src("slides/modules/01b_save_close.js");

function fixture(fetchImpl, options) {
  options = options || {};
  const titleListeners = {};
  const title = {
    value: "Deck",
    addEventListener(type, fn) { titleListeners[type] = fn; },
  };
  const status = { textContent: "", hidden: false };
  const root = {
    isConnected: true,
    dataset: {},
    contains(node) { return node === title; },
    querySelector(selector) {
      return { "#presTitle": title, "#saveStatus": status }[selector] || null;
    },
  };
  const doc = {
    readyState: "complete",
    querySelector(selector) {
      return selector === '[data-gb-app="slides"]' ? root : null;
    },
    addEventListener() {},
    cookie: "",
  };
  const meta = { id: "deck1", persisted: options.persisted === true, saveTarget: null };
  const modalAllow = options.allowDiscard !== false;
  const window = {
    document: doc,
    fetch: fetchImpl,
    GBModal: {
      confirm(message, opts, ok, cancel) {
        const allow = /Save presentation/.test((opts && opts.title) || "") ? true : modalAllow;
        if (allow && typeof ok === "function") ok();
        if (!allow && typeof cancel === "function") cancel();
        return Promise.resolve(allow);
      },
    },
    gbSlidesDeckMeta: () => meta,
    getSlidesPresentationId: () => "deck1",
    __SLIDES_PRESENTATION_ID: "deck1",
    gbSlidesCaptureDeckPayload: id => ({ id: id, name: "Deck", slides: [] }),
    gbT: (key, fallback) => (fallback == null ? key : fallback),
    slidesTr: (key, fallback) => fallback || key,
    Date: Date,
    Math: Math,
    Promise: Promise,
  };
  new Function("window", "document", closeSource)(window, doc);
  window.document = doc;
  return { window, root, title, status, meta, titleListeners };
}

function response(body) {
  return Promise.resolve({
    ok: true,
    status: 200,
    json: () => Promise.resolve(body),
  });
}

h.test("not_written is not durable and keeps the editor open", async () => {
  const app = fixture(() =>
    response({
      success: true,
      id: "deck1",
      fidelity: "not_written",
      reason: "source_write_retry",
      code: "source_write_retry",
    })
  );
  app.meta.persisted = false;
  const result = await app.window.GBSlidesClose.ensurePersisted();
  h.assert(result.ok === false, "a not_written save must not report success");
  h.assert(app.window.GBSlidesClose.notPersisted(), "the deck is still not persisted");
  h.assert(app.window.GBSlidesClose.hasUnsaved(), "closing must stay blocked");
});

h.test("not_written refuses to close even after a retry cycle", async () => {
  const app = fixture(
    () =>
      response({
        success: true,
        id: "deck1",
        fidelity: "not_written",
        reason: "write_failed",
      }),
    { allowDiscard: false }
  );
  app.meta.persisted = false;
  await app.window.GBSlidesClose.ensurePersisted();
  const closed = await app.root.gbBeforeClose();
  h.assert(closed === false, "the editor must remain open while source write is pending");
});

h.test("text_patch_failed is not durable even when a target is present", async () => {
  const app = fixture(() =>
    response({
      success: true,
      id: "deck1",
      fidelity: "regenerated+theme",
      reason: "text_patch_failed",
      target: { bucket: "gbo", path: "users/u/deck.gbslides.pptx" },
    })
  );
  app.meta.persisted = false;
  const result = await app.window.GBSlidesClose.ensurePersisted();
  h.assert(result.ok === false, "a failed patch must not report durable success");
  h.assert(app.window.GBSlidesClose.hasUnsaved(), "closing must stay blocked");
});

h.test("an older save response cannot clear a newer dirty edit", async () => {
  let release = null;
  const app = fixture(
    () =>
      new Promise(resolve => {
        release = () =>
          resolve({
            ok: true,
            status: 200,
            json: () =>
              Promise.resolve({
                success: true,
                id: "deck1",
                target: { bucket: "gbo", path: "users/u/presentations/deck1.json" },
              }),
          });
      })
  );
  app.meta.persisted = false;
  const task = app.window.GBSlidesClose.ensurePersisted();
  for (let i = 0; i < 8 && !release; i += 1) {
    await Promise.resolve();
  }
  h.assert(!!release, "the save request started");
  app.window.GBSlidesClose.markDirty();
  release();
  const result = await task;
  h.assert(result.ok === false && result.reason === "stale", "stale response is cancelled");
  h.assert(app.window.GBSlidesClose.hasUnsaved(), "the newer edit stays dirty");
});

h.test("a durable save clears dirtiness and allows close", async () => {
  const app = fixture(() =>
    response({
      success: true,
      id: "deck1",
      target: { bucket: "gbo", path: "users/u/presentations/deck1.json" },
    })
  );
  app.meta.persisted = false;
  const result = await app.window.GBSlidesClose.ensurePersisted();
  h.assert(result.ok === true, "the durable save succeeds");
  h.assert(!app.window.GBSlidesClose.hasUnsaved(), "no unsaved state remains");
  const closed = await app.root.gbBeforeClose();
  h.assert(closed === true, "a clean durable deck can close");
});

h.test("a source-version conflict keeps the editor open and stays not persisted", async () => {
  const app = fixture(
    () =>
      response({
        success: true,
        id: "deck1",
        fidelity: "not_written",
        reason: "source_version_conflict",
        code: "source_version_conflict",
        conflict: {
          code: "source_version_conflict",
          message: "the Drive file changed after it was opened",
          options: ["save_my_copy", "reload_from_drive", "review_changes"],
          pending_edits: true,
        },
      }),
    { allowDiscard: false }
  );
  app.meta.persisted = false;
  const result = await app.window.GBSlidesClose.ensurePersisted();
  h.assert(result.ok === false, "a conflict must not report durable success");
  h.assert(app.window.GBSlidesClose.notPersisted(), "the conflict leaves the deck unpersisted");
  h.assert(app.window.GBSlidesClose.hasUnsaved(), "pending edits stay dirty after a conflict");
  h.assert(app.meta.persisted === false, "conflict must not mark the local deck persisted");
  const closed = await app.root.gbBeforeClose();
  h.assert(closed === false, "the editor stays open on conflict");
});

h.test("ordinary Save posts the captured deck payload with rich native data intact", async () => {
  const calls = [];
  const richDeck = {
    id: "deck1",
    name: "Deck",
    slides: [{
      id: "slide-1",
      layout: "blank",
      notes: "Speaker note",
      elements: [{
        id: "chart1",
        element_type: "chart",
        x: 10, y: 20, width: 320, height: 180, rotation: 0,
        content: {
          text: "Sales",
          chart_data: { chart_type: "bar", labels: ["Jan"], datasets: [{ label: "Sales", data: [4] }] }
        },
        style: { font_family: "Calibri", font_size: 18 },
        animations: [], z_index: 0, locked: false
      }, {
        id: "table1",
        element_type: "table",
        x: 30, y: 220, width: 280, height: 120, rotation: 0,
        content: {
          text: "MetricValueRevenue125",
          table_data: { rows: 1, cols: 1, cells: [[{ content: "Revenue 125" }]] }
        },
        style: { font_family: "Arial" },
        animations: [], z_index: 0, locked: false
      }],
      background: { bg_type: "solid", color: "#ffffff" }
    }]
  };
  const app = fixture((url, options) => {
    calls.push({ url, body: options && options.body ? JSON.parse(options.body) : null });
    return response({
      success: true,
      id: "deck1",
      target: { bucket: "gbo", path: "users/u/presentations/deck1.json" },
    });
  });
  app.meta.persisted = true;
  app.window.gbSlidesCaptureDeckPayload = () => richDeck;
  const saved = await app.window.GBSlidesClose.saveNow();
  h.assert(saved === true, "ordinary Save completes");
  const post = calls.find(call => call.url === "/api/slides/save");
  h.assert(!!post, "ordinary Save posts to /api/slides/save");
  h.assert(JSON.stringify(post.body.slides) === JSON.stringify(richDeck.slides),
    "01b save posts captured rich slides without dropping chart/table/notes data");
});

h.finish();
