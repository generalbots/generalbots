"use strict";

/*
 * #4039 — an earlier overtime confirmation may not close or reset a form that
 * was opened for another employee. The shipped timeclock.js runs in a Node vm
 * with a small DOM; fetch is a controlled promise, so the pending answer is
 * resolved only after the operator has moved on to a second draft.
 *
 * Covered: background success/refusal/unconfirmed feedback names the employee
 * and date; the newer draft keeps every field; editing a still-open draft is
 * preserved; the same unchanged draft still closes and resets; closing while
 * pending explains that only the form is hidden.
 *
 * Run: node botui/ui/suite/tests/issue_4039_timeclock_overtime_form_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const JS_PATH = path.join(__dirname, "..", "timeclock", "timeclock.js");
const HTML_PATH = path.join(__dirname, "..", "timeclock", "timeclock.html");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = [
  "timeclock-overtime-close-pending",
  "timeclock-overtime-sent-for",
  "timeclock-overtime-refused-for",
  "timeclock-overtime-unconfirmed-for",
];

function node(id) {
  const listeners = {};
  let className = "";
  const element = {
    id: id || "",
    attributes: {},
    children: [],
    listeners,
    textContent: "",
    value: "",
    hidden: false,
    disabled: false,
    isConnected: true,
    focused: false,
    classList: {
      add(name) {
        if (!element.classList.contains(name)) className = (className + " " + name).trim();
      },
      remove(name) {
        className = (" " + className + " ").replace(" " + name + " ", " ").trim();
      },
      contains(name) {
        return (" " + className + " ").indexOf(" " + name + " ") !== -1;
      },
      toggle(name, force) {
        const on = force === undefined ? !element.classList.contains(name) : Boolean(force);
        if (on) element.classList.add(name);
        else element.classList.remove(name);
      },
    },
    setAttribute(name, value) {
      element.attributes[name] = String(value);
    },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(element.attributes, name)
        ? element.attributes[name] : null;
    },
    removeAttribute(name) {
      delete element.attributes[name];
    },
    addEventListener(type, handler) {
      (listeners[type] = listeners[type] || []).push(handler);
    },
    dispatchEvent(event) {
      (listeners[event.type] || []).slice().forEach((handler) => handler(event));
      return true;
    },
    click() {
      element.dispatchEvent({ type: "click", target: element, currentTarget: element });
    },
    focus() {
      element.focused = true;
    },
    closest() {
      return null;
    },
    querySelector() {
      return null;
    },
    appendChild(child) {
      element.children.push(child);
      return child;
    },
    remove() {
      element.isConnected = false;
    },
  };
  Object.defineProperty(element, "className", {
    get() { return className; },
    set(value) { className = String(value); },
  });
  return element;
}

function interpolate(fallback, params) {
  let text = fallback === undefined ? "" : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

function boot() {
  const document = {
    body: node("body"),
    addEventListener() {},
    getElementById(id) { return this.nodes[id] || null; },
    querySelector() { return null; },
  };
  const nodes = {};
  document.nodes = nodes;
  ["tc-status", "tc-ot-status", "tc-ot-background", "tc-ot-modal", "tc-ot-form",
    "tc-ot-open", "tc-ot-cancel"].forEach((id) => { nodes[id] = node(id); });

  const modal = nodes["tc-ot-modal"];
  modal.hidden = true;
  const submitButton = node("submit");
  const form = nodes["tc-ot-form"];
  const fields = [
    { name: "employee_id", value: "", disabled: false },
    { name: "date", value: "", disabled: false },
    { name: "hours", value: "1", disabled: false },
    { name: "reason", value: "", disabled: false },
  ];
  form.elements = fields;
  form.resets = 0;
  form.reset = () => {
    form.resets += 1;
    fields.forEach((field) => { field.value = ""; });
  };
  form.closest = () => modal;
  form.querySelector = (selector) => {
    if (selector === 'button[type="submit"]') return submitButton;
    return null;
  };
  modal.querySelector = () => null;

  const requests = [];
  const triggers = { count: 0 };
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    setInterval() { return 0; },
    clearInterval() {},
    gbFormatDate() { return "Tuesday, 15 December 2026"; },
    gbT(key, fallback, params) { return interpolate(fallback, params); },
    htmx: { trigger() { triggers.count += 1; } },
    GBAppLifecycle: { begin() {}, interval() { return 0; } },
    fetch(url, init) {
      if (String(url).indexOf("/api/hr/employees") !== -1) {
        return new Promise(() => {});
      }
      return new Promise((resolve, reject) => {
        requests.push({
          body: JSON.parse(init.body),
          resolve,
          reject,
        });
      });
    },
  };
  sandbox.window = sandbox;
  vm.runInNewContext(fs.readFileSync(JS_PATH, "utf8"), sandbox, { filename: "timeclock.js" });

  return { document, form, fields, modal, nodes, requests, triggers, sandbox };
}

function field(app, name) {
  return app.fields.filter((entry) => entry.name === name)[0];
}

function fill(app, values) {
  Object.keys(values).forEach((name) => {
    const entry = field(app, name);
    entry.value = values[name];
  });
  app.form.dispatchEvent({ type: "input", target: app.form });
}

function values(app) {
  return {
    employee_id: field(app, "employee_id").value,
    date: field(app, "date").value,
    hours: field(app, "hours").value,
    reason: field(app, "reason").value,
  };
}

function submit(app) {
  app.form.listeners.submit[0]({ currentTarget: app.form, preventDefault() {} });
}

async function settle() {
  for (let i = 0; i < 12; i += 1) await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
}

async function resolveRequest(app, index, status, body) {
  app.requests[index].resolve({
    ok: status >= 200 && status < 300,
    status,
    json: async () => body,
  });
  await settle();
}

async function rejectRequest(app, index, message) {
  app.requests[index].reject(new Error(message));
  await settle();
}

async function anotherDraftKeepsItsFields() {
  const app = boot();
  app.nodes["tc-ot-open"].click();
  assert.equal(app.modal.hidden, false, "Request Overtime opens the dialog");
  fill(app, { employee_id: "employee-a", date: "2026-08-10", reason: "First request" });
  submit(app);
  assert.equal(app.requests.length, 1, "employee A posts one request");
  assert.equal(app.requests[0].body.employee_id, "employee-a");

  app.nodes["tc-ot-cancel"].click();
  assert.equal(app.modal.hidden, true, "Cancel closes the dialog");
  assert.match(app.nodes["tc-status"].textContent, /still being sent/,
    "closing a pending form explains that only the form is hidden");
  assert.match(app.nodes["tc-status"].textContent, /Closing only hid the form/);

  app.nodes["tc-ot-open"].click();
  assert.equal(app.modal.hidden, false, "a fresh dialog opens while A is pending");
  assert.match(app.nodes["tc-ot-status"].textContent, /Sending the overtime request/,
    "the reopened dialog shows that a request is still pending");
  fill(app, { employee_id: "employee-b", date: "2026-08-11", reason: "Second request" });
  submit(app);
  assert.equal(app.requests.length, 1, "B is not posted while A is still pending");

  await resolveRequest(app, 0, 200, { ok: true });
  assert.equal(app.requests.length, 1, "A's confirmation sends nothing for B");
  assert.equal(app.modal.hidden, false, "A's confirmation leaves B's dialog open");
  assert.deepEqual(values(app), {
    employee_id: "employee-b",
    date: "2026-08-11",
    hours: "1",
    reason: "Second request",
  }, "B keeps every field");
  assert.equal(app.form.resets, 0, "B's draft is never reset");
  assert.match(app.nodes["tc-ot-background"].textContent, /employee-a/,
    "the background confirmation names A");
  assert.match(app.nodes["tc-ot-background"].textContent, /2026-08-10/,
    "the background confirmation carries A's date");
  assert.doesNotMatch(app.nodes["tc-ot-background"].textContent, /employee-b/);
  assert.equal(app.nodes["tc-ot-status"].textContent, "", "A's answer clears only the stale pending note");
  assert.ok(app.triggers.count >= 1, "the overtime list is refreshed");

  submit(app);
  assert.equal(app.requests.length, 2, "B can be sent once A has settled");
  assert.equal(app.requests[1].body.employee_id, "employee-b");
  await resolveRequest(app, 1, 200, { ok: true });
  assert.equal(app.modal.hidden, true, "B's own unchanged draft closes on success");
  assert.equal(app.form.resets, 1, "B's own success resets B's form");
  assert.equal(app.nodes["tc-status"].textContent, "Overtime request sent.");
}

async function editingAnOpenDraftIsPreserved() {
  const app = boot();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-c", date: "2026-08-12", reason: "Original reason" });
  submit(app);
  fill(app, { reason: "Edited while pending" });
  await resolveRequest(app, 0, 200, { ok: true });
  assert.equal(app.modal.hidden, false, "an edited draft stays open");
  assert.equal(field(app, "reason").value, "Edited while pending",
    "the edit survives the earlier answer");
  assert.equal(app.form.resets, 0, "the edited draft is not reset");
  assert.match(app.nodes["tc-ot-background"].textContent, /employee-c/);
  assert.match(app.nodes["tc-ot-background"].textContent, /2026-08-12/);
}

async function refusalTargetsTheOlderDraft() {
  const app = boot();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-d", date: "2026-08-13", reason: "Draft D" });
  submit(app);
  app.nodes["tc-ot-cancel"].click();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-e", date: "2026-08-14", reason: "Draft E" });

  await resolveRequest(app, 0, 422, { error: "employee is inactive" });
  assert.equal(app.modal.hidden, false, "a refusal for D leaves E's dialog open");
  assert.equal(field(app, "employee_id").value, "employee-e", "E stays selected");
  assert.equal(field(app, "reason").value, "Draft E", "E keeps its reason");
  assert.match(app.nodes["tc-ot-background"].textContent, /employee-d/,
    "the refusal names the employee it belongs to");
  assert.match(app.nodes["tc-ot-background"].textContent, /2026-08-13/,
    "the refusal carries the date it belongs to");
  assert.match(app.nodes["tc-ot-background"].textContent, /refused/);
  assert.equal(app.nodes["tc-ot-status"].textContent, "");
  assert.equal(app.form.resets, 0);
}

async function unconfirmedDeliveryTargetsTheOlderDraft() {
  const app = boot();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-f", date: "2026-08-15", reason: "Draft F" });
  submit(app);
  app.nodes["tc-ot-cancel"].click();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-g", date: "2026-08-16", reason: "Draft G" });

  await rejectRequest(app, 0, "lost reply");
  assert.equal(app.modal.hidden, false, "an unknown delivery leaves G's dialog open");
  assert.equal(field(app, "reason").value, "Draft G");
  assert.match(app.nodes["tc-ot-background"].textContent, /employee-f/);
  assert.match(app.nodes["tc-ot-background"].textContent, /2026-08-15/);
  assert.match(app.nodes["tc-ot-background"].textContent, /could not be confirmed/);
  assert.equal(app.form.resets, 0);
}

async function sameDraftRefusalStaysInline() {
  const app = boot();
  app.nodes["tc-ot-open"].click();
  fill(app, { employee_id: "employee-h", date: "2026-08-17", reason: "Draft H" });
  submit(app);
  await resolveRequest(app, 0, 422, { error: "employee is inactive" });
  assert.equal(app.modal.hidden, false, "a refusal keeps the unchanged draft open");
  assert.match(app.nodes["tc-ot-status"].textContent, /Could not send the request:/);
  assert.match(app.nodes["tc-ot-status"].textContent, /employee is inactive/);
  assert.equal(field(app, "reason").value, "Draft H");
  assert.equal(app.form.resets, 0);
}

function catalogsCarryTheBackgroundCopy() {
  const js = fs.readFileSync(JS_PATH, "utf8");
  const html = fs.readFileSync(HTML_PATH, "utf8");
  NEW_KEYS.forEach((key) => {
    assert.ok(js.indexOf(key) !== -1, "timeclock.js uses " + key);
    LOCALES.forEach((locale) => {
      const catalog = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "timeclock.ftl"), "utf8");
      const line = catalog.split("\n").filter((entry) => entry.indexOf(key + " = ") === 0)[0];
      assert.ok(line, locale + " catalog carries " + key);
      assert.ok(line.split(" = ")[1].trim().length > 0, locale + " catalog has copy for " + key);
    });
  });
  assert.ok(html.indexOf('id="tc-ot-background"') !== -1, "markup exposes the background status");
  assert.ok(/id="tc-ot-background"[^>]*role="status"[^>]*aria-live="polite"/.test(html),
    "the background status is a live region");
  assert.ok(html.indexOf('id="tc-ot-status"') !== -1, "markup keeps the draft status");
  assert.equal(js.indexOf("alert("), -1, "feedback never uses a blocking alert");
}

async function main() {
  await anotherDraftKeepsItsFields();
  await editingAnOpenDraftIsPreserved();
  await refusalTargetsTheOlderDraft();
  await unconfirmedDeliveryTargetsTheOlderDraft();
  await sameDraftRefusalStaysInline();
  catalogsCarryTheBackgroundCopy();
  console.log("issue #4039 offline: PASS (older overtime answers never clear a newer draft; feedback names employee and date)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
