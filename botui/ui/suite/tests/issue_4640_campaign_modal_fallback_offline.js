#!/usr/bin/env node
"use strict";

/*
 * #4640 — Campaigns is served both in the desktop shell and as a standalone
 * fragment. GBModal comes from the shell; standalone must load gb-modal.js and
 * every campaign action must tolerate a missing GBModal without throwing
 * ReferenceError (previously Add recipients failed at 05_actions.js).
 * Run: node botui/ui/suite/tests/issue_4640_campaign_modal_fallback_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/campaigns/campaigns.html");
const actions = read("botui/ui/suite/js/campaigns/05_actions.js");
const media = read("botui/ui/suite/js/campaigns/07_media.js");

assert.ok(html.indexOf('/suite/js/gb-modal.js') !== -1, "campaigns.html loads gb-modal.js");
assert.ok(html.indexOf('/suite/js/gb-modal.js') < html.indexOf('/suite/js/campaigns/05_actions.js'),
  "gb-modal.js loads before Campaigns action modules");
assert.ok(!/(?<!window\.)\bGBModal\.(prompt|confirm|alert)\s*\(/.test(actions), "05_actions has no bare GBModal call");
assert.ok(!/(?<!window\.)\bGBModal\.(prompt|confirm|alert)\s*\(/.test(media), "07_media has no bare GBModal call");
assert.ok(actions.includes("function campaignsPrompt("), "05_actions defines campaignsPrompt fallback");
assert.ok(actions.includes("function campaignsConfirm("), "05_actions defines campaignsConfirm fallback");

(async () => {
  let promptText = "";
  const added = [];
  const ctx = {
    console,
    Promise,
    window: null,
    document: {
      getElementById() { return null; },
      createElement() { return { style: {}, className: "", textContent: "", innerHTML: "", classList: { toggle() {} } }; },
      querySelector() { return null; },
    },
  };
  ctx.window = ctx;
  ctx.window.prompt = function (message) { promptText = String(message); return "a@example.com, b@example.com"; };
  ctx.window.CampStudio = {
    actions: {},
    state: {},
    api: {
      async addRecipients(id, payload) { added.push({ id, payload }); return { added: 2, skipped: 0 }; },
    },
    monitor: { load() {} },
  };
  vm.runInNewContext(actions, ctx, { filename: "05_actions.js" });

  await ctx.window.CampStudio.actions.addRecipients("camp%2F1");
  assert.strictEqual(added.length, 1, "addRecipients reaches API without GBModal");
  assert.strictEqual(added[0].id, "camp/1", "campaign id is decoded");
  assert.strictEqual(added[0].payload.emails.join(","), "a@example.com,b@example.com", "emails are split");
  assert.ok(promptText.indexOf("Add recipient") !== -1, "fallback prompt asks for recipient e-mails");

  // Confirmation fallback still runs the callback action.
  let runConfirmed = null;
  ctx.window.CampStudio.actions.runConfirmed = function (id) { runConfirmed = id; };
  ctx.window.confirm = function () { return true; };
  await ctx.window.CampStudio.actions.run("camp-2");
  assert.strictEqual(runConfirmed, "camp-2", "confirm fallback invokes onYes callback");

  console.log("issue 4640 Campaigns GBModal standalone fallback: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
