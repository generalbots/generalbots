"use strict";
// #4700 — UI export sends the selected durable deck revision and refuses
// stale/refused packages without treating them as success or downloading a
// silently regenerated copy.
const h = require("../ui/suite/tests/shared_ui_harness");
const closeSource = h.src("slides/modules/01b_save_close.js");
const toolbarSource = h.src("slides/modules/08_toolbar.js");

function headers(values) {
  const map = {};
  Object.keys(values || {}).forEach(key => { map[key.toLowerCase()] = values[key]; });
  return {
    get(name) {
      return map[String(name || "").toLowerCase()] || "";
    },
  };
}

function response(status, body, headerValues) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: headers(headerValues),
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(typeof body === "string" ? body : JSON.stringify(body)),
    blob: () => Promise.resolve({}),
  };
}

async function settle(rounds) {
  for (let i = 0; i < (rounds || 40); i += 1) await Promise.resolve();
}

function fixture(fetchImpl, options) {
  options = options || {};
  const title = { value: "Deck", addEventListener() {} };
  const status = { textContent: "", hidden: false };
  const progress = {
    textContent: "",
    hidden: true,
    setAttribute() {},
    querySelector() { return null; },
  };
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
      if (selector === '[data-gb-app="slides"]') return root;
      if (selector === "#presTitle") return title;
      return null;
    },
    querySelectorAll() { return []; },
    getElementById() { return null; },
    addEventListener() {},
    cookie: "",
  };
  const meta = {
    id: "deck1",
    persisted: options.persisted !== false,
    saveTarget: null,
    revision: options.revision === undefined ? null : options.revision,
  };
  let blobs = 0;
  let exported = 0;
  const ledgerFailures = [];
  const toasts = [];
  const fetch = function (url, init) {
    return Promise.resolve(fetchImpl(url, init)).then(result => {
      if (result && typeof result.blob === "function") {
        const originalBlob = result.blob.bind(result);
        result.blob = function () {
          blobs += 1;
          return originalBlob();
        };
      }
      return result;
    });
  };
  const window = {
    document: doc,
    fetch: fetch,
    GBModal: {
      confirm(_message, _opts, ok) {
        if (typeof ok === "function") ok();
        return Promise.resolve(true);
      },
    },
    GBToasts: {
      show() { toasts.push(Array.prototype.slice.call(arguments)); },
    },
    GBSlidesLedger: {
      markExportFailed(error, exportHeaders) {
        ledgerFailures.push({ error, headers: exportHeaders });
      },
    },
    GBSlidesMarkExported() { exported += 1; },
    gbSlidesDeckMeta: () => meta,
    getSlidesPresentationId: () => "deck1",
    __SLIDES_PRESENTATION_ID: "deck1",
    gbSlidesCaptureDeckPayload: id => ({ id: id, name: "Deck", slides: [] }),
    gbT: (key, fallback) => (fallback == null ? key : fallback),
    slidesTr: (key, fallback) => fallback || key,
    gbLogError() {},
    Date: Date,
    Math: Math,
    Number: Number,
    Promise: Promise,
    isFinite: isFinite,
  };
  new Function("window", "document", closeSource)(window, doc);
  new Function("window", "document", "fetch", toolbarSource)(window, doc, window.fetch);
  const form = {
    id: "gb-slides-quick-pptx",
    dataset: { presentationId: "deck1" },
    setAttribute() {},
    closest() { return null; },
    querySelector(selector) {
      if (/name="format"/.test(selector)) return { value: options.format || "pptx" };
      if (/progress|error|status/.test(selector)) return progress;
      return null;
    },
  };
  return {
    window, root, title, status, progress, form, meta,
    toasts,
    ledgerFailures,
    blobCount: () => blobs,
    exportedCount: () => exported,
  };
}

