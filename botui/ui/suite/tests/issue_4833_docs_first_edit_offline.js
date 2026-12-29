#!/usr/bin/env node
"use strict";
/* #4833 — first small edit on a fresh virtualized document must stay a compact
 * single-op block_patch even while a cold worker/WASM is still starting.
 * Run: node botui/ui/suite/tests/issue_4833_docs_first_edit_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const DOCS = path.join(ROOT, "botui/ui/suite/docs");
const planner = require(path.join(DOCS, "docs-block-delta-plan.js"));
const CONFLICT = path.join(DOCS, "modules", "02a_save_conflict.js");

function requestFor(index, html) {
  return {
    actor: "alice",
    base_version: 1,
    entries: [{
      block_id: "block-" + index,
      actor: "alice",
      base_version: 1,
      seq: 1,
      html: html
    }]
  };
}

function planFor(docId, index, html) {
  const request = requestFor(index, html);
  const local = planner.normalizeBlockDelta(request);
  assert.equal(local.ok, true);
  const payload = {
    id: docId,
    expected_version: 1,
    block_patch: {
      ops: [{ index: index, delete: 1, blocks: [html] }],
      client_revision: 1
    }
  };
  return {
    local,
    request,
    plan: {
      payload: payload,
      summary: {
        actor: "alice",
        changed: true,
        ops: payload.block_patch.ops,
        payload: payload,
        pendingEntries: request.entries
      }
    }
  };
}

function createContext(article, editor, client, writes) {
  const context = {
    console, Promise, JSON, Number, String, Object, Array, Math, isFinite,
    encodeURIComponent,
    Blob: class Blob { constructor(parts) { this.size = Buffer.byteLength(parts.join("")); } },
    setTimeout(run) { run(); return 1; },
    clearTimeout() {},
    document: { hidden: false },
    GBDocsBlockDeltaPlan: planner,
    GBDocsBlockDeltaClient: { createWorker: () => client },
    getActiveArticle: () => article,
    DocsLarge: { Virtual: { Editor: editor } },
    docsWriteRequest: (url, init) => {
      writes.push({ url, body: JSON.parse(init.body) });
      return Promise.resolve({
        status: 200,
        ok: true,
        json: () => Promise.resolve({
          id: "doc-first", success: true, previous_version: "1", new_version: "2"
        })
      });
    }
  };
  context.window = context;
  context.__docsBlockDeltaClient = client;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(CONFLICT, "utf8"), context,
    { filename: "02a_save_conflict.js" });
  return context;
}

async function testSlowWorkerStillSendsBlockPatch() {
  const fullBody = "<p>p00000</p><p>p05000</p><p>p09999</p>";
  const slow = {
    normalize() {
      return { requestId: "bd-slow", done: false, saved: false };
    }
  };
  const { plan, local } = planFor("doc-first", 1, "<p>mid</p>");
  const marked = [];
  const article = {
    dataset: { docId: "doc-first" },
    innerHTML: fullBody,
    __docsVirtualCtrl: { model: {} }
  };
  const editor = {
    blockSave: (target, opts) => {
      assert.equal(target, article);
      assert.equal(opts.expectedVersion, 1);
      assert.equal(opts.id, "doc-first");
      return plan.summary;
    },
    markBlockSaved: (...args) => marked.push(args)
  };
  const writes = [];
  const context = createContext(article, editor, slow, writes);

  const normalized = await context.docsNormalizePatchPlan(plan, { actor: "alice" }, 1);
  assert.equal(normalized, plan,
    "a slow worker must keep the locally validated compact plan");
  assert.equal(local.ok, true);

  const result = await context.docsSendSave(
    "doc-first",
    { baseVersion: 1, title: "Doc" },
    fullBody,
    "/api/docs/autosave"
  );
  assert.equal(writes.length, 1);
  const sent = writes[0].body;
  assert.equal("content" in sent, false, "first edit must not send the whole body");
  assert.ok(sent.block_patch, "first edit sends the compact block patch");
  assert.equal(sent.block_patch.ops.length, 1);
  assert.equal(sent.block_patch.ops[0].index, 1);
  assert.deepEqual(sent.block_patch.ops[0].blocks, ["<p>mid</p>"]);
  assert.equal(sent.expected_version, 1);
  assert.ok(Buffer.byteLength(JSON.stringify(sent), "utf8") < 300);
  assert.equal(marked.length, 1);
  assert.equal(result.saved.new_version, "2");
}

async function testWorkerMismatchStillRefusesCompactPayload() {
  const fullBody = "<p>p00000</p><p>mid</p>";
  const mismatchClient = {
    normalize(request, revision, done) {
      const mismatch = {
        ok: true, code: "", detail: "", actor: "alice", base_version: 1,
        delta: [{
          block_id: "different-block", actor: "alice", base_version: 1,
          seq: 1, html: "<p>other</p>", covered_sequences: [1]
        }],
        covered: [1], rejected: []
      };
      const record = { done: true, outcome: mismatch, saved: false };
      if (typeof done === "function") done(record);
      return record;
    }
  };
  const { plan } = planFor("doc-first", 1, "<p>mid</p>");
  const article = {
    dataset: { docId: "doc-first" },
    innerHTML: fullBody,
    __docsVirtualCtrl: { model: {} }
  };
  const writes = [];
  const context = createContext(article, {
    blockSave: () => plan.summary,
    markBlockSaved: () => { throw new Error("refused patch must not be acknowledged"); }
  }, mismatchClient, writes);

  const normalized = await context.docsNormalizePatchPlan(plan, { actor: "alice" }, 1);
  assert.equal(normalized, null, "parity mismatch refuses the compact payload");
  await context.docsSendSave(
    "doc-first",
    { baseVersion: 1, title: "Doc" },
    fullBody,
    "/api/docs/autosave"
  );
  assert.equal(writes.length, 1);
  assert.equal("block_patch" in writes[0].body, false,
    "parity mismatch falls back to the historical whole-body contract");
  assert.equal(writes[0].body.content, fullBody);
}

(async () => {
  await testSlowWorkerStillSendsBlockPatch();
  await testWorkerMismatchStillRefusesCompactPayload();
  console.log("issue_4833_docs_first_edit_offline: OK");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
