#!/usr/bin/env node
"use strict";

/*
 * #3839 — Mail Smart Reply used one generic prompt for every message.
 *
 * This Node/VM regression loads the shipped prompt builder and the shipped
 * Mail module in a tiny sandbox. It proves:
 *   1. four unrelated messages are classified as question, scheduling, thanks
 *      and data request, and produce four distinct grounded prompts;
 *   2. each intent has its own explicit fallback suggestions (never the old
 *      "I'll get back to you shortly" promise);
 *   3. a message with no intent is explicitly unavailable and never calls the
 *      server;
 *   4. the client posts the grounded prompt for the opened message, so the two
 *      opposite messages send different request bodies;
 *   5. a failed model call shows the explicitly labelled reply templates, and
 *      quoted history/attachments never reach the prompt.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3839_mail_smart_reply_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const BUILDER = "botui/ui/suite/mail/modules/05a_smart_reply.js";
const MODULE = "botui/ui/suite/mail/modules/05_init_extras.js";

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function textNode(value) {
  return { textContent: value };
}

function view(subject, body) {
  return {
    querySelector(selector) {
      if (selector === "h2") return textNode(subject);
      if (selector === ".mail-body") return textNode(body);
      return null;
    },
    querySelectorAll() {
      return [];
    },
  };
}

function container(subject, body) {
  const pane = view(subject, body);
  return {
    innerHTML: "",
    closest(selector) {
      return selector === ".mail-content-view" ? pane : null;
    },
  };
}

function boot() {
  const containers = Object.create(null);
  const calls = [];
  let response = { ok: true, status: 200, suggestions: ["Grounded suggestion."] };

  const document = {
    readyState: "loading",
    body: { addEventListener() {} },
    addEventListener() {},
    getElementById(id) {
      return containers[id] || null;
    },
    querySelector() {
      return null;
    },
    querySelectorAll() {
      return [];
    },
    createElement() {
      return { dataset: {}, setAttribute() {}, appendChild() {} };
    },
  };
  const window = {
    gbT(key, fallback) {
      return fallback;
    },
    getGBAccessToken() {
      return "";
    },
  };
  const sandbox = {
    window,
    document,
    console: {
      log: console.log,
      debug() {},
      warn: console.warn,
      error: console.error,
    },
    Promise,
    JSON,
    String,
    RegExp,
    Object,
    Array,
    Date,
    URLSearchParams,
    atob(value) {
      return Buffer.from(value, "base64").toString("binary");
    },
    escape: global.escape,
    setTimeout() {
      return 0;
    },
    clearTimeout() {},
    fetch(url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url, body });
      return Promise.resolve({
        ok: response.ok,
        status: response.status,
        json() {
          return Promise.resolve({ suggestions: response.suggestions });
        },
      });
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(read(BUILDER), sandbox, { filename: "05a_smart_reply.js" });
  vm.runInContext(read(MODULE), sandbox, { filename: "05_init_extras.js" });
  return {
    sandbox,
    window,
    containers,
    calls,
    add(id, subject, body) {
      containers["smart-reply-" + id] = container(subject, body);
      return containers["smart-reply-" + id];
    },
    respond(next) {
      response = Object.assign({}, response, next);
    },
  };
}

function settle(rounds) {
  let promise = Promise.resolve();
  for (let i = 0; i < (rounds || 20); i += 1) promise = promise.then(function () {});
  return promise;
}

function pass(label) {
  console.log("PASS " + label);
}

async function main() {
  const env = boot();
  const api = env.window.GBMailSmartReply;
  assert(api, "the prompt builder must register window.GBMailSmartReply");
  assert.strictEqual(typeof api.prepare, "function", "prepare is exposed");
  assert.strictEqual(typeof api.load, "function", "load is exposed");

  const messages = {
    question: {
      subject: "Question about the Q3 numbers",
      body: "Hi Ana, can you explain why the Q3 revenue line is lower than Q2? Thanks.",
    },
    scheduling: {
      subject: "Friday meeting",
      body: "Please confirm Friday at 10:00 for the planning meeting.",
    },
    thanks: {
      subject: "Thanks",
      body: "Thank you for the quick review — much appreciated.",
    },
    data_request: {
      subject: "Q3 report",
      body: "Could you send the Q3 report and the raw figures by Friday?",
    },
  };

  // 1. Four unrelated messages get four distinct intents and prompts.
  const prepared = {};
  Object.keys(messages).forEach((name) => {
    prepared[name] = api.prepare(messages[name]);
    assert.strictEqual(prepared[name].intent, name, name + " intent is detected");
    assert.strictEqual(prepared[name].language, "en", name + " language is detected");
    assert.strictEqual(prepared[name].available, true, name + " is available");
    assert(prepared[name].prompt.length > 200, name + " prompt is substantial");
    assert(prepared[name].prompt.indexOf(messages[name].body.split(" ").slice(-4).join(" ")) !== -1,
      name + " prompt carries the actual message text");
  });
  const prompts = Object.keys(prepared).map((name) => prepared[name].prompt);
  assert.strictEqual(new Set(prompts).size, 4, "the four prompts are distinct");
  assert(prepared.question.prompt.indexOf("Task: Answer the sender's question") !== -1,
    "the question prompt uses the question instruction");
  assert(prepared.scheduling.prompt.indexOf("Task: Respond to the proposed time") !== -1,
    "the scheduling prompt uses the scheduling instruction");
  assert(prepared.thanks.prompt.indexOf("Task: Acknowledge the thanks") !== -1,
    "the thanks prompt uses the thanks instruction");
  assert(prepared.data_request.prompt.indexOf("Task: Name the requested item") !== -1,
    "the data request prompt uses the data instruction");
  Object.keys(prepared).forEach((name) => {
    const wrong = Object.keys(prepared).filter((other) => other !== name);
    wrong.forEach((other) => {
      assert.notStrictEqual(prepared[name].prompt, prepared[other].prompt,
        name + " and " + other + " must not share a prompt");
    });
  });
  pass("four intents produce four grounded, distinct prompts");

  // 2. Each fallback is intent-specific and never a generic promise.
  const fallbackSignatures = {};
  Object.keys(prepared).forEach((name) => {
    const suggestions = prepared[name].suggestions;
    assert.strictEqual(suggestions.length, 3, name + " has three fallback suggestions");
    fallbackSignatures[name] = JSON.stringify(suggestions);
    assert.strictEqual(prepared[name].generic, true, name + " fallback is labelled generic");
    suggestions.forEach((suggestion) => {
      assert(!/get back to you shortly|take a look and follow up/i.test(suggestion),
        name + " fallback is not the old generic promise");
    });
  });
  assert.strictEqual(new Set(Object.values(fallbackSignatures)).size, 4,
    "the four fallback suggestion sets are distinct");
  pass("four distinct fallback suggestion sets, none a generic promise");

  // 3. No intent is explicit and never reaches the model.
  const none = api.prepare({ subject: "Office closure", body: "The office will be closed on the 25th." });
  assert.strictEqual(none.intent, "none", "unclassified message has no intent");
  assert.strictEqual(none.available, false, "unclassified message is unavailable");
  assert.strictEqual(none.reason, "no_intent", "unavailable reason is explicit");
  assert.strictEqual(none.suggestions.length, 0, "unclassified message has no template suggestions");
  assert.strictEqual(none.prompt, "", "unclassified message has no prompt");
  pass("no-intent message falls back explicitly");

  // The prompt must carry the message language, not just the intent.
  const portuguese = api.prepare({
    subject: "Reunião de planejamento",
    body: "Podemos confirmar sexta às 10h?",
  });
  assert.strictEqual(portuguese.intent, "scheduling", "Portuguese scheduling is detected");
  assert.strictEqual(portuguese.language, "pt-BR", "Portuguese is detected");
  assert(portuguese.prompt.indexOf("Portuguese (Brazil)") !== -1,
    "the prompt tells the model to answer in Portuguese");
  pass("prompt carries the detected message language");

  // 4. The client posts the grounded prompt and opposite messages differ.
  env.add("q", messages.question.subject, messages.question.body);
  env.window.loadSmartReplies("q");
  assert(env.containers["smart-reply-q"].innerHTML.indexOf("Preparing suggestions") !== -1,
    "the status region announces progress before the request");
  await settle();
  assert.strictEqual(env.calls.length, 1, "one request for the question");
  assert.strictEqual(env.calls[0].body.email_id, "q", "the email id is preserved");
  assert(env.calls[0].body.context.indexOf("Q3 revenue") !== -1, "the question prompt is grounded");
  const questionContext = env.calls[0].body.context;

  env.add("s", messages.scheduling.subject, messages.scheduling.body);
  env.window.loadSmartReplies("s");
  await settle();
  assert.strictEqual(env.calls.length, 2, "one request for the scheduling message");
  const schedulingContext = env.calls[1].body.context;
  assert(schedulingContext.indexOf("confirm Friday") !== -1, "the scheduling prompt is grounded");
  assert.notStrictEqual(questionContext, schedulingContext, "opposite messages send different prompts");
  pass("the client sends a different grounded prompt per message");

  // 5. A model failure shows the labelled templates, not a fake answer.
  env.add("t", messages.thanks.subject, messages.thanks.body);
  env.respond({ ok: false, status: 503, suggestions: [] });
  env.window.loadSmartReplies("t");
  await settle();
  const thanksHtml = env.containers["smart-reply-t"].innerHTML;
  assert(thanksHtml.indexOf("Reply templates") !== -1, "fallback is labelled Reply templates");
  assert(thanksHtml.indexOf("You&#39;re welcome.") !== -1 || thanksHtml.indexOf("You're welcome.") !== -1,
    "the thanks fallback suggestion is rendered");
  assert(thanksHtml.indexOf("get back to you shortly") === -1, "no generic promise is shown");
  pass("model failure shows explicitly labelled reply templates");

  // 6. A no-intent message is unavailable without a request.
  env.add("n", "Office closure", "The office will be closed on the 25th.");
  const before = env.calls.length;
  env.window.loadSmartReplies("n");
  await settle();
  assert.strictEqual(env.calls.length, before, "no model call for a message with no intent");
  assert(env.containers["smart-reply-n"].innerHTML.indexOf("Smart reply unavailable") !== -1,
    "the no-intent message explains that suggestions are unavailable");
  pass("no-intent message never calls the server");

  // 7. The prompt is bounded and excludes quoted history and attachments.
  const longBody = "Please send the report. " + "Quoted detail. ".repeat(400) +
    "\n> On Monday Ana wrote:\n> old reply\n";
  const bounded = api.prepare({ subject: "Report", body: longBody, attachments: ["secret.xlsx"] });
  assert(bounded.prompt.length < 2600, "the prompt stays bounded");
  assert(bounded.prompt.indexOf("secret.xlsx") === -1, "attachments are excluded");
  assert(bounded.prompt.indexOf("old reply") === -1, "quoted history is excluded");
  pass("prompt is bounded and excludes attachments/quoted history");

  console.log("issue_3839_mail_smart_reply_offline: PASS (" +
    Object.keys(messages).length + " intents, " + prompts.length + " distinct prompts)");
}

main().catch(function (error) {
  console.error("FAIL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