h.test("export sends the numeric model_revision saved by ensurePersisted", async () => {
  const requests = [];
  const app = fixture(async (url, init) => {
    requests.push({ url, body: init && init.body ? JSON.parse(init.body) : null });
    if (/\/api\/slides\/save/.test(url)) {
      return response(200, {
        success: true,
        id: "deck1",
        target: { bucket: "gbo", path: "users/u/presentations/deck1.json" },
        model_revision: 4242,
      });
    }
    if (/\/api\/slides\/export/.test(url)) {
      return response(200, "pptx", {
        "x-gb-pptx-fidelity": "preserved",
        "x-gb-pptx-fidelity-reason": "none",
        "x-gb-pptx-warning-codes": "none",
      });
    }
    throw new Error("unexpected request " + url);
  }, { persisted: false, revision: 111 });
  app.meta.id = "deck1";
  app.window.GBSlidesExport({ preventDefault() {}, target: app.form });
  await settle();
  const save = requests.find(req => /\/api\/slides\/save/.test(req.url));
  const exportReq = requests.find(req => /\/api\/slides\/export/.test(req.url));
  h.assert(!!save, "ensurePersisted saved the local deck first");
  h.assert(!!exportReq, "export request was sent after the durable save");
  h.assert(exportReq.body.revision === 4242 && typeof exportReq.body.revision === "number",
    "export carries the durable model_revision as a numeric revision");
  h.assert(app.meta.revision === 4242, "deck meta tracks the new revision");
  h.assert(app.window.GBSlidesClose.revision() === 4242, "close state exposes the revision");
  h.assert(app.exportedCount() === 1, "a successful export is recorded");
  h.assert(app.blobCount() === 1, "a successful export produces one download blob");
});

h.test("export carries the loaded/durable revision when no save is needed", async () => {
  const requests = [];
  const app = fixture(async (url, init) => {
    requests.push({ url, body: init && init.body ? JSON.parse(init.body) : null });
    if (/\/api\/slides\/export/.test(url)) {
      return response(200, "pptx", {
        "x-gb-pptx-fidelity": "preserved",
        "x-gb-pptx-fidelity-reason": "none",
        "x-gb-pptx-warning-codes": "none",
      });
    }
    throw new Error("unexpected request " + url);
  }, { persisted: true, revision: 987654 });
  app.window.GBSlidesExport({ preventDefault() {}, target: app.form });
  await settle();
  h.assert(requests.length === 1 && /\/api\/slides\/export/.test(requests[0].url),
    "persisted export does not issue an extra save");
  h.assert(requests[0].body.revision === 987654,
    "export sends the selected durable deck revision");
  h.assert(app.window.GBSlidesClose.revisionOf({
    updated_at: "2026-12-24T01:00:00.123Z",
  }) === Date.parse("2026-12-24T01:00:00.123Z"),
    "presentation updated_at timestamps normalize to the numeric revision");
});

h.test("a stale revision 409 is reported and never downloads or marks exported", async () => {
  const requests = [];
  const app = fixture(async (url, init) => {
    requests.push({ url, body: init && init.body ? JSON.parse(init.body) : null });
    if (/\/api\/slides\/export/.test(url)) {
      return response(409, {
        code: "stale_revision",
        revision: 55,
        current_revision: 99,
        retryable: false,
      });
    }
    throw new Error("unexpected request " + url);
  }, { persisted: true, revision: 55 });
  app.window.GBSlidesExport({ preventDefault() {}, target: app.form });
  await settle();
  h.assert(requests.length === 1 && requests[0].body.revision === 55,
    "stale export was attempted at the selected revision");
  h.assert(app.blobCount() === 0, "a 409 must not produce a download blob");
  h.assert(app.exportedCount() === 0, "a stale conflict is not marked as exported");
  h.assert(app.ledgerFailures.length === 1 &&
    app.ledgerFailures[0].error.code === "stale_revision" &&
    app.ledgerFailures[0].error.status === 409,
    "export failure is recorded with the conflict status");
  h.assert(/changed/.test(app.progress.textContent) &&
    /unchanged/.test(app.progress.textContent) &&
    /reload/i.test(app.progress.textContent),
    "the stale conflict message keeps the deck unchanged and asks for reload: " +
      app.progress.textContent);
});

h.test("a refused export 409 is reported without a regenerated download", async () => {
  const app = fixture(async url => {
    if (/\/api\/slides\/export/.test(url)) {
      return response(409, {
        code: "slides_export_refused",
        reason: "source_unreadable",
        warnings: "none",
        retryable: false,
      });
    }
    throw new Error("unexpected request " + url);
  }, { persisted: true, revision: 77 });
  app.window.GBSlidesExport({ preventDefault() {}, target: app.form });
  await settle();
  h.assert(app.blobCount() === 0, "a refused package must not be downloaded");
  h.assert(app.exportedCount() === 0, "a refusal is not marked as exported");
  h.assert(app.ledgerFailures.length === 1 &&
    app.ledgerFailures[0].error.code === "slides_export_refused",
    "the export refusal is observable to the ledger");
  h.assert(/cannot be exported safely/.test(app.progress.textContent) &&
    /unchanged/.test(app.progress.textContent),
    "the refusal message keeps the editor state explicit: " + app.progress.textContent);
});

h.finish();
