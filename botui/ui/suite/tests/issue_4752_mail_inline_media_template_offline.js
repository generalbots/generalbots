#!/usr/bin/env node
"use strict";
/* #4752 — a template must preserve a compose draft containing inline media. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let hasInlineMedia = true;
let minimized = 0;
let reset = 0;
const modal = { open: true };
const subject = { value: "" };
const body = {
  textContent: "",
  innerHTML: "<img src=\"data:image/png;base64,AA==\" alt=\"chart\">",
  querySelector() { return hasInlineMedia ? {} : null; },
  focus() {},
  dispatchEvent() {},
};
const fields = {
  "compose-modal": modal,
  "compose-subject": subject,
  "compose-body": body,
};
const button = {
  getAttribute(name) {
    return ({
      "data-template-id": "weekly-summary",
      "data-template-name": "Weekly summary",
      "data-template-subject": "Weekly update",
      "data-template-body": "<p>Template text</p>",
    })[name] || "";
  },
};
const window = {
  GBMailSanitize: { html: value => String(value) },
  GBMailDrafts: { minimize: async () => { minimized++; return { durable: true }; } },
  resetComposeModel() { reset++; },
  Event: function Event() {},
};
const document = {
  getElementById: id => fields[id] || null,
  querySelectorAll: () => [button],
  addEventListener() {},
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../mail/modules/02h_mail_templates.js"), "utf8"), {
  window, document, String, Array, Promise,
});

(async () => {
  await window.useTemplate("weekly-summary");
  assert.strictEqual(minimized, 1, "inline media makes the current composer durable before a template opens");
  assert.strictEqual(reset, 1, "the template opens into a separate compose state");
  assert.strictEqual(subject.value, "Weekly update", "the template still fills its subject");

  body.innerHTML = "<p><br></p>";
  body.textContent = "";
  subject.value = "";
  hasInlineMedia = false;
  await window.useTemplate("weekly-summary");
  assert.strictEqual(minimized, 1, "an empty editor placeholder does not count as draft work");
  console.log("issue 4752 mail inline-media template guard: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
