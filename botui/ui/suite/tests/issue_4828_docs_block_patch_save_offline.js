#!/usr/bin/env node
"use strict";

/* #4828 — offline contract for the Docs compact block-patch save route wiring.
 *
 * 1. A virtualized editor sends `block_patch` (no whole `content`) to the
 *    normal save/autosave route and acknowledges the new revision.
 * 2. A 409 conflict falls back to guard recovery with the whole merged body on
 *    the retry, never reusing the stale patch against a new base.
 * 3. A page-setup wrapper or other body mismatch falls back to the whole body.
 * 4. The new typed refusal code maps to a localized catalogue key in all ten
 *    locales.
 * Run: node botui/ui/suite/tests/issue_4828_docs_block_patch_save_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const CONFLICT = path.join(SUITE, "docs", "modules", "02a_save_conflict.js");
const OUTCOME = path.join(SUITE, "js", "office-save-outcome.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function createContext(options) {
  const context = {
    console,
    Promise,
    JSON,
    Number,
    String,
    Object,
    Array,
    Math,
    isFinite,
    encodeURIComponent,
    Blob: class Blob {
      constructor(parts) {
        this.size = Buffer.byteLength(parts.join(""));
      }
    },
    document: { hidden: false }
  };
  context.window = context;
  context.docsWriteRequest = options.request;
  context.getActiveArticle = options.getArticle;
  if (options.guard) context.DocsConflictGuard = options.guard;
  if (options.editor) context.DocsLarge = { Virtual: { Editor: options.editor } };
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(CONFLICT, "utf8"), context, { filename: CONFLICT });
  return context;
}

async function testVirtualPatchIsSentWithoutWholeBody() {
  const fullBody = "<h1>Big</h1><p>paragraph one</p><p>paragraph two</p>";
  const requests = [];
  const marked = [];
  const article = {
    dataset: { docId: "doc-big" },
    innerHTML: fullBody,
    __docsVirtualCtrl: { model: {} }
  };
  const editor = {
    blockSave: (target, opts) => {
      assert.equal(target, article);
      assert.equal(opts.expectedVersion, 7);
      return {
        changed: true,
        payload: {
          id: "doc-big",
          title: opts.title,
          expected_version: 7,
          block_patch: {
            ops: [{ index: 1, delete: 1, blocks: ["<p>paragraph ONE</p>"] }],
            client_revision: 12
          }
        }
      };
    },
    markBlockSaved: (target, saved, expectedVersion) => {
      marked.push({ target, saved, expectedVersion });
    }
  };
  const context = createContext({
    getArticle: () => article,
    editor,
    request: (url, init) => {
      requests.push({ url, body: JSON.parse(init.body) });
      return Promise.resolve({
        status: 200,
        ok: true,
        json: () => Promise.resolve({
          id: "doc-big",
          success: true,
          previous_version: "7",
          new_version: "8"
        })
      });
    }
  });

  const result = await context.docsSendSave(
    "doc-big",
    { baseVersion: 7, title: "Big" },
    fullBody,
    "/api/docs/autosave"
  );

  assert.equal(requests.length, 1);
  const sent = requests[0].body;
  assert.equal(sent.id, "doc-big");
  assert.equal(sent.title, "Big");
  assert.equal(sent.expected_version, 7);
  assert.equal("content" in sent, false, "the whole body must not be sent");
  assert.equal(sent.block_patch.ops.length, 1);
  assert.equal(sent.block_patch.ops[0].index, 1);
  assert.equal(sent.block_patch.ops[0].delete, 1);
  assert.deepEqual(sent.block_patch.ops[0].blocks, ["<p>paragraph ONE</p>"]);
  assert.equal(marked.length, 1);
  assert.equal(marked[0].target, article);
  assert.equal(marked[0].expectedVersion, 7);
  assert.equal(marked[0].saved.new_version, "8");
  assert.equal(result.saved.new_version, "8");
  assert.equal(result.body, fullBody);
  assert.equal(result.prepared.expectedVersion, 7);
}

async function testConflictRecoveryRetriesWholeMergedBody() {
  const localBody = "<p>local</p><p>base</p>";
  const requests = [];
  const marked = [];
  const article = {
    dataset: { docId: "doc-conflict" },
    innerHTML: localBody,
    __docsVirtualCtrl: { model: {} }
  };
  const guard = {
    MAX_RETRIES: 2,
    pending: () => [],
    reconcile: (docId, entry, body) => Promise.resolve({
      body,
      expectedVersion: 7,
      merged: false
    }),
    recover: (docId, entry, body, refusal) => {
      assert.equal(refusal.current_version, 8);
      return Promise.resolve({ body: "<p>remote</p><p>base</p>", expectedVersion: 8 });
    }
  };
  const editor = {
    blockSave: () => ({
      changed: true,
      payload: {
        id: "doc-conflict",
        expected_version: 7,
        block_patch: { ops: [{ index: 0, delete: 1, blocks: ["<p>local</p>"] }] }
      }
    }),
    markBlockSaved: (...args) => marked.push(args)
  };
  const context = createContext({
    guard,
    editor,
    getArticle: () => article,
    request: (url, init) => {
      const body = JSON.parse(init.body);
      requests.push(body);
      if (requests.length === 1) {
        return Promise.resolve({
          status: 409,
          ok: false,
          json: () => Promise.resolve({
            code: "doc_save_version_conflict",
            current_version: 8,
            current_content: "<p>remote</p><p>base</p>"
          })
        });
      }
      return Promise.resolve({
        status: 200,
        ok: true,
        json: () => Promise.resolve({
          id: "doc-conflict",
          success: true,
          previous_version: "8",
          new_version: "9"
        })
      });
    }
  });

  const result = await context.docsSendSave(
    "doc-conflict",
    { baseVersion: 7, title: "Report" },
    localBody,
    "/api/docs/save"
  );

  assert.equal(requests.length, 2);
  assert.ok(requests[0].block_patch, "first attempt uses the compact patch");
  assert.equal("content" in requests[0], false);
  assert.equal(requests[1].expected_version, 8);
  assert.equal(requests[1].content, "<p>remote</p><p>base</p>");
  assert.equal("block_patch" in requests[1], false, "the stale patch is never replayed");
  assert.equal(marked.length, 0, "a refused patch must not advance the local base");
  assert.equal(result.body, "<p>remote</p><p>base</p>");
  assert.equal(result.prepared.expectedVersion, 8);
}

async function testBodyMismatchFallsBackToWholeBody() {
  const localBody = "<p>body captured at flush</p>";
  const wrapped = "<div class=\"docs-page-setup\"></div>" + localBody;
  const requests = [];
  const article = {
    dataset: { docId: "doc-wrap" },
    innerHTML: wrapped,
    __docsVirtualCtrl: { model: {} }
  };
  const context = createContext({
    getArticle: () => article,
    editor: {
      blockSave: () => {
        throw new Error("a mismatched article must not build a block patch");
      },
      markBlockSaved: () => {
        throw new Error("no patch acknowledgement expected");
      }
    },
    request: (url, init) => {
      requests.push(JSON.parse(init.body));
      return Promise.resolve({
        status: 200,
        ok: true,
        json: () => Promise.resolve({
          id: "doc-wrap",
          success: true,
          previous_version: "3",
          new_version: "4"
        })
      });
    }
  });

  await context.docsSendSave(
    "doc-wrap",
    { baseVersion: 3, title: "Wrapped" },
    localBody,
    "/api/docs/autosave"
  );

  assert.equal(requests.length, 1);
  assert.equal("block_patch" in requests[0], false);
  assert.equal(requests[0].content, localBody);
  assert.equal(requests[0].expected_version, 3);
}

function testInvalidRefusalIsLocalizedInAllTenLocales() {
  const context = { console };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(OUTCOME, "utf8"), context, { filename: OUTCOME });
  const outcome = context.GBOfficeOutcome;
  assert.equal(outcome.TOP_LEVEL_REASONS.doc_save_block_patch_invalid, "block_patch_invalid");
  const normalized = outcome.normalize({ success: false, code: "doc_save_block_patch_invalid" });
  assert.equal(normalized.reason, "block_patch_invalid");
  const reasonKey = outcome.REASON_KEYS.block_patch_invalid[0];
  const nextKey = outcome.NEXT_STEP_KEYS.block_patch_invalid[0];
  LOCALES.forEach((locale) => {
    const catalog = fs.readFileSync(
      path.join(ROOT, "botlib", "locales", locale, "office-save.ftl"),
      "utf8"
    );
    assert.ok(catalog.includes(reasonKey + " ="), "missing " + reasonKey + " in " + locale);
    assert.ok(catalog.includes(nextKey + " ="), "missing " + nextKey + " in " + locale);
  });
}

(async () => {
  await testVirtualPatchIsSentWithoutWholeBody();
  await testConflictRecoveryRetriesWholeMergedBody();
  await testBodyMismatchFallsBackToWholeBody();
  testInvalidRefusalIsLocalizedInAllTenLocales();
  console.log("issue_4828_docs_block_patch_save_offline: OK");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
