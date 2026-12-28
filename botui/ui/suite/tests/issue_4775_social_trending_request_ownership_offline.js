#!/usr/bin/env node
"use strict";
/* #4775 — an older trending-sidebar response cannot replace a newer reload. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../social/social.js"),
  "utf8"
);
const match = source.match(
  /        function loadTrending\(\) \{[\s\S]*?\n        function applyTrending\(tag\) \{/
);
assert.ok(match, "trending loader is present");
const loader = "var trendingLoadRevision = 0;\n" +
  match[0].replace(/\n        function applyTrending\(tag\) \{[\s\S]*$/, "");

const pending = [];
const host = {
  innerHTML: "",
  __trendingBound: false,
  addEventListener() {},
  contains() { return true; },
};
const context = {
  document: { getElementById: (id) => id === "trending-topics" ? host : null },
  fetch: () => new Promise((resolve, reject) => pending.push({ resolve, reject })),
  escapeHtml: (value) => String(value),
  escapeAttr: (value) => String(value).replace(/"/g, "&quot;"),
  applyTrending() {},
};
vm.runInNewContext(loader + "\nthis.loadTrending = loadTrending;", context);

function response(list) {
  return { json: () => Promise.resolve(list) };
}

async function flush() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

(async function () {
  context.loadTrending();
  context.loadTrending();
  assert.equal(pending.length, 2, "both reloads issue a request");

  pending[1].resolve(response([{ tag: "new", count: 2 }]));
  await flush();
  assert.match(host.innerHTML, /data-tag="new"/, "newest response renders");

  pending[0].resolve(response([{ tag: "old", count: 1 }]));
  await flush();
  assert.match(host.innerHTML, /data-tag="new"/, "older response cannot overwrite newest data");
  assert.doesNotMatch(host.innerHTML, /data-tag="old"/, "stale data is ignored");
  console.log("issue 4775 Social trending request ownership: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
