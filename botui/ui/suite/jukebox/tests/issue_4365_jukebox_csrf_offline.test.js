"use strict";

/* #4365 — JukeBox mutating requests must carry the CSRF cookie token when
   running standalone, where no GBSession fetch wrapper is installed. */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const source = fs.readFileSync(
  path.join(ROOT, "botui/ui/suite/jukebox/modules/01_helpers.js"), "utf8");

let seen = null;
const context = {
  console,
  document: { cookie: "gb-auth=1; csrf_token=abc%2E123%2Edef" },
  fetch: async (url, init) => {
    seen = { url, init };
    return { ok: true, status: 200, json: async () => ({ success: true }) };
  },
  setTimeout,
  clearTimeout,
  AbortController,
  Promise,
  Object,
  String,
  Number,
  Array,
  Math,
  JSON,
  decodeURIComponent,
  encodeURIComponent,
};
context.window = context;
vm.runInNewContext(source, context);

(async () => {
  assert.ok(context.GBJukeboxHelpers, "helpers must load");
  await context.GBJukeboxHelpers.apiFetch("/api/jukebox/generate?fixture=1", {
    method: "POST",
    body: JSON.stringify({ title: "Jazz Radio 01" }),
  });
  assert.strictEqual(seen.url, "/api/jukebox/generate?fixture=1");
  assert.strictEqual(seen.init.headers["X-CSRF-Token"], "abc.123.def",
    "POST must include the CSRF cookie token");

  seen = null;
  await context.GBJukeboxHelpers.apiFetch("/api/jukebox/jobs/fixture-1");
  assert.strictEqual(seen.init.headers["X-CSRF-Token"], undefined,
    "GET must not add the CSRF header");
  console.log("issue 4365 jukebox CSRF helper: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
