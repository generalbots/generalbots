"use strict";
const assert = require("node:assert/strict");
const test = require("node:test");
const create = require("../js/cloud-bot-create.js");

function fixture(storage) {
  const handlers = new Map();
  const attributes = new Map();
  const requests = [];
  let focus = "";
  const sheet = {
    innerHTML: "", open: false,
    setAttribute(k,v) { attributes.set(k,v); },
    getAttribute(k) { return attributes.get(k); },
    removeAttribute(k) { attributes.delete(k); },
    contains(el) { return el === this; },
    showModal() { this.open = true; },
    close() { this.open = false; },
    querySelector(selector) {
      if (selector === "[data-bot-create-name]") return { focus() { focus = "name"; } };
      return null;
    }
  };
  const doc = {
    activeElement: { focus() { focus = "tile"; } },
    getElementById: id => id === "bot-sheet" ? sheet : null,
    addEventListener: (name,fn) => handlers.set(name,fn),
    removeEventListener: name => handlers.delete(name)
  };
  const root = {
    document: doc, location: new URL("https://example.invalid/dashboard"),
    getToken: () => "test-session",
    htmx: { ajax(...args) { requests.push(args); return Promise.resolve(); } }
  };
  const app = create.init(root, storage);
  return { handlers, requests, root, sheet, app, focus: () => focus };
}

test("Home opens one sheet, focuses the name and restores the tile on Escape", () => {
  const f = fixture();
  let prevented = 0;
  for (let i=0; i<2; i++) f.handlers.get("gb:cloud-new-bot")({preventDefault() { prevented++; }});
  assert.equal(prevented,2);
  assert.equal(f.requests.length,1);
  assert.deepEqual(f.requests[0],["GET","/cloud/partials/bots/new",{target:f.sheet,swap:"innerHTML"}]);
  f.sheet.innerHTML = "form";
  f.handlers.get("htmx:afterSwap")({detail:{target:f.sheet}});
  assert.equal(f.sheet.open,true);
  assert.equal(f.focus(),"name");
  f.handlers.get("keydown")({key:"Escape"});
  assert.equal(f.sheet.open,false);
  assert.equal(f.focus(),"tile");
  f.app.destroy();
  assert.equal(f.handlers.size,0);
});

test("missing HTMX leaves normal navigation available", () => {
  const f = fixture();
  f.root.htmx = null;
  f.handlers.get("gb:cloud-new-bot")({preventDefault:assert.fail});
});

test("session and CSRF headers are scoped to local bot fragments", () => {
  const f = fixture();
  f.root.document.cookie = "csrf_token=fixture";
  for (const path of ["/cloud/partials/bots/new", "/elsewhere", "https://other.invalid/cloud/partials/bots/new"]) {
    const headers = {};
    f.handlers.get("htmx:configRequest")({detail:{target:f.sheet,path,headers}});
    assert.deepEqual(headers,path.startsWith("/cloud/") ?
      {Authorization:"Bearer test-session","X-CSRF-Token":"fixture"} : {});
  }
});

test("402 bot quota fragment is swapped into the create sheet", () => {
  const f = fixture();
  const detail = {
    target: f.sheet,
    xhr: { status: 402, responseText: '<div class="bot-create-error">Bot limit reached</div>' },
    shouldSwap: false,
    isError: true
  };
  f.handlers.get("htmx:beforeSwap")({ detail });
  assert.equal(detail.shouldSwap, true);
  assert.equal(detail.isError, false);
});

test("500 bot creation error fragment is swapped so its recovery action is visible", () => {
  const f = fixture();
  const detail = {
    target: f.sheet,
    xhr: { status: 500, responseText: '<div class="bot-create-error"><form><button>Retry</button></form></div>' },
    shouldSwap: false,
    isError: true
  };
  f.handlers.get("htmx:beforeSwap")({ detail });
  assert.equal(detail.shouldSwap, true);
  assert.equal(detail.isError, false);
});

test("address preview updates only its value and keeps the localized hint on empty input", () => {
  const hint = { textContent: "Localized address hint" };
  const preview = { hidden: true };
  const value = { textContent: "" };
  const input = { value: "My Bot" };
  const form = { querySelector(selector) {
    if (selector === "[data-bot-create-name]") return input;
    if (selector === "[data-bot-address-hint]") return hint;
    if (selector === "[data-bot-address-preview]") return preview;
    if (selector === "[data-bot-address-value]") return value;
    return null;
  } };

  assert.equal(create.updateAddressPreview(form), "my-bot");
  assert.equal(preview.hidden, false);
  assert.equal(hint.hidden, true);
  assert.equal(value.textContent, "my-bot");
  input.value = "   ";
  assert.equal(create.updateAddressPreview(form), "");
  assert.equal(preview.hidden, true);
  assert.equal(hint.hidden, false);
  assert.equal(value.textContent, "");
  assert.equal(hint.textContent, "Localized address hint");
});

