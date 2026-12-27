#!/usr/bin/env node
"use strict";
/* #4725 — selected schedule delivery channels are previewed with provider limits. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const email = { checked: true, dataset: {}, handlers: {}, addEventListener(name, fn) { this.handlers[name] = fn; } };
const sms = { checked: false, dataset: {}, handlers: {}, addEventListener(name, fn) { this.handlers[name] = fn; } };
const preview = { textContent: "" };
const fields = { "auto-f-email": email, "auto-f-sms": sms, "auto-delivery-preview": preview };
const document = {
  readyState: "loading",
  getElementById: (id) => fields[id] || null,
  addEventListener() {}
};
const context = { document, window: {}, console, Intl, Date, Set, Map, Promise };
vm.runInNewContext(fs.readFileSync(path.join(root, "botui/ui/suite/automations/automations-state.js"), "utf8"), context);

context.autoWireDeliveryPreview();
context.autoUpdateDeliveryPreview();
assert.match(preview.textContent, /Selected channels: email/);
assert.match(preview.textContent, /matching providers configured/);

sms.checked = true;
sms.handlers.change();
assert.match(preview.textContent, /email, SMS/);

email.checked = false;
email.handlers.change();
assert.match(preview.textContent, /Selected channels: SMS/);

sms.checked = false;
sms.handlers.change();
assert.match(preview.textContent, /Selected channels: none/);
console.log("issue 4725 delivery preview states: PASS");
