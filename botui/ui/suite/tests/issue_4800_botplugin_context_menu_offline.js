#!/usr/bin/env node
"use strict";

/*
 * #4800 — BotPlugin context-menu Grammar/Translate action matrix.
 * Verifies APP_ACTIONS alignment, buildRequest for docs/sheets/slides and the
 * background service-worker result/error envelopes.
 * Run: node botui/ui/suite/tests/issue_4800_botplugin_context_menu_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));

const coreContext = vm.createContext({
  URL, URLSearchParams, console, globalThis: null
});
coreContext.globalThis = coreContext;
vm.runInContext(read("botplugin/office/00_core.js"), coreContext);
const GBOffice = coreContext.GBOffice;

for (const app of ["docs", "sheets", "slides"]) {
  const listed = GBOffice.actionsFor(app);
  for (const actionId of ["grammar", "translate"]) {
    assert.ok(listed.includes(actionId), `${app} action list includes ${actionId}`);
    const built = GBOffice.buildRequest(app, actionId, { text: "helo wrld" }, {
      targetLanguage: "Portuguese"
    });
    assert.strictEqual(built.ok, true, `${app}/${actionId} buildRequest ok`);
    if (app === "docs") assert.strictEqual(built.payload.action, actionId);
    else assert.match(built.payload.command, actionId === "grammar" ? /grammar/i : /Portuguese/);
  }
}

const storedSettings = {
  serverUrl: "https://api.example.test/",
  authToken: "test-token-4800",
  officeTargetLanguage: "Portuguese"
};
const listeners = {};
const fetchCalls = [];
const sentTabs = [];
const notifications = [];
let nextFetch = async () => ({
  ok: true,
  status: 200,
  json: async () => ({ response: "AI result" })
});
const chromeStub = {
  runtime: {
    lastError: null,
    onInstalled: { addListener() {} },
    onMessage: { addListener(fn) { listeners.onMessage = fn; } }
  },
  tabs: {
    onUpdated: { addListener() {} },
    query: async () => [],
    sendMessage: async (id, msg) => {
      sentTabs.push({ id, msg });
      return { success: true };
    }
  },
  contextMenus: {
    create() {},
    onClicked: { addListener(fn) { listeners.onClicked = fn; } }
  },
  storage: {
    sync: {
      get: async (defaults) => Object.assign({}, defaults || {}, storedSettings),
      set: async () => {}
    }
  },
  notifications: { create(options) { notifications.push(options); } },
  alarms: { create() {}, onAlarm: { addListener() {} } }
};
const bgContext = vm.createContext({
  URL,
  URLSearchParams,
  chrome: chromeStub,
  console: { log() {}, warn() {}, error() {} },
  fetch: (url, options) => {
    fetchCalls.push({ url, options });
    return nextFetch(url, options);
  },
  setTimeout,
  clearTimeout,
  AbortController,
  globalThis: null
});
bgContext.globalThis = bgContext;
for (const file of [
  "botplugin/office/00_core.js",
  "botplugin/office/background.js",
  "botplugin/background.js"
]) {
  vm.runInContext(read(file), bgContext);
}
assert.ok(listeners.onMessage && listeners.onClicked, "background listeners registered");

const appTabs = [
  {
    app: "docs",
    url: "https://docs.google.com/document/d/d1/edit",
    endpoint: "https://api.example.test/api/docs/ai",
    expect: (body, actionId) => assert.strictEqual(body.action, actionId)
  },
  {
    app: "sheets",
    url: "https://docs.google.com/spreadsheets/d/s1/edit#gid=0",
    endpoint: "https://api.example.test/api/sheet/ai",
    expect: (body, actionId) => assert.match(
      body.command, actionId === "grammar" ? /grammar/i : /Portuguese/)
  },
  {
    app: "slides",
    url: "https://docs.google.com/presentation/d/p1/edit",
    endpoint: "https://api.example.test/api/slides/ai",
    expect: (body, actionId) => assert.match(
      body.command, actionId === "grammar" ? /grammar/i : /Portuguese/)
  }
];

(async () => {
  let tabId = 100;
  for (const spec of appTabs) {
    for (const [menuItemId, actionId] of [
      ["gb-correct-grammar", "grammar"],
      ["gb-translate", "translate"]
    ]) {
      const fetchesBefore = fetchCalls.length;
      tabId += 1;
      await listeners.onClicked(
        { menuItemId, selectionText: "helo wrld" },
        { id: tabId, url: spec.url }
      );
      assert.strictEqual(fetchCalls.length, fetchesBefore + 1,
        `${spec.app}/${menuItemId} sends one request`);
      const call = fetchCalls[fetchCalls.length - 1];
      assert.strictEqual(call.url, spec.endpoint, `${spec.app}/${menuItemId} endpoint`);
      assert.strictEqual(call.options.headers.Authorization, "Bearer test-token-4800");
      assert.strictEqual(call.options.credentials, "omit");
      const body = JSON.parse(call.options.body);
      spec.expect(body, actionId);
      const message = sentTabs[sentTabs.length - 1];
      assert.strictEqual(message.id, tabId);
      assert.strictEqual(message.msg.action, "gbOfficeShowResult");
      assert.strictEqual(message.msg.actionId, actionId);
      assert.strictEqual(message.msg.text, "AI result");
    }
  }

  // 503 ai_unavailable produces a localized error envelope for every app.
  nextFetch = async () => ({
    ok: false,
    status: 503,
    json: async () => ({ error: "ai_unavailable", reason: "not_configured" })
  });
  for (const spec of appTabs) {
    for (const [menuItemId, actionId] of [
      ["gb-correct-grammar", "grammar"],
      ["gb-translate", "translate"]
    ]) {
      tabId += 1;
      await listeners.onClicked(
        { menuItemId, selectionText: "secret document text" },
        { id: tabId, url: spec.url }
      );
      const message = sentTabs[sentTabs.length - 1];
      assert.strictEqual(message.id, tabId);
      assert.strictEqual(message.msg.action, "gbOfficeShowError");
      assert.strictEqual(message.msg.key, "office-status-ai-unavailable");
      assert.strictEqual(message.msg.text, undefined);
      assert.ok(!JSON.stringify(message).includes("secret document text"));
    }
  }

  // Suite Sheets/Slides route same-origin with cookies and no stored token.
  nextFetch = async () => ({
    ok: true,
    status: 200,
    json: async () => ({ response: "Suite result" })
  });
  for (const [url, endpoint] of [
    ["http://localhost:3000/suite/sheet/sheet.html", "http://localhost:3000/api/sheet/ai"],
    ["http://localhost:3000/suite/slides/slides.html", "http://localhost:3000/api/slides/ai"]
  ]) {
    for (const [menuItemId, actionId] of [
      ["gb-correct-grammar", "grammar"],
      ["gb-translate", "translate"]
    ]) {
      tabId += 1;
      await listeners.onClicked(
        { menuItemId, selectionText: "Suite text" },
        { id: tabId, url }
      );
      const call = fetchCalls[fetchCalls.length - 1];
      assert.strictEqual(call.url, endpoint);
      assert.strictEqual(call.options.credentials, "include");
      assert.ok(!call.options.headers.Authorization);
      const message = sentTabs[sentTabs.length - 1];
      assert.strictEqual(message.msg.action, "gbOfficeShowResult");
      assert.strictEqual(message.msg.actionId, actionId);
    }
  }

  assert.strictEqual(notifications.length, 0, "context-menu office flow needs no notifications");
  assert.ok(plain(sentTabs).length > 0);
  console.log("issue 4800 BotPlugin context-menu action matrix: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