test("branch drafts cannot cross workspaces or replace a server destination", () => {
  const rows = new Map();
  const f = fixture({
    getItem: key => rows.get(key),
    setItem: (key, value) => rows.set(key, value),
    removeItem: key => rows.delete(key)
  });
  let branch = "branch-a";
  const fields = {
    creation_id: { value: "first" },
    workspace_id: { value: "" },
    bot_name: { value: "zephyr" }
  };
  const form = {
    getAttribute: key => key === "data-bot-draft-scope" ? branch : null,
    querySelector: selector => fields[selector.match(/name="(\w+)"/)?.[1]] || null
  };
  let pending = false;
  f.sheet.querySelector = selector => {
    if (selector === "#bot-create-form") return pending ? null : form;
    if (selector.includes(".bot-tile-pending") && pending) return {};
    return null;
  };
  const event = { detail: { target: f.sheet } };
  const before = f.handlers.get("htmx:beforeRequest");
  const after = f.handlers.get("htmx:afterSwap");
  before(event);
  assert.equal(f.app.loadDraft(branch).bot_name, "zephyr");
  branch = "branch-b";
  fields.bot_name.value = "";
  after(event);
  assert.equal(fields.bot_name.value, "");
  branch = "";
  before(event);
  assert.equal(rows.size, 2, "a new explicit branch scope does not overwrite the old branch draft");
  assert.equal(f.app.loadDraft("branch-a").bot_name, "zephyr");
  fields.workspace_id.value = "selected";
  f.app.saveDraft("selected", { creation_id: "new", bot_name: "restored", workspace_id: "other" });
  after(event);
  assert.equal(fields.bot_name.value, "restored");
  assert.equal(fields.workspace_id.value, "selected");
  before(event);
  pending = true;
  after(event);
  assert.deepEqual(f.app.loadDraft("selected"), {});
  assert.equal(f.app.loadDraft("branch-a").bot_name, "zephyr");
});

test("error fragments without a branch marker keep saving and restoring the original draft", () => {
  const rows = new Map();
  const f = fixture({
    getItem: key => rows.get(key),
    setItem: (key, value) => rows.set(key, value),
    removeItem: key => rows.delete(key)
  });
  const makeForm = (name, scope) => {
    const fields = {
      creation_id: { value: "creation-1" }, workspace_id: { value: "" },
      bot_name: { value: name }, template: { value: "starter" }
    };
    return {
      fields,
      getAttribute: key => key === "data-bot-draft-scope" ? scope : null,
      querySelector: selector => fields[selector.match(/name="(\w+)"/)?.[1]] || null
    };
  };
  let currentForm = makeForm("first-name", "branch-a");
  f.sheet.querySelector = selector => selector === "#bot-create-form" ? currentForm : null;
  const before = f.handlers.get("htmx:beforeRequest");
  const after = f.handlers.get("htmx:afterSwap");
  before({ detail: { target: f.sheet } });
  assert.equal(f.app.loadDraft("branch-a").bot_name, "first-name");

  currentForm = makeForm("edited-after-quota", null);
  after({ detail: { target: f.sheet } });
  assert.equal(currentForm.fields.bot_name.value, "first-name", "quota form restores its branch draft");
  currentForm.fields.bot_name.value = "edited-after-quota";
  const compareLink = {
    closest(selector) {
      if (selector === ".bot-create-compare a") return this;
      if (selector === "form") return currentForm;
      return null;
    }
  };
  f.handlers.get("click")({ target: compareLink });
  assert.equal(f.app.loadDraft("branch-a").bot_name, "edited-after-quota");

  currentForm = makeForm("", null);
  after({ detail: { target: f.sheet } });
  assert.equal(currentForm.fields.bot_name.value, "edited-after-quota");
  assert.equal(currentForm.fields.workspace_id.value, "");
});

test("localized creation progress stays hidden outside an HTMX submission", () => {
  const css = require("node:fs").readFileSync(
    require.resolve("../css/cloud-bot-create.css"), "utf8"
  );
  assert.match(css, /\.bot-create:not\(\.htmx-request\)\s+\.bot-create-progress\s*\{\s*display:\s*none;/);
});
