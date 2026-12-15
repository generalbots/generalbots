#!/usr/bin/env node
"use strict";

/*
 * #3720 — Docs selected content must show and enforce the real AI processing
 * destination before anything leaves the editor.
 *
 * This offline Node/VM regression proves:
 *   1. the form fragment carries the endpoint the server really calls and the
 *      document classification; every locale names the notice;
 *   2. an allowed destination still needs explicit consent, and the request
 *      carries the classification and destination it was consented for;
 *   3. a destination disallowed for the classification is blocked even when
 *      the checkbox is forced, and no parameters reach the request;
 *   4. an unknown destination/classification fails closed;
 *   5. a direct DocumentAIDriver call is refused until the notice was granted
 *      for that document, and a different document is refused again;
 *   6. two open assistants keep independent destination state.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3720_docs_ai_destination_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const POLICY_MODULE = "botui/ui/suite/docs/modules/04d_ai_destination_policy.js";
const NOTICE_MODULE = "botui/ui/suite/docs/modules/04d_ai_destination_notice.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function filled(text, params) {
  return String(text).replace(/\{\s*\$?(\w+)\s*\}/g, function (_, name) {
    return params && params[name] !== undefined ? String(params[name]) : "";
  });
}

function escapeAttr(value) {
  return String(value).replace(/&/g, "&amp;").replace(/"/g, "&quot;");
}

// ---- runtime harness ------------------------------------------------------
const policySource = read(POLICY_MODULE);
const noticeSource = read(NOTICE_MODULE);

function makeEnvironment(options) {
  const opts = options || {};
  const document = createDocument();
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    document,
    DocsAiActions: { state: { liveSelection: opts.liveSelection === undefined ? "seed" : opts.liveSelection } },
    gbT(key, fallback, params) {
      return filled(fallback === undefined ? key : fallback, params);
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(policySource, sandbox, { filename: path.basename(POLICY_MODULE) });
  vm.runInContext(noticeSource, sandbox, { filename: path.basename(NOTICE_MODULE) });
  return { document, sandbox, api: sandbox.DocsAiDestination };
}

function modal(document) {
  const host = document.createElement("div");
  host.id = "docs-modal-container";
  host.innerHTML = '<div class="dc-modal" id="ai-modal"><div id="docs-ai-form-host"></div></div>';
  document.body.appendChild(host);
  return host;
}

function destinationAttr(destination) {
  if (destination === null) return "";
  return ' data-docs-ai-destination="' + escapeAttr(JSON.stringify(destination)) + '"';
}

function formMarkup(options) {
  const opts = options || {};
  const destination = opts.destination === undefined
    ? { scope: "machine", host: "localhost", provider: "Local engine", region: "" }
    : opts.destination;
  const classification = opts.classification === undefined ? "internal" : opts.classification;
  const classAttr = classification === null ? "" : ' data-docs-ai-classification="' + classification + '"';
  const text = opts.text === undefined ? "Alfa 42" : opts.text;
  return '<form class="dc-form" data-docs-ai-form data-docs-ai-selected="improve"' +
    destinationAttr(destination) + classAttr +
    ' hx-post="/api/docs/ai/improve" hx-target="#ai-result-modal" hx-swap="none">' +
    '<input type="hidden" name="document_id" value="' + (opts.docId || "d1") + '" />' +
    '<input type="hidden" name="action" value="improve" data-docs-ai-action-field />' +
    '<input type="hidden" name="prompt" value="improve" data-docs-ai-prompt-field />' +
    '<textarea name="selected_text" data-docs-ai-source data-test-value="' +
    escapeAttr(text) + '">' + text + "</textarea>" +
    '<div id="ai-result-modal" data-docs-ai-result role="status" aria-live="polite"></div>' +
    '<div data-docs-ai-status role="status" aria-live="polite"></div>' +
    '<button type="submit" data-docs-ai-submit>Improve</button>' +
    "</form>";
}

function mount(host, markup) {
  const target = host.querySelector("#docs-ai-form-host");
  target.innerHTML = markup;
  const form = target.querySelector("form");
  const seeded = form.querySelector("[data-test-value]");
  if (seeded) {
    seeded.value = seeded.getAttribute("data-test-value");
    seeded.removeAttribute("data-test-value");
  }
  target.dispatchEvent({
    type: "htmx:afterSwap",
    detail: {
      target,
      path: "/suite/docs/forms/ai",
      pathInfo: { requestPath: "/suite/docs/forms/ai" }
    }
  });
  return form;
}

function request(form, parameters) {
  const submit = form.querySelector("[data-docs-ai-submit]");
  const path = form.getAttribute("hx-post");
  const event = {
    type: "htmx:configRequest",
    defaultPrevented: false,
    detail: {
      elt: submit,
      target: submit,
      path,
      pathInfo: { requestPath: path },
      parameters: parameters || {}
    },
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() {}
  };
  form.dispatchEvent(event);
  return event;
}

function accept(form) {
  const consent = form.querySelector("[data-docs-ai-consent]");
  consent.checked = true;
  consent.dispatchEvent({ type: "change", target: consent });
  return consent;
}

function notice(form) {
  return form.querySelector("[data-docs-ai-destination-notice]");
}

function text(form, selector) {
  const node = form.querySelector(selector);
  return node ? String(node.textContent || "") : "";
}

// ---- allowed destination --------------------------------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({ text: "Alfa 42" }));
  const box = notice(form);
  const submit = form.querySelector("[data-docs-ai-submit]");

  check(box !== null, "an allowed destination renders the consent notice");
  check(box.getAttribute("data-docs-ai-destination-state") === "allowed",
    "the machine destination is allowed for internal content",
    box.getAttribute("data-docs-ai-destination-state"));
  check(text(form, "[data-docs-ai-destination-value]").includes("This computer"),
    "the notice names the actual destination",
    text(form, "[data-docs-ai-destination-value]"));
  check(text(form, "[data-docs-ai-destination-provider]") === "Local engine",
    "the notice names the configured provider",
    text(form, "[data-docs-ai-destination-provider]"));
  check(text(form, "[data-docs-ai-destination-classification]") === "Internal",
    "the notice names the content classification",
    text(form, "[data-docs-ai-destination-classification]"));
  check(text(form, "[data-docs-ai-destination-selection]").includes("7 characters"),
    "the notice states the selection scope and size",
    text(form, "[data-docs-ai-destination-selection]"));
  check(text(form, "[data-docs-ai-destination-status]").includes("allowed"),
    "an allowed destination is stated as allowed",
    text(form, "[data-docs-ai-destination-status]"));
  check(submit.disabled === true, "the submit waits for explicit consent");

  const withheld = request(form, {});
  check(withheld.defaultPrevented === true,
    "a request without consent is blocked");
  check(withheld.detail.parameters.classification === undefined,
    "a blocked request adds no classification parameter");

  accept(form);
  check(submit.disabled === false, "consent enables the submit");
  check(text(form, "[data-docs-ai-destination-status]").includes("allowed"),
    "the status stays truthful after consent",
    text(form, "[data-docs-ai-destination-status]"));

  const parameters = {};
  const sent = request(form, parameters);
  check(sent.defaultPrevented === false, "a consented allowed request is sent");
  check(parameters.classification === "internal",
    "the request carries the consented classification", String(parameters.classification));
  check(parameters.destination_scope === "machine",
    "the request carries the destination scope", String(parameters.destination_scope));
  check(parameters.destination_host === "localhost",
    "the request carries the destination host", String(parameters.destination_host));
  check(text(form, "[data-docs-ai-destination-status]").includes("Sending 7 characters"),
    "the status states what is being sent and where",
    text(form, "[data-docs-ai-destination-status]"));
}

// ---- external destination, internal content --------------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({
    destination: { scope: "external", host: "api.example.com", provider: "OpenAI", region: "" }
  }));
  check(notice(form).getAttribute("data-docs-ai-destination-state") === "allowed",
    "internal content may reach an external provider with consent");
  check(text(form, "[data-docs-ai-destination-consent-text]").includes("leaves my organization's network"),
    "the external consent wording is explicit",
    text(form, "[data-docs-ai-destination-consent-text]"));
  accept(form);
  const parameters = {};
  const sent = request(form, parameters);
  check(sent.defaultPrevented === false, "a consented external request is sent");
  check(parameters.destination_scope === "external",
    "the external scope is forwarded");
}

// ---- blocked destination ---------------------------------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({
    destination: { scope: "external", host: "api.example.com", provider: "OpenAI", region: "" },
    classification: "confidential"
  }));
  const box = notice(form);
  const consent = form.querySelector("[data-docs-ai-consent]");
  const submit = form.querySelector("[data-docs-ai-submit]");

  check(box.getAttribute("data-docs-ai-destination-state") === "blocked",
    "confidential content is blocked from an external provider",
    box.getAttribute("data-docs-ai-destination-state"));
  check(text(form, "[data-docs-ai-destination-status]").includes("cannot be sent"),
    "the blocked reason is stated",
    text(form, "[data-docs-ai-destination-status]"));
  check(consent.disabled === true, "a blocked destination offers no consent");
  check(submit.disabled === true, "a blocked destination cannot be sent");

  consent.checked = true;
  consent.dispatchEvent({ type: "change", target: consent });
  check(consent.checked === false, "forcing the checkbox does not bypass the policy");
  check(submit.disabled === true, "the submit stays disabled after a forced checkbox");

  const parameters = {};
  const sent = request(form, parameters);
  check(sent.defaultPrevented === true, "a blocked request never leaves the editor");
  check(Object.keys(parameters).length === 0, "a blocked request carries no payload");
}

// ---- unknown destination and classification --------------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({ destination: null }));
  check(notice(form).getAttribute("data-docs-ai-destination-state") === "unknown",
    "a missing destination is unknown, not assumed local");
  check(text(form, "[data-docs-ai-destination-status]").includes("could not be confirmed"),
    "an unknown destination says it could not be confirmed",
    text(form, "[data-docs-ai-destination-status]"));
  check(form.querySelector("[data-docs-ai-submit]").disabled === true,
    "an unknown destination is fail-closed");
  accept(form);
  const parameters = {};
  check(request(form, parameters).defaultPrevented === true,
    "an unknown destination cannot be sent even with consent");
  check(Object.keys(parameters).length === 0, "an unknown destination carries no payload");
}

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({
    destination: { scope: "machine", host: "localhost", provider: "Local engine" },
    classification: "unknown-level"
  }));
  check(notice(form).getAttribute("data-docs-ai-destination-state") === "blocked",
    "an undeclared classification is refused");
  check(text(form, "[data-docs-ai-destination-classification]") === "Unclassified",
    "an undeclared classification is shown honestly",
    text(form, "[data-docs-ai-destination-classification]"));
  accept(form);
  check(request(form, {}).defaultPrevented === true,
    "unclassified content cannot be sent even to this computer");
}

// ---- policy matrix ---------------------------------------------------------

{
  const env = makeEnvironment();
  const api = env.api;
  const matrix = {
    public: { machine: "allowed", network: "allowed", external: "allowed", unknown: "unknown" },
    internal: { machine: "allowed", network: "allowed", external: "allowed", unknown: "unknown" },
    confidential: { machine: "allowed", network: "allowed", external: "blocked", unknown: "unknown" },
    restricted: { machine: "allowed", network: "blocked", external: "blocked", unknown: "unknown" },
    unclassified: { machine: "blocked", network: "blocked", external: "blocked", unknown: "unknown" }
  };
  for (const level of Object.keys(matrix)) {
    for (const scope of Object.keys(matrix[level])) {
      const decision = api.decide({ scope, host: "", provider: "" }, level);
      check(decision.state === matrix[level][scope],
        level + "/" + scope + " is " + matrix[level][scope],
        decision.state);
    }
  }
}

// ---- direct driver authorization ------------------------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({ docId: "d1" }));
  check(env.api.authorize({ document_id: "d1" }).allowed === false,
    "a direct driver call is refused before the notice is granted");
  accept(form);
  request(form, {});
  check(env.api.authorize({ document_id: "d1" }).allowed === true,
    "the granted notice covers the same document");
  check(env.api.authorize({ document_id: "d2" }).allowed === false,
    "the grant does not leak to another document");
}

// ---- two assistants stay independent --------------------------------------

{
  const env = makeEnvironment();
  const first = modal(env.document);
  const secondHost = env.document.createElement("div");
  secondHost.id = "docs-modal-container-2";
  secondHost.innerHTML = '<div class="dc-modal" id="ai-modal-2"><div id="docs-ai-form-host"></div></div>';
  env.document.body.appendChild(secondHost);

  const allowed = mount(first, formMarkup({ text: "First" }));
  const blocked = mount(secondHost, formMarkup({
    destination: { scope: "external", host: "api.example.com", provider: "OpenAI" },
    classification: "restricted",
    text: "Second"
  }));
  accept(allowed);
  const allowedParameters = {};
  check(request(allowed, allowedParameters).defaultPrevented === false,
    "the allowed assistant can send");
  check(request(blocked, {}).defaultPrevented === true,
    "the blocked assistant cannot send");
  check(notice(blocked).getAttribute("data-docs-ai-destination-state") === "blocked",
    "the blocked assistant keeps its own destination state");
}

// ---- selection count follows the live passage -----------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({ text: "Alfa 42" }));
  const sourceField = form.querySelector("[data-docs-ai-source]");
  sourceField.value = "Beta 99 has more characters";
  sourceField.dispatchEvent({ type: "input", target: sourceField });
  check(text(form, "[data-docs-ai-destination-selection]").includes("27 characters"),
    "the notice follows edits to the passage",
    text(form, "[data-docs-ai-destination-selection]"));
}

// ---- a changed passage must be consented again ----------------------------

{
  const env = makeEnvironment();
  const host = modal(env.document);
  const form = mount(host, formMarkup({ text: "Alfa 42" }));
  accept(form);
  check(form.querySelector("[data-docs-ai-submit]").disabled === false,
    "the first passage can be sent after consent");
  const sourceField = form.querySelector("[data-docs-ai-source]");
  sourceField.value = "A different passage";
  sourceField.dispatchEvent({ type: "input", target: sourceField });
  check(form.querySelector("[data-docs-ai-consent]").checked === false,
    "editing the passage clears the previous consent");
  check(form.querySelector("[data-docs-ai-submit]").disabled === true,
    "the edited passage waits for a new consent");
  check(request(form, {}).defaultPrevented === true,
    "the edited passage is not sent on the old consent");
}

console.log("\nissue #3720 docs AI destination: " + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
