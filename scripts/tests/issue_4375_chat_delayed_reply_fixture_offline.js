#!/usr/bin/env node
"use strict";
/*
 * #4375 — deterministic Chat delayed-reply fixture. Verifies the shared JSON
 * contract, seed config, provider wait/chunk timing and runtime coverage.
 * Offline only: no browser, server, model or network.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const fixture = JSON.parse(read("botui/ui/suite/chat/fixtures/sample-chat.json"));

assert.strictEqual(fixture.delay_ms, 1500, "top-level fixture delay stays deterministic");
assert.ok(fixture.delayed_reply && typeof fixture.delayed_reply === "object",
  "fixture declares a delayed_reply block");
assert.strictEqual(fixture.delayed_reply.conversation_key, "status");
assert.strictEqual(fixture.delayed_reply.switch_to_key, "attachment");
assert.strictEqual(fixture.delayed_reply.delay_ms, 1500);
assert.ok(fixture.delayed_reply.note && fixture.delayed_reply.note.includes("delay_ms"));
const keys = fixture.conversations.map((conversation) => conversation.key);
assert.ok(keys.includes(fixture.delayed_reply.conversation_key));
assert.ok(keys.includes(fixture.delayed_reply.switch_to_key));
assert.ok(fixture.conversations.length >= 2, "two seeded conversations support switching");

const seed = read("botserver/crates/botsampledata/src/db/seed_chat.rs");
assert.ok(seed.includes('fixture()["delayed_reply"]["delay_ms"]'), "seed reads delayed_reply delay");
assert.ok(seed.includes("(\"chat-fixture-delay-ms\", chat_fixture_delay_ms())"));
assert.ok(seed.includes('assert_eq!(chat_fixture_delay_ms(), "1500")'));
assert.ok(seed.includes("ON CONFLICT (id) DO NOTHING"));

const provider = read("botserver/src/llm/sample_chat_fixture.rs");
assert.ok(provider.includes("let delay_ms = self.effective_delay_ms(&messages);"),
  "provider resolves the deterministic per-turn delay");
assert.ok(provider.includes("tokio::time::sleep(Duration::from_millis(delay_ms))"),
  "provider waits the deterministic delay before streaming");
assert.ok(provider.includes('directive("delay")'),
  "provider supports the explicit fixture delay directive");
assert.ok(provider.includes("chunk_delay_ms: if delay_ms > 0 { 35 } else { 0 }"),
  "provider uses a deterministic chunk cadence");
assert.ok(provider.includes("sample-chat.json"));
assert.strictEqual(fixture.directives.delay, "[fixture:delay]",
  "fixture declares the explicit delay directive");

const runtime = read("botui/ui/suite/tests/issue_4734_chat_fixture_runtime_offline.js");
for (const marker of [
  "delayed reply for A",
  "delayed reply rendered in the first conversation",
  "second conversation transcript stays untouched",
  "retry adds no duplicate accepted turn",
  "testTwoConversationsDelayedReplyAndRetry",
]) {
  assert.ok(runtime.includes(marker), "Chat runtime test misses " + marker);
}

const doc = read("botbook/src/07-user-interface/apps/chat.md");
for (const marker of [
  "Delayed-reply fixture",
  "delayed_reply",
  "chat-fixture-delay-ms=1500",
  "35 ms",
  "issue_4375_chat_delayed_reply_fixture_offline.js",
]) {
  assert.ok(doc.includes(marker), "Chat docs miss " + marker);
}
const uat = read("UAT.md");
assert.ok(uat.includes("issue_4375_chat_delayed_reply_fixture_offline.js"));

console.log("issue 4375 Chat delayed-reply fixture: PASS");
