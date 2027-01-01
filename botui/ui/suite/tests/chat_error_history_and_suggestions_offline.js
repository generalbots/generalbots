#!/usr/bin/env node
"use strict";
/* #4734 / #4375 — failed assistant replies stay in history after reload, the
 * default suggestions are localized catalogue keys, and the sample fixture
 * exposes deterministic delay/retry/auth directives.
 *
 * Offline source/runtime checks only: no server, database, browser or model.
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const streamErrors = read("botserver/src/core/bot/pipeline/llm/stream_errors.rs");
assert.match(streamErrors, /fn persist_error_reply\(/, "error replies have a persistence helper");
assert.match(streamErrors, /send_classified_error_with[\s\S]*persist_error_reply\(identity, &msg\)/,
  "classified provider errors are persisted before the frame is sent");
assert.match(streamErrors, /send_refusal_error[\s\S]*persist_error_reply\(identity, &refusal\.message\)/,
  "refusal errors are persisted too");
assert.match(streamErrors, /save_message\(identity\.session_id, identity\.user_id, 2, content, 2\)/,
  "persistence uses the assistant role in session history");

const turn = read("botserver/src/core/bot/ws/stream/turn.rs");
assert.match(turn, /turn LLM error reply persistence failed/,
  "the legacy streaming turn path persists its classified error reply");
assert.match(turn, /errored: true/, "streaming turn marks an error so an empty final answer is not saved");
const wsStream = read("botserver/src/core/bot/ws/stream.rs");
assert.match(wsStream, /provider error reply persistence failed/,
  "provider resolution errors are persisted");
assert.match(wsStream, /if result\.errored \{/, "errored turns skip the empty final frame/persist");
const runTask = read("botserver/src/core/bot/ws/session/run_task.rs");
assert.match(runTask, /terminal error reply not persisted/,
  "terminal pipeline error frames are persisted");

const frames = read("botserver/src/core/bot/ws/stream/frames.rs");
assert.match(frames, /llm_error_content/);
assert.match(frames, /locale_for_user_pool/, "streaming error frames use the user's locale");
assert.match(frames, /code\.i18n_key\(\)/, "classified errors render their localized catalogue key");
const classify = read("botserver/src/core/bot/pipeline/llm/error_classify.rs");
assert.match(classify, /pub fn i18n_key\(self\)/, "error codes share one catalogue mapping");
assert.match(classify, /wrapped_401/, "provider 401 wrapped by retries stays ModelAuth");
const streamErrorsKey = streamErrors.indexOf("code.i18n_key()");
const classifyAuthReturn = classify.indexOf("return LlmErrorCode::ModelAuth;");
const classifyTransportReturn = classify.indexOf("return LlmErrorCode::ModelUnreachable;");
assert.ok(classifyAuthReturn > 0 && classifyTransportReturn > classifyAuthReturn,
  "HTTP 401 classification precedes generic transport wording");
assert.ok(streamErrorsKey > 0);

const startBas = read("bottemplates/bots/core/default.gbai/default.gbdialog/start.bas");
assert.ok(startBas.includes('ADD_SUGGESTION "bot-suggest-check-weather"'),
  "default suggestion uses a localized catalogue key");
assert.ok(startBas.includes('ADD_SUGGESTION "bot-suggest-create-a-pdf-that-says-this-works"'),
  "default PDF suggestion uses a localized catalogue key");
assert.ok(!startBas.includes('ADD_SUGGESTION "Check weather"'), "no static English default remains");
assert.ok(!startBas.includes("Create a PDF that says"), "no static English default remains");
for (const locale of LOCALES) {
  const catalog = read(`botlib/locales/${locale}/bot-templates.ftl`);
  for (const key of ["bot-suggest-check-weather", "bot-suggest-create-a-pdf-that-says-this-works"]) {
    const match = catalog.match(new RegExp(`^${key}\\s*=\\s*(.+)$`, "m"));
    assert.ok(match && match[1].trim(), `${locale} defines ${key}`);
    if (locale !== "en") {
      const english = locale === "en" ? "" : read("botlib/locales/en/bot-templates.ftl")
        .match(new RegExp(`^${key}\\s*=\\s*(.+)$`, "m"))[1].trim();
      assert.notEqual(match[1].trim(), english, `${locale} translates ${key}`);
    }
  }
  const chatCatalog = read(`botlib/locales/${locale}/ui-chat.ftl`);
  for (const key of [
    "chat-fixture-suggestion-notes",
    "chat-fixture-suggestion-tool",
    "chat-fixture-tool-description",
  ]) {
    assert.ok(new RegExp(`^${key}\\s*=`, "m").test(chatCatalog), `${locale} defines ${key}`);
  }
  const errors = read(`botlib/locales/${locale}/errors.ftl`);
  assert.ok(/^error-model-auth\s*=/m.test(errors), `${locale} localizes provider 401 errors`);
}

const fixture = JSON.parse(read("botui/ui/suite/chat/fixtures/sample-chat.json"));
assert.equal(fixture.delay_ms, 1500, "sample fixture has a deterministic delay");
assert.equal(fixture.directives.tool, "[fixture:tool]");
assert.equal(fixture.directives.error, "[fixture:error]");
assert.equal(fixture.directives.auth, "[fixture:401]");
assert.equal(fixture.directives.delay, "[fixture:delay]");
assert.equal(fixture.directives.retry, "[fixture:retry]");
const provider = read("botserver/src/llm/sample_chat_fixture.rs");
for (const marker of [
  "pub fn fixture_delay_ms()",
  "effective_delay_ms",
  "retry_is_first_attempt",
  "fixture_retry:",
  "HTTP 401 Unauthorized",
  "botui/ui/suite/chat/fixtures/sample-chat.json",
]) {
  assert.ok(provider.includes(marker), `sample fixture provider misses ${marker}`);
}
const providerTests = read("botserver/src/llm/sample_chat_fixture_tests.rs");
assert.ok(providerTests.includes("retry_directive_fails_first_attempt_and_succeeds_on_retry"));
assert.ok(providerTests.includes("auth_directive_classifies_as_localizable_model_auth"));

console.log("Chat error history persistence, localized defaults and fixture directives: PASS");
