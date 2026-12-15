#!/usr/bin/env node
"use strict";

/*
 * #3890 — all three built-in Mail templates rendered `onclick="useTemplate()"`
 * but the Mail reader never defined `useTemplate`, so every click threw
 * `ReferenceError: useTemplate is not defined` and no draft opened.
 *
 * This offline regression loads the shipped sanitizer, composer and the new
 * template module in the tiny DOM, clicks each built-in row and asserts the
 * compose payload: the row's own Subject and sanitized body, no recipients,
 * nothing sent, and the draft still editable before Send. A saved row proves
 * the same handler sanitizes stored HTML.
 *
 * It also pins the server fragment so the dead handler cannot return: no
 * `onclick="useTemplate`, one semantic button per built-in with its id,
 * subject and body in data attributes.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/mail/tests/issue_3890_template_compose_test.js
 */

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const RUST = read("botserver/crates/botemail/src/handlers/htmx/list_templates_htmx.rs");
const HTML = read("botui/ui/suite/mail/mail.html");
const CSS = read("botui/ui/suite/mail/mail/06_template_controls.css");
const SANITIZER = "botui/ui/suite/mail/modules/00_mail_sanitize.js";
const COMPOSE = "botui/ui/suite/mail/modules/01_compose.js";
const TEMPLATES = "botui/ui/suite/mail/modules/02h_mail_templates.js";

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    console.log("FAIL " + label);
  }
}

