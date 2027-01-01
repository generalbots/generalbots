#!/usr/bin/env node
"use strict";
/* #4734 — classified local-model errors follow the UI locale, not a stale account locale. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const stream = fs.readFileSync("botui/ui/suite/chat/messages/70_stream.js", "utf8");
const multi = fs.readFileSync("botui/ui/suite/chat/modules/multichat/04_socket.js", "utf8");
const picker = fs.readFileSync("botui/ui/suite/chat/chat-model-picker.js", "utf8");
const handlers = fs.readFileSync("botserver/src/main_module/routes/chat_handlers.rs", "utf8");

const start = stream.indexOf("var GB_CHAT_ERROR_KEYS = {");
const end = stream.indexOf("window.gbLocalizeChatError = gbLocalizeChatError;", start);
assert.ok(start >= 0 && end > start, "chat error localization helper remains available");
assert.match(stream, /function processMessage\(data\) \{\s*data = gbLocalizeChatError\(data\);/,
  "default chat frames localize classified errors before rendering");
assert.match(multi, /data = window\.gbLocalizeChatError\(data\);/,
  "parallel chat tabs localize classified errors before rendering");
assert.match(picker, /\/api\/chat\/models" \+ \(botName \? "\?bot=" \+ encodeURIComponent\(botName\) : ""\)/,
  "model picker sends the bot selector");
assert.match(handlers, /pub bot_name: Option<String>/, "models endpoint accepts bot_name alias");
assert.match(handlers, /query\s*\.bot\s*\.or\(query\.bot_name\)/, "bot selector prefers bot then bot_name");

const ptText = "O modelo local ainda não está pronto. Aguarde um momento e tente novamente.";
const window = {
  gbT(key, fallback) {
    return key === "error-model-not-ready" ? ptText : (key === "error-model-busy" ? "O modelo local está ocupado." : fallback);
  },
};
const context = { window };
vm.runInNewContext(
  stream.slice(start, end) + "\nthis.gbLocalizeChatError = gbLocalizeChatError;",
  context
);

const chinese = {
  error_code: "local_not_ready",
  content: "本地模型尚未就绪。请稍候再试。",
  is_complete: true,
  is_error: true,
};
const localized = context.gbLocalizeChatError(chinese);
assert.equal(localized.content, ptText, "local_not_ready renders the pt-BR catalogue message");
assert.equal(chinese.content, "本地模型尚未就绪。请稍候再试。", "input frame is not mutated");
assert.equal(localized.error_code, "local_not_ready", "classification is preserved");

assert.equal(
  context.gbLocalizeChatError({ error_code: "local_busy", content: "x" }).content,
  "O modelo local está ocupado.",
  "other classified local errors are localized too",
);
const unknown = { error_code: "refusal_custom", content: "conteúdo" };
assert.equal(context.gbLocalizeChatError(unknown).content, "conteúdo", "unclassified content is untouched");
const noCode = { content: "texto normal" };
assert.equal(context.gbLocalizeChatError(noCode).content, "texto normal", "ordinary replies are untouched");

console.log("issue 4734 Chat error localization and model selector: PASS");
