"use strict";
/* Offline checks for #4831: the Docs client sends block-addressed replacements
 * with a stable operation id and surfaces the server's version conflict. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SUITE = path.resolve(__dirname, "..");
const SYNC = path.join(SUITE, "docs", "modules", "48_collab_sync.js");
const ROOT = path.resolve(SUITE, "..", "..", "..");

function load(fetchImpl) {
  const context = {
    console, Promise, JSON, Number, String, Object, Error, encodeURIComponent,
    GBSecurity: { buildAuthHeaders: (headers) => Object.assign({ Authorization: "Bearer token" }, headers) },
    fetch: fetchImpl
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(SYNC, "utf8"), context, { filename: SYNC });
  return context.DocsCollab;
}

async function testReplaceBlockRequestAndRetryIdentity() {
  const calls = [];
  const collab = load((url, options) => {
    calls.push({ url, options, body: JSON.parse(options.body) });
    return Promise.resolve({
      ok: true, status: 200,
      text: () => Promise.resolve(JSON.stringify({
        id: "doc-1", version: 8, rebased: true, applied: true
      }))
    });
  });
  const operation = {
    base_version: 7, operation_id: "op-4831-1", block_id: "block-b",
    base_text: "Old", replacement: "New"
  };
  const first = await collab.replaceBlock("doc-1", operation);
  assert.equal(first.version, 8);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "/api/docs/doc-1/model/replace");
  assert.equal(calls[0].options.method, "POST");
  assert.equal(calls[0].options.credentials, "same-origin");
  assert.equal(calls[0].options.headers.Authorization, "Bearer token");
  assert.deepEqual(calls[0].body, {
    base_version: 7, operation_id: "op-4831-1", block_id: "block-b",
    base_text: "Old", replacement: "New"
  });

  await collab.replaceBlock("doc-1", operation);
  assert.deepEqual(calls[1].body, calls[0].body, "a retry keeps the same operation id");
  assert.equal(collab.base("doc / 1"), "/api/docs/doc%20%2F%201/");
}

async function testVersionConflictAndTypedError() {
  const collab = load(() => Promise.resolve({
    ok: false, status: 409,
    text: () => Promise.resolve(JSON.stringify({
      code: "stale_version", current_version: 9
    }))
  }));
  await assert.rejects(
    collab.replaceBlock("doc-2", { base_version: 7, operation_id: "op-2", block_id: "b", base_text: "a", replacement: "b" }),
    (error) => {
      assert.equal(error.status, 409);
      assert.equal(error.code, "stale_version");
      assert.equal(error.currentVersion, 9);
      assert.equal(error.message.includes("/api/"), false, "errors do not leak the request path");
      return true;
    }
  );
}

function testRouteAndDocsWiring() {
  const books = fs.readFileSync(path.join(ROOT, "botserver/crates/botdocs/src/lib.rs"), "utf8");
  assert.ok(books.includes('"/api/docs/:id/model/replace"'), "the server registers the replace route");
  const handlers = fs.readFileSync(
    path.join(ROOT, "botserver/crates/botdocs/src/collab_state/handlers.rs"), "utf8"
  );
  assert.ok(handlers.includes("operation_id"), "the handler accepts the stable operation id");
  assert.ok(handlers.includes("base_version"), "the handler applies the base version gate");
  const html = fs.readFileSync(path.join(SUITE, "docs", "docs.html"), "utf8");
  assert.match(html, /\/suite\/docs\/modules\/48_collab_sync\.js/);
  const sync = fs.readFileSync(SYNC, "utf8");
  assert.match(sync, /operation_id: String\(operation\.operation_id/);
  assert.match(sync, /base_version: Number\(operation\.base_version\)/);
}

(async () => {
  await testReplaceBlockRequestAndRetryIdentity();
  await testVersionConflictAndTypedError();
  testRouteAndDocsWiring();
  console.log("docs-collab-block-replace-offline: OK");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
