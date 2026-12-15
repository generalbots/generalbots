#!/usr/bin/env node
"use strict";

/*
 * #4038 — a repeated Submit must not post the same overtime request twice.
 *
 * Runs botui/ui/suite/timeclock/timeclock.js in a deterministic DOM/fetch
 * double. The overtime endpoint is intercepted, so the counts are client
 * requests only; no server or database is involved.
 *
 * Covered:
 *   - two submit events and a click after Enter produce one in-flight request;
 *   - the submit button/dialog expose the pending state without moving focus;
 *   - an invalid form sends nothing and keeps every value;
 *   - a 4xx refusal keeps the values and allows a corrected submission;
 *   - a lost reply shows no success, sends nothing again and blocks the same
 *     snapshot until something changes (the server has no idempotency key);
 *   - closing and reopening while pending still reuses the one request;
 *   - after a confirmed success a deliberately new request works.
 *
 * Run: node botui/ui/suite/tests/issue_4038_timeclock_submit_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SOURCE = path.join(__dirname, "../timeclock/timeclock.js");

function node(id) {
  return {
    id: id || "",
    listeners: {},
    attrs: {},
    textContent: "",
    hidden: false,
    isConnected: true,
    focused: false,
    classList: { toggle() {} },
    addEventListener(type, handler) { this.listeners[type] = handler; },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    focus() { this.focused = true; },
    click() { this.listeners.click({ target: this, preventDefault() {} }); },
  };
}

function makeWorld() {
  const modal = node("tc-ot-modal");
  const form = node("tc-ot-form");
  const submit = node("submit");
  const open = node("tc-ot-open");
  const cancel = node("tc-ot-cancel");
  const status = node("tc-ot-status");
  const pageStatus = node("tc-status");
  const fields = {
    employee_id: "Employee A",
    date: "2026-08-10",
    hours: "1",
    reason: "First request",
  };
  form.elements = Object.keys(fields).map((name) => ({ name, value: fields[name] }));
  form.valid = true;
  form.resetCount = 0;
  form.reportValidity = () => form.valid;
  form.querySelector = (selector) => (selector === 'button[type="submit"]' ? submit : null);
  form.closest = (selector) => (selector === ".tc-modal" ? modal : null);
  form.reset = () => {
    form.resetCount += 1;
    form.elements.forEach((el) => { el.value = ""; });
  };
  modal.querySelector = () => null;
  const nodes = {
    "tc-ot-open": open,
    "tc-ot-cancel": cancel,
    "tc-ot-form": form,
    "tc-ot-modal": modal,
    "tc-ot-status": status,
    "tc-status": pageStatus,
  };
  const requests = [];
  const htmx = { triggers: 0, trigger() { htmx.triggers += 1; } };
  const context = {
    window: {
      htmx,
      gbT(key, fallback, parameters) {
        return String(fallback == null ? key : fallback)
          .replace(/\{(\w+)\}/g, (_, name) => String((parameters || {})[name]));
      },
    },
    document: {
      body: node("body"),
      addEventListener() {},
      getElementById(id) { return nodes[id] || null; },
    },
    setInterval() {},
    fetch(url, options) {
      return new Promise((resolve, reject) => {
        requests.push({ url, body: JSON.parse(options.body), resolve, reject });
      });
    },
  };
  vm.runInNewContext(fs.readFileSync(SOURCE, "utf8"), context, { filename: "timeclock.js" });
  return { modal, form, submit, open, cancel, status, pageStatus, requests, htmx };
}

const settle = async () => {
  for (let i = 0; i < 6; i += 1) await new Promise((resolve) => setImmediate(resolve));
};
const submitForm = (world) => world.form.listeners.submit({ currentTarget: world.form, preventDefault() {} });
const field = (world, name) => world.form.elements.find((el) => el.name === name);
const dialogText = (world) => world.status.textContent;
const pageText = (world) => world.pageStatus.textContent;

async function coalescesRepeatedSubmit() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  submitForm(world);
  assert.equal(world.requests.length, 1, "two submit events send one request");
  assert.equal(world.submit.attrs["aria-disabled"], "true", "submit is marked busy");
  assert.equal(world.form.attrs["aria-busy"], "true", "dialog is marked busy");
  assert.match(dialogText(world), /Sending the overtime request/, "progress is visible in the dialog");
  assert.equal(world.open.focused, false, "progress does not move focus to the page");
  const body = world.requests[0].body;
  assert.deepEqual(Object.keys(body).sort(), ["client_offset_minutes", "client_timezone", "date", "employee_id", "hours", "reason"]);
  assert.equal(body.employee_id, "Employee A");
  assert.equal(body.reason, "First request");
}

async function clickAfterEnterSendsOnce() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  world.form.listeners.submit({ target: world.form, currentTarget: world.form, preventDefault() {} });
  assert.equal(world.requests.length, 1, "Enter then click sends one request");
  assert.equal(world.submit.attrs["aria-disabled"], "true");
}

async function invalidFormKeepsValues() {
  const world = makeWorld();
  world.form.valid = false;
  world.open.click();
  submitForm(world);
  await settle();
  assert.equal(world.requests.length, 0, "invalid form sends nothing");
  assert.equal(field(world, "employee_id").value, "Employee A", "employee survives validation");
  assert.equal(field(world, "reason").value, "First request", "reason survives validation");
  assert.equal(world.submit.attrs["aria-disabled"], "false", "no pending state on an invalid form");
}

async function refusalAllowsCorrection() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  world.requests[0].resolve({ ok: false, status: 422, json: async () => ({ error: "Invalid date" }) });
  await settle();
  assert.equal(world.requests.length, 1, "refusal does not resend");
  assert.equal(world.submit.attrs["aria-disabled"], "false", "pending clears after a refusal");
  assert.equal(field(world, "reason").value, "First request", "refused values stay in the form");
  assert.match(dialogText(world), /Invalid date/, "refusal reason is shown");
  field(world, "reason").value = "Corrected request";
  submitForm(world);
  assert.equal(world.requests.length, 2, "a corrected submission is a new request");
}

async function lostReplyIsNotSuccessAndNotResent() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  world.requests[0].reject(new Error("lost reply"));
  await settle();
  assert.equal(world.requests.length, 1, "a lost reply is never retried automatically");
  assert.equal(pageText(world), "", "a lost reply is not reported as success");
  assert.doesNotMatch(pageText(world), /sent/i, "no success copy after an unknown outcome");
  assert.match(dialogText(world), /could not be confirmed/, "unknown outcome explains recovery");
  submitForm(world);
  assert.equal(world.requests.length, 1, "the same snapshot is not resent while unconfirmed");
  field(world, "reason").value = "Different request";
  submitForm(world);
  assert.equal(world.requests.length, 2, "changed values form a new submission");
}

async function pendingSurvivesCloseAndReopen() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  world.cancel.click();
  assert.equal(world.modal.hidden, true, "cancel hides the dialog");
  world.open.click();
  assert.equal(world.modal.hidden, false, "reopen shows the dialog");
  assert.match(dialogText(world), /Sending the overtime request/, "reopen restores the pending message");
  assert.equal(world.submit.attrs["aria-disabled"], "true", "reopen keeps the submit busy");
  submitForm(world);
  assert.equal(world.requests.length, 1, "reopening does not create a second request");
}

async function successThenNewRequest() {
  const world = makeWorld();
  world.open.click();
  submitForm(world);
  world.requests[0].resolve({ ok: true, status: 200, json: async () => ({ ok: true, id: "1" }) });
  await settle();
  assert.equal(world.modal.hidden, true, "confirmed success closes the dialog");
  assert.equal(world.form.resetCount, 1, "confirmed success resets the form");
  assert.match(pageText(world), /Overtime request sent/, "success is reported on the page");
  assert.equal(world.submit.attrs["aria-disabled"], "false", "pending clears after success");
  assert.equal(world.htmx.triggers, 1, "the overtime list refreshes");
  world.open.click();
  field(world, "employee_id").value = "Employee B";
  field(world, "reason").value = "Second request";
  submitForm(world);
  assert.equal(world.requests.length, 2, "a new request after success is sent");
  assert.equal(world.requests[1].body.reason, "Second request");
}

async function main() {
  await coalescesRepeatedSubmit();
  await clickAfterEnterSendsOnce();
  await invalidFormKeepsValues();
  await refusalAllowsCorrection();
  await lostReplyIsNotSuccessAndNotResent();
  await pendingSurvivesCloseAndReopen();
  await successThenNewRequest();
  console.log("issue 4038 — repeated overtime submit stays one request: all checks passed");
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
