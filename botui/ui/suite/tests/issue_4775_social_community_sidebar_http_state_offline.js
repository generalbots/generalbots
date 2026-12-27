#!/usr/bin/env node
"use strict";
/* #4775 — community sidebar must not show an HTTP error as a confirmed empty state. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/social/social.js"), "utf8");
const match = source.match(/function loadMyCommunities\(\) \{[\s\S]*?\n        \}\n\n        function loadTrending/);
assert.ok(match, "community sidebar loader exists");

async function load(response) {
  const host = { innerHTML: "" };
  const context = {
    document: { getElementById: (id) => id === "my-communities" ? host : null },
    window: { gbT: (_key, fallback) => fallback },
    fetch: () => Promise.resolve(response),
    escapeHtml: (value) => String(value),
  };
  vm.runInNewContext(match[0].replace(/\n\n        function loadTrending[\s\S]*$/, "") +
    "\nthis.loadMyCommunities = loadMyCommunities;", context);
  context.loadMyCommunities();
  await new Promise((resolve) => setImmediate(resolve));
  return host.innerHTML;
}

(async function () {
  const denied = await load({ ok: false, status: 403, json: () => Promise.resolve([]) });
  assert.match(denied, /gb-state-error-title/, "permission failure renders an error state");
  assert.doesNotMatch(denied, /social-no-community/, "permission failure is not reported as empty");
  const empty = await load({ ok: true, status: 200, json: () => Promise.resolve([]) });
  assert.match(empty, /social-no-community/, "a successful empty list remains an empty state");
  console.log("issue 4775 Social community sidebar HTTP state: PASS");
})().catch((error) => { console.error(error); process.exitCode = 1; });
