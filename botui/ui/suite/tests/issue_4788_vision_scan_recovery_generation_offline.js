#!/usr/bin/env node
"use strict";
/* #4788 — a late scan recovery response cannot undo New Scan. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const modelSource = fs.readFileSync(path.join(root, "botui/ui/suite/vision/modules/23_scan_job_model.js"), "utf8");
const controllerSource = fs.readFileSync(path.join(root, "botui/ui/suite/vision/modules/24_scan_job_controller.js"), "utf8");

let stored = JSON.stringify({ document_id: "scan-doc-old", file_name: "old.pdf", submitted_at: 1 });
let resolveList;
const calls = [];
const storage = {
  getItem: () => stored,
  setItem: (_key, value) => { stored = value; },
  removeItem: () => { stored = null; },
};
const window = {};
const context = { window, Promise, Date, Math, JSON, String, Number, Array, Object, Set };
vm.runInNewContext(modelSource + "\n" + controllerSource, context);
const controller = window.GBVisionScanJob.createController({
  storage,
  now: () => 10,
  request(method, url) {
    calls.push([method, url]);
    return new Promise((resolve) => { resolveList = resolve; });
  },
  timer: { set: () => 1, clear: () => {} },
});

(async () => {
  const submitted = controller.submit({ file_name: "new.pdf", mime_type: "application/pdf", data_base64: "AA==" });
  controller.newScan();
  resolveList({ ok: true, status: 200, data: [{
    id: "11111111-1111-4111-8111-111111111111",
    document_id: "scan-doc-old",
    file_name: "old.pdf",
    status: "completed",
    outputs: { searchable_text: "old result" },
  }] });
  assert.strictEqual(await submitted, null);
  assert.strictEqual(controller.state().activeJobId, "");
  assert.strictEqual(controller.state().record, null);
  assert.deepStrictEqual(calls, [["GET", "/api/vision/layout/jobs"]]);
  assert.strictEqual(stored, null);
  const job = { id: "22222222-2222-4222-8222-222222222222", status: "completed",
    document_id: "scan-doc-new", file_name: "new.pdf" };
  const finished = window.GBVisionScanJob.createController({
    storage,
    request: async (_method, url) => ({
      ok: true, status: 200, data: url.endsWith("/jobs") ? { items: [job] } : job,
    }),
  });
  await finished.reattach(job.id);
  assert.strictEqual(finished.state().entriesStatus, "ready");
  assert.strictEqual(finished.state().entries[0].id, job.id);
  process.stdout.write("Vision scan recovery generation checks passed\n");
})().catch((error) => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
