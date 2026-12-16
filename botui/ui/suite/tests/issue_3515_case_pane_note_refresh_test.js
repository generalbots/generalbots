#!/usr/bin/env node
"use strict";

/*
 * #3515 UAT — the case-pane note editor must post JSON, and a successful
 * Resolve/Reopen/Close must refresh the pane and the list.
 *
 * Regression for the two findings from the production UAT:
 *   1. the note form answered 415 because it posted
 *      `application/x-www-form-urlencoded` to `/api/tickets/:id/comments`;
 *   2. `hx-swap="none"` status actions left `#ticket-detail` and
 *      `#tickets-list-body` stale until a reload.
 *
 * The pane module runs in a `vm` sandbox with a stub DOM, so this checks the
 * real request body and the real htmx targets, not just source text.
 *
 * Run: node botui/ui/suite/tests/issue_3515_case_pane_note_refresh_test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const PANE = "botui/ui/suite/tickets/tickets-pane.js";

function classList() {
  const names = new Set();
  return {
    add(name) { names.add(name); },
    contains(name) { return names.has(name); }
  };
}

class FakeEl {
  constructor(lookup) {
    this.attributes = {};
    this.dataset = {};
    this.value = "";
    this.checked = false;
    this.disabled = false;
    this.textContent = "";
    this.innerHTML = "";
    this.className = "";
    this.classList = classList();
    this.focused = false;
    this._lookup = typeof lookup === "function" ? lookup : () => null;
  }
  setAttribute(name, value) {
    this.attributes[name] = String(value);
    if (name.indexOf("data-") === 0) {
      this.dataset[name.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = String(value);
    }
  }
  getAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
  }
  querySelector(selector) { return this._lookup(selector); }
  querySelectorAll() { return []; }
  addEventListener(type, handler) {
    (this.listeners = this.listeners || {})[type] = handler;
  }
  insertBefore() {}
  focus() { this.focused = true; }
  closest(selector) { return this._closest ? this._closest(selector) : null; }
}

function buildSandbox() {
  const handlers = { document: {}, body: {} };
  const bySelector = Object.create(null);
  const ajax = [];
  const fetchCalls = [];
  const state = { listRefreshes: 0, queueRefreshes: 0 };

  const document = {
    querySelector(selector) { return bySelector[selector] || null; },
    querySelectorAll() { return []; },
    getElementById() { return null; },
    createElement() { return new FakeEl(); },
    addEventListener(type, handler, capture) {
      handlers.document[type] = { handler: handler, capture: capture === true };
    },
    body: {
      addEventListener(type, handler) { handlers.body[type] = handler; }
    }
  };

  const window = {
    gbT: (key, fallback) => fallback,
    gbCurrentUser: { email: "agent@example.com" },
    gbLogError() {},
    htmx: {
      ajax(method, url, target) { ajax.push({ method, url, target }); }
    },
    refreshTicketsList() { state.listRefreshes += 1; },
    refreshSlaQueue() { state.queueRefreshes += 1; }
  };
  window.document = document;

  const sandbox = {
    window,
    document,
    console,
    fetch(url, options) {
      fetchCalls.push({ url, options });
      return Promise.resolve({ ok: true, status: 200 });
    }
  };

  vm.runInNewContext(read(PANE), sandbox, { filename: PANE });
  assert.ok(window.GBTicketsPane, "the pane module exported its API");
  window.GBTicketsPane.mount();
  return {
    pane: window.GBTicketsPane,
    sandbox,
    document,
    handlers,
    bySelector,
    ajax,
    fetchCalls,
    state
  };
}

function noteForm(ticketId, content, internal) {
  const form = new FakeEl();
  form.dataset.ticketId = ticketId;
  const textarea = new FakeEl();
  textarea.value = content;
  const checkbox = new FakeEl();
  checkbox.checked = internal;
  const submit = new FakeEl();
  const bannerText = new FakeEl();
  const banner = new FakeEl();
  banner.dataset.mode = internal ? "internal" : "reply";
  const parts = {
    textarea: textarea,
    'input[name="is_internal"]': checkbox,
    'button[type="submit"]': submit,
    ".ticket-audience-text": bannerText,
    ".ticket-audience": banner
  };
  form._lookup = (selector) => parts[selector] || null;
  return { form, textarea, checkbox, submit, bannerText, banner };
}

async function main() {
  let checks = 0;
  function check(name, fn) {
    return Promise.resolve()
      .then(fn)
      .then(() => { checks += 1; console.log("[PASS] " + name); })
      .catch((error) => {
        console.log("[FAIL] " + name + " :: " + error.message);
        process.exitCode = 1;
      });
  }

  const env = buildSandbox();
  const pane = env.pane;

  await check("internal note request is JSON with a boolean is_internal", function () {
    const request = pane.commentRequest("t-1", "  Investigating the timeout.  ", true, "agent@example.com");
    assert.strictEqual(request.url, "/api/tickets/t-1/comments");
    assert.strictEqual(request.options.method, "POST");
    assert.strictEqual(request.options.credentials, "same-origin");
    assert.strictEqual(request.options.headers["Content-Type"], "application/json");
    const body = JSON.parse(request.options.body);
    assert.deepStrictEqual(body, {
      content: "  Investigating the timeout.  ",
      is_internal: true,
      author_name: "agent@example.com"
    });
    assert.strictEqual(typeof body.is_internal, "boolean", "is_internal must not be a string");
  });

  await check("a reply sends is_internal:false", function () {
    const body = JSON.parse(pane.commentRequest("t-1", "On it", false, null).options.body);
    assert.strictEqual(body.is_internal, false);
    assert.strictEqual(body.author_name, "User");
  });

  await check("status URLs from the pane and the cards are recognised", function () {
    const resolve = pane.statusFromUrl("/api/tickets/abc/resolve");
    assert.deepStrictEqual({ id: resolve.id, action: resolve.action },
      { id: "abc", action: "resolve" });
    const close = pane.statusFromUrl("/api/tickets/abc/close");
    assert.deepStrictEqual({ id: close.id, action: close.action },
      { id: "abc", action: "close" });
    const reopen = pane.statusFromUrl("/api/tickets/abc/reopen");
    assert.deepStrictEqual({ id: reopen.id, action: reopen.action },
      { id: "abc", action: "reopen" });
    assert.strictEqual(pane.statusFromUrl("/api/tickets/abc/status"), null);
    assert.strictEqual(pane.statusFromUrl("/api/ui/tickets/abc"), null);
  });

  await check("submitting a note posts JSON and refreshes the pane + list", async function () {
    const parts = noteForm("abc", "Internal note body", true);
    env.bySelector["#ticket-detail .comment-form"] = parts.form;

    const ok = await pane.submitComment(parts.form);
    assert.strictEqual(ok, true);
    assert.strictEqual(env.fetchCalls.length, 1, "exactly one comment request");
    const sent = env.fetchCalls[0];
    assert.strictEqual(sent.url, "/api/tickets/abc/comments");
    assert.strictEqual(sent.options.headers["Content-Type"], "application/json");
    assert.deepStrictEqual(JSON.parse(sent.options.body), {
      content: "Internal note body",
      is_internal: true,
      author_name: "agent@example.com"
    });
    assert.strictEqual(parts.textarea.value, "", "the editor is cleared");
    const detail = env.ajax.find((call) => call.target === "#ticket-detail");
    assert.ok(detail, "the case pane is reloaded");
    assert.strictEqual(detail.method, "GET");
    assert.strictEqual(detail.url, "/api/ui/tickets/abc");
    assert.strictEqual(env.state.listRefreshes, 1, "the list is refreshed");
  });

  await check("a failed note keeps the draft and does not refresh", async function () {
    const failingEnv = buildSandbox();
    failingEnv.sandbox.fetch = () => Promise.resolve({ ok: false, status: 415 });
    const parts = noteForm("abc", "Draft text", false);
    failingEnv.bySelector["#ticket-detail .comment-form"] = parts.form;

    const ok = await failingEnv.pane.submitComment(parts.form);
    assert.strictEqual(ok, false);
    assert.strictEqual(parts.textarea.value, "Draft text", "the draft survives a 415");
    assert.strictEqual(parts.submit.disabled, false, "the editor is usable again");
    assert.strictEqual(parts.bannerText.textContent, "Could not save the reply");
    assert.strictEqual(failingEnv.state.listRefreshes, 0, "a failure refreshes nothing");
    assert.strictEqual(failingEnv.state.queueRefreshes, 0, "a failure refreshes nothing");
  });

  await check("a successful status request refreshes pane and list, then focuses the button", function () {
    env.state.listRefreshes = 0;
    // Prime the pane: the current case is abc, so the detail must reload.
    const parts = noteForm("abc", "", false);
    env.bySelector["#ticket-detail .comment-form"] = parts.form;

    const button = new FakeEl();
    button.setAttribute("hx-put", "/api/tickets/abc/resolve");
    button._closest = (selector) => (selector === "#ticket-detail" ? { id: "ticket-detail" } : null);

    env.handlers.body["htmx:afterRequest"]({
      detail: { successful: true, elt: button }
    });

    const detail = env.ajax.find((call) =>
      call.target === "#ticket-detail" && call.url === "/api/ui/tickets/abc");
    assert.ok(detail, "the case pane is reloaded after Resolve");
    assert.strictEqual(detail.method, "GET");
    assert.strictEqual(env.state.listRefreshes, 1, "the list is refreshed after Resolve");

    const resolveButton = new FakeEl();
    env.bySelector['#ticket-detail [hx-put="/api/tickets/abc/resolve"]'] = resolveButton;
    env.handlers.body["htmx:afterSwap"]({ detail: { target: { id: "ticket-detail" } } });
    assert.strictEqual(resolveButton.focused, true, "focus returns to Resolve");
  });

  await check("a status click on a card refreshes the list and keeps card focus", function () {
    env.state.listRefreshes = 0;
    const parts = noteForm("other", "", false);
    env.bySelector["#ticket-detail .comment-form"] = parts.form;

    const button = new FakeEl();
    button.setAttribute("hx-put", "/api/tickets/xyz/reopen");
    button._closest = () => null;

    env.handlers.body["htmx:afterRequest"]({
      detail: { successful: true, elt: button }
    });
    assert.ok(!env.ajax.some((call) => call.url === "/api/ui/tickets/xyz"),
      "a card action must not hijack the open pane");
    assert.strictEqual(env.state.listRefreshes, 1, "the list is refreshed");

    const cardButton = new FakeEl();
    env.bySelector['.ticket-card[data-id="xyz"] [hx-put="/api/tickets/xyz/reopen"]'] = cardButton;
    env.handlers.body["htmx:afterSwap"]({ detail: { target: { id: "tickets-list-body" } } });
    assert.strictEqual(cardButton.focused, true, "focus stays on the card action");
  });

  await check("an unsuccessful status request refreshes nothing", function () {
    const before = env.state.listRefreshes;
    const ajaxBefore = env.ajax.length;
    const button = new FakeEl();
    button.setAttribute("hx-put", "/api/tickets/abc/resolve");
    env.handlers.body["htmx:afterRequest"]({ detail: { successful: false, elt: button } });
    env.handlers.body["htmx:afterRequest"]({ detail: { elt: button, xhr: { status: 500 } } });
    assert.strictEqual(env.state.listRefreshes, before);
    assert.strictEqual(env.ajax.length, ajaxBefore);
  });

  await check("a status response without the successful flag still refreshes on 2xx", function () {
    const before = env.state.listRefreshes;
    const button = new FakeEl();
    button.setAttribute("hx-put", "/api/tickets/abc/reopen");
    env.handlers.body["htmx:afterRequest"]({ detail: { elt: button, xhr: { status: 200 } } });
    assert.strictEqual(env.state.listRefreshes, before + 1);
  });

  await check("the note submit is claimed in the capture phase", function () {
    const source = read(PANE);
    assert.ok(source.indexOf('document.addEventListener("submit", onSubmitCapture, true)') >= 0,
      "capture listener registered");
    assert.ok(source.indexOf("event.preventDefault()") >= 0, "native submit cancelled");
    assert.ok(source.indexOf("event.stopPropagation()") >= 0, "htmx never sees the event");
    assert.ok(source.indexOf("URLSearchParams") === -1, "no form-encoded body");
    assert.ok(source.indexOf("FormData") === -1, "no multipart body");
  });

  await check("the rendered pane opts into json-enc as a fallback", function () {
    const page = read("botui/ui/suite/tickets/tickets.html");
    assert.ok(page.indexOf('id="ticket-detail" hx-ext="json-enc"') >= 0,
      "#ticket-detail carries hx-ext=json-enc");
    assert.ok(page.indexOf("tickets-pane.js?v=3") >= 0, "the fixed pane is served");
  });

  if (process.exitCode) {
    console.log(checks + " check(s) passed, some failed");
    return;
  }
  console.log("all " + checks + " #3515 UAT checks passed");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
