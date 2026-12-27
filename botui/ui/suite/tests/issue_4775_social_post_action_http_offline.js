"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/social/social.js", "utf8");
const start = source.indexOf("        function requireSocialSuccess(response, action) {");
const end = source.indexOf("\n\n        window.deletePost = async function", start);
assert.ok(start >= 0 && end > start, "post action handlers remain isolated");

const input = { value: "Please keep this comment" };
const responses = [];
const refreshes = [];
const context = {
  console: { error() {} },
  fetch() { return Promise.resolve(responses.shift()); },
  htmx: { trigger(_target, event) { refreshes.push(event); } },
  document: { getElementById() { return input; } },
  window: {},
};
context.window.window = context.window;
vm.runInNewContext(source.slice(start, end), context);

async function flush() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

(async () => {
  responses.push({ ok: false, status: 500 });
  context.window.commentPost("post-1");
  await flush();
  assert.equal(input.value, "Please keep this comment", "failed comment submission preserves the draft");
  assert.equal(refreshes.length, 0, "failed comment does not trigger a feed refresh");

  responses.push({ ok: true, status: 201 });
  context.window.commentPost("post-1");
  await flush();
  assert.equal(input.value, "", "confirmed comment clears the draft");
  assert.deepEqual(refreshes, ["refresh"]);

  responses.push({ ok: false, status: 403 });
  context.window.likePost("post-1");
  await flush();
  assert.deepEqual(refreshes, ["refresh"], "failed like does not report success via refresh");
  console.log("issue 4775 Social post action HTTP handling: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