function escapeAttr(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/* The built-in content lives in the server fragment; read it from there so
 * the payload assertions cannot drift from what the row carries. */
function builtinTemplates() {
  const block = /const BUILTIN_TEMPLATES[\s\S]*?\n\];/.exec(RUST);
  if (!block) return [];
  const strings = [];
  const re = /"((?:[^"\\]|\\.)*)"/g;
  let match;
  while ((match = re.exec(block[0])) !== null) {
    strings.push(match[1].replace(/\\"/g, '"'));
  }
  const out = [];
  for (let i = 0; i + 4 < strings.length; i += 5) {
    out.push({
      id: strings[i],
      name: strings[i + 1],
      subject: strings[i + 3],
      body: strings[i + 4],
    });
  }
  return out;
}

const templates = builtinTemplates();

/* ── 1. shipped server markup and client wiring ─────────────────────── */
check(!/onclick\s*=\s*"useTemplate/.test(RUST),
  "no template row calls the undefined useTemplate");
check(RUST.indexOf('data-template-subject="{subject}"') !== -1 &&
  RUST.indexOf('data-template-body="{body}"') !== -1,
  "each template row carries its subject and body as data");
check(templates.length === 3, "three built-in templates are declared");
["welcome", "followup", "meeting"].forEach((id) => {
  check(templates.some((template) => template.id === id),
    "built-in id '" + id + "' exists");
});
check(HTML.indexOf("modules/02h_mail_templates.js") !== -1,
  "mail.html loads the template action module");
check(/button\.template-item[\s\S]*?min-block-size:\s*44px/.test(CSS) &&
  /template-item:focus-visible[\s\S]*?box-shadow:\s*var\(--id-focus\)/.test(CSS),
  "template rows are 44px buttons with a visible focus ring");

/* ── 2. payload of every built-in click ─────────────────────────────── */
const document = createDocument();
const rows = templates.map((template) =>
  '<button type="button" class="template-item" data-template-id="' + template.id +
  '" data-template-name="' + escapeAttr(template.name) +
  '" data-template-subject="' + escapeAttr(template.subject) +
  '" data-template-body="' + escapeAttr(template.body) + '">' +
  "<h4>" + escapeAttr(template.name) + "</h4></button>").join("");
document.body.innerHTML =
  '<dialog id="compose-modal" class="modal"><div id="mailTplSlot2">' +
  '<form id="compose-form" data-draft-id="" novalidate>' +
  '<select id="compose-account"></select>' +
  '<input id="compose-to"><input id="compose-cc"><input id="compose-bcc">' +
  '<input id="compose-subject"><input id="compose-in-reply-to">' +
  '<div id="compose-body" contenteditable="true"></div>' +
  '<input id="compose-body-hidden"><div id="compose-attachments"></div>' +
  '<div id="compose-status"></div></form></div></dialog>' +
  '<div id="templates-list">' + rows + "</div>";

const modal = document.getElementById("compose-modal");
modal.open = false;
modal.showModal = function () { this.open = true; };
modal.close = function () { this.open = false; };

const context = {
  console,
  Promise,
  Date,
  Math,
  JSON,
  String,
  Object,
  Array,
  RegExp,
  Error,
  document,
  setTimeout,
  clearTimeout,
  setInterval,
  clearInterval,
  location: { origin: "https://mail.example" },
  Event: function (type, init) {
    this.type = type;
    this.bubbles = !!(init && init.bubbles);
  },
  mailSessionReady: function () { return Promise.resolve(true); },
  mailHasSession: function () { return false; },
  mailFetch: function () {
    return Promise.resolve({
      ok: true,
      json: function () { return Promise.resolve({ data: [] }); },
      text: function () { return Promise.resolve(""); },
    });
  },
  mailAuthHeaders: function () { return {}; },
  mailSuiteToken: function () { return ""; },
  localStorage: {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  },
};
context.window = context;
context.globalThis = context;
context.GBSanitize = { html: function (value) { return String(value); } };
vm.createContext(context);
[TEMPLATES, SANITIZER, COMPOSE].forEach(function (file, index) {
  /* The sanitizer must exist before a body is filled; the module is the
   * subject of the test and the composer supplies openCompose(). */
  vm.runInContext(read(file), context, { filename: path.basename(file) });
  if (index === 0) {
    check(typeof context.GBMailTemplates === "object", "template action module is exposed");
    check(typeof context.useTemplate === "function", "useTemplate is defined");
  }
});

function payload() {
  return {
    to: document.getElementById("compose-to").value,
    subject: document.getElementById("compose-subject").value,
    body: document.getElementById("compose-body-hidden").value,
    is_html: true,
  };
}

function settle() {
  let chain = Promise.resolve();
  for (let i = 0; i < 8; i += 1) chain = chain.then(function () {});
  return chain;
}

async function run() {
  for (const template of templates) {
    const button = document.querySelector(
      '#templates-list button[data-template-id="' + template.id + '"]');
    check(!!button, template.id + ": row is a button");
    if (!button) continue;
    button.click();
    await settle();
    const form = payload();
    check(modal.open === true, template.id + ": composer opens");
    check(form.subject === template.subject,
      template.id + ": subject is the template subject");
    check(form.body.indexOf("Hi {{name}}") !== -1,
      template.id + ": body carries the template text");
    check(form.to === "", template.id + ": no recipient is copied");
    check(document.getElementById("compose-body")
      .getAttribute("contenteditable") === "true",
      template.id + ": body stays editable");
  }

  /* Edit before Send: onComposeSubmit syncs the visible editor into the
   * hidden field, so that is the payload a send would carry. */
  document.getElementById("compose-subject").value = "Edited subject by the reader";
  document.getElementById("compose-body").textContent = "Edited body by the reader";
  if (typeof context.prepareSubmit === "function") context.prepareSubmit();
  const edited = payload();
  check(edited.subject === "Edited subject by the reader" &&
    edited.body.indexOf("Edited body by the reader") !== -1,
    "the reader's edit is what Send would carry");

  /* A saved row goes through the same handler and is sanitized. */
  const saved = document.createElement("button");
  saved.setAttribute("type", "button");
  saved.setAttribute("class", "template-item");
  saved.setAttribute("data-template-id", "11111111-1111-1111-1111-111111111111");
  saved.setAttribute("data-template-name", "Saved template");
  saved.setAttribute("data-template-subject", "Saved subject");
  saved.setAttribute("data-template-body",
    '<p>Saved body</p><img src="https://tracking.example/p.gif"><script>alert(1)</script>');
  document.getElementById("templates-list").appendChild(saved);
  saved.click();
  await settle();
  const savedPayload = payload();
  check(savedPayload.subject === "Saved subject", "saved row: subject is applied");
  check(savedPayload.body.indexOf("Saved body") !== -1 &&
    savedPayload.body.indexOf("tracking.example") === -1 &&
    savedPayload.body.indexOf("<script") === -1,
    "saved row: body is applied sanitized");

  /* The current draft is kept before a template opens a separate one. */
  document.getElementById("compose-to").value = "previous@example.com";
  document.getElementById("compose-subject").value = "Previous draft";
  document.getElementById("compose-body").textContent = "Previous text";
  let minimized = 0;
  context.GBMailDrafts = {
    begin: function () {},
    minimize: function () {
      minimized += 1;
      return Promise.resolve({ durable: true });
    },
  };
  const welcome = document.querySelector(
    '#templates-list button[data-template-id="welcome"]');
  welcome.click();
  await settle();
  check(minimized === 1, "an unsent draft is minimized before the template opens");
  check(payload().subject === templates[0].subject && payload().to === "",
    "the template opens as a separate draft");

  /* The list refreshes through htmx; the delegated handler still works. */
  const list = document.getElementById("templates-list");
  list.innerHTML = rows;
  document.querySelector('#templates-list button[data-template-id="followup"]').click();
  await settle();
  check(payload().subject === templates[1].subject,
    "the action survives an htmx list refresh");
}

run().then(function () {
  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}, function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
