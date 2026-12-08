"use strict";
/* #3294 — offline contract for the chat Drive picker upload.
   Loads the real module pair into a stub DOM (no browser, no server) and
   asserts the wire body, the pre-flight limit, typed failures and the i18n
   catalogs. Run: node botui/ui/suite/tests/webtest-chat-drive-upload.js */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../..");
var LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];
var UPLOAD = "botui/ui/suite/chat/chat-drive-upload.js";
var PICKER = "botui/ui/suite/chat/chat-drive-picker.js";
var ASSISTANT = "botui/ui/suite/assistant/modules/06b_drive_shell.js";
var BASE64 = "SGVsbG8=";

function read(relative) {
  var file = path.join(ROOT, relative);
  assert(fs.existsSync(file), "missing file: " + relative);
  return fs.readFileSync(file, "utf8");
}

/* ---- DOM stub: only the selectors the decorator uses ---------------------- */
function El(tag) {
  this.nodeType = 1;
  this.tagName = String(tag || "div").toUpperCase();
  this.className = "";
  this.id = "";
  this.hidden = false;
  this.disabled = false;
  this.style = {};
  this.attributes = {};
  this.listeners = {};
  this.childNodes = [];
  this.textContent = "";
  this.multiple = false;
}
El.prototype.appendChild = function (child) {
  this.childNodes.push(child);
  child.parentNode = this;
  return child;
};
El.prototype.insertBefore = function (child, before) {
  var at = this.childNodes.indexOf(before);
  if (at < 0) return this.appendChild(child);
  this.childNodes.splice(at, 0, child);
  child.parentNode = this;
  return child;
};
El.prototype.remove = function () {
  if (!this.parentNode) return;
  var at = this.parentNode.childNodes.indexOf(this);
  if (at >= 0) this.parentNode.childNodes.splice(at, 1);
  this.parentNode = null;
};
El.prototype.setAttribute = function (name, value) { this.attributes[name] = String(value); };
El.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
};
El.prototype.addEventListener = function (type, handler) {
  (this.listeners[type] = this.listeners[type] || []).push(handler);
};
El.prototype.click = function () {
  var list = this.listeners.click || [];
  for (var i = 0; i < list.length; i++) list[i].call(this, { preventDefault: function () {} });
};
El.prototype.focus = function () {};
Object.defineProperty(El.prototype, "classList", {
  get: function () {
    var el = this;
    function has(name) { return el.className.split(/\s+/).indexOf(name) >= 0; }
    return {
      contains: has,
      add: function (name) {
        if (!has(name)) el.className = (el.className + " " + name).trim();
      },
      remove: function (name) {
        el.className = el.className.split(/\s+/).filter(function (part) { return part !== name; }).join(" ");
      },
      toggle: function (name, on) {
        if (on === undefined ? !has(name) : on) this.add(name);
        else this.remove(name);
      }
    };
  }
});

function matches(el, selector) {
  if (!el || el.nodeType !== 1) return false;
  var target = selector.trim().split(/\s+/).pop();
  if (target.charAt(0) !== ".") return el.tagName === target.toUpperCase();
  return el.classList.contains(target.slice(1));
}

El.prototype.querySelectorAll = function (selector) {
  var out = [];
  (function walk(node) {
    for (var i = 0; i < node.childNodes.length; i++) {
      var child = node.childNodes[i];
      if (matches(child, selector)) out.push(child);
      walk(child);
    }
  })(this);
  return out;
};
El.prototype.querySelector = function (selector) {
  var all = this.querySelectorAll(selector);
  return all.length ? all[0] : null;
};

function node(tag, className, children) {
  var el = new El(tag);
  el.className = className || "";
  (children || []).forEach(function (child) { el.appendChild(child); });
  return el;
}

function buildOverlay() {
  var head = node("div", "gb-drive-picker-head", [
    node("span", "gb-drive-picker-title"),
    node("input", "gb-drive-picker-search"),
    node("button", "gb-drive-picker-close")
  ]);
  var dialog = node("div", "gb-drive-picker", [
    head,
    node("div", "gb-drive-picker-crumb"),
    node("div", "gb-drive-picker-list")
  ]);
  return node("div", "gb-drive-picker-overlay", [dialog]);
}

/* ---- sandbox ------------------------------------------------------------- */
function mount(state, pickerLike) {
  var overlay = buildOverlay();
  var head = new El("head");
  var body = new El("body");
  body.appendChild(overlay);

  var document = {
    readyState: "complete",
    head: head,
    body: body,
    createElement: function (tag) { return new El(tag); },
    getElementById: function (id) {
      var all = head.childNodes.concat(body.childNodes);
      for (var i = 0; i < all.length; i++) if (all[i].id === id) return all[i];
      return null;
    },
    querySelector: function (selector) {
      return matches(overlay, selector) && overlay.parentNode ? overlay : null;
    },
    querySelectorAll: function () { return []; },
    addEventListener: function () {},
    removeEventListener: function () {}
  };

  function gbT(key, fallback, params) {
    return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params || {}, name) ? String(params[name]) : token;
    });
  }

  function FileReader() { this.result = ""; }
  FileReader.prototype.readAsDataURL = function () {
    this.result = "data:text/plain;base64," + BASE64;
    if (this.onload) this.onload();
  };

  var picker = {
    state: function () { return state || { scope: "bot", bucket: "", path: "", items: [] }; },
    write: function (body) {
      picker.bodies.push(body);
      var response = picker.responses.length ? picker.responses.shift() : { ok: true, status: 200 };
      if (response.reject) return Promise.reject(response.reject);
      return Promise.resolve(response);
    },
    reload: function () { picker.reloads++; },
    bodies: [],
    responses: [],
    reloads: 0
  };

  var sandbox = {
    document: document,
    Promise: Promise,
    Error: Error,
    JSON: JSON,
    Math: Math,
    Number: Number,
    String: String,
    Array: Array,
    Object: Object,
    FileReader: FileReader,
    MutationObserver: function () { return { observe: function () {}, disconnect: function () {} }; },
    console: { error: function () {}, warn: function () {}, log: function () {} },
    gbT: gbT
  };
  sandbox.window = sandbox;
  sandbox.GBDrivePicker = pickerLike || picker;
  vm.runInNewContext(read(UPLOAD), sandbox, { filename: UPLOAD });

  return {
    sandbox: sandbox,
    overlay: overlay,
    picker: picker,
    status: function () { return overlay.querySelector(".gb-drive-upload-status"); },
    upload: function (files) { sandbox.GBDriveUpload.upload(files); }
  };
}

function file(name, size) {
  return { name: name, size: size === undefined ? 5 : size, type: "text/plain" };
}

function flush() {
  return new Promise(function (resolve) { setTimeout(resolve, 25); })
    .then(function () { return new Promise(function (resolve) { setImmediate(resolve); }); })
    .then(function () { return new Promise(function (resolve) { setTimeout(resolve, 25); }); });
}

function same(actual, expected) {
  assert.strictEqual(JSON.stringify(actual), JSON.stringify(expected));
}

function failure(status, body) {
  return {
    ok: false,
    status: status,
    json: function () { return Promise.resolve(body || null); }
  };
}

/* ---- checks --------------------------------------------------------------- */
var checks = [];
function check(name, fn) { checks.push({ name: name, fn: fn }); }

check("decorates-the-picker-header", async function () {
  var app = mount();
  var head = app.overlay.querySelector(".gb-drive-picker-head");
  var button = head.querySelector(".gb-drive-upload-btn");
  assert(button, "upload button is inserted into the picker header");
  assert(button.textContent === "Upload", "the button label comes from the catalog");
  assert(button.getAttribute("aria-label"), "the button has an accessible name");
  var inputs = head.childNodes.filter(function (el) {
    return el.tagName === "INPUT" && el.hidden === true;
  });
  assert(inputs.length === 1, "exactly one hidden file input is added");
  assert(inputs[0].multiple === true, "the file input accepts several files");
  var status = app.status();
  assert(status, "an upload status region exists");
  assert(status.getAttribute("role") === "status", "the status is a live region");
  assert(status.getAttribute("aria-live") === "polite", "the status is announced politely");
  assert(status.hidden === true, "the status starts hidden");
  var track = app.overlay.querySelector(".gb-drive-upload-track");
  assert(track && track.hidden === true, "a hidden progress track is added");
});

check("old-picker-gets-no-upload-control", async function () {
  var app = mount(null, {
    open: function () {},
    state: function () { return { scope: "user", bucket: "", path: "" }; }
  });
  var head = app.overlay.querySelector(".gb-drive-picker-head");
  assert(!head.querySelector(".gb-drive-upload-btn"),
    "a picker without a write path gets no upload control (fail closed)");
  assert(!app.status(), "no status region is injected either");
});

check("posts-the-assistant-body-with-picker-scope", async function () {
  var app = mount({ scope: "user", bucket: "beiner.gbai", path: "docs/2026", items: [] });
  var picker = app.picker;
  app.upload([file("notes.txt")]);
  await flush();
  assert.strictEqual(picker.bodies.length, 1, "one write request per file");
  same(picker.bodies[0], {
    path: "docs/2026/notes.txt",
    content: BASE64,
    scope: "user",
    bucket: "beiner.gbai"
  });
  assert.strictEqual(picker.reloads, 1, "the picker re-lists the folder after a successful upload");
  assert(/Uploaded 1 file/.test(app.status().textContent), "the outcome is announced: " + app.status().textContent);
});

check("chat-default-target-omits-the-bucket", async function () {
  var app = mount();
  var picker = app.picker;
  app.upload([file("a.txt")]);
  await flush();
  same(picker.bodies[0], { path: "a.txt", content: BASE64, scope: "bot" });
});

check("oversize-is-refused-before-any-request", async function () {
  var app = mount();
  var picker = app.picker;
  app.upload([file("huge.bin", 90 * 1024 * 1024)]);
  await flush();
  assert.strictEqual(picker.bodies.length, 0, "no request is made above the Drive limit");
  var text = app.status().textContent;
  assert(/75 MB/.test(text), "the refusal names the limit: " + text);
  assert(/huge\.bin/.test(text), "the refusal names the file: " + text);
  assert(app.status().classList.contains("is-error"), "the refusal is marked as an error");
});

check("partial-failure-keeps-the-good-files", async function () {
  var app = mount();
  var picker = app.picker;
  picker.responses = [{ ok: true, status: 200 }, failure(500)];
  app.upload([file("ok.txt"), file("bad.txt"), file("huge.bin", 90 * 1024 * 1024)]);
  await flush();
  assert.strictEqual(picker.bodies.length, 2, "only the two accepted files reach the server");
  var text = app.status().textContent;
  assert(/1 of 3 uploaded/.test(text), "partial counts successes against the whole batch: " + text);
  assert(/bad\.txt/.test(text) && /huge\.bin/.test(text), "both failures are listed: " + text);
  assert.strictEqual(picker.reloads, 1, "the successes still land and the list refreshes");
});

check("typed-errors-read-differently", async function () {
  var cases = [
    [401, /session has expired/],
    [403, /cannot write to this folder/],
    [413, /larger than the Drive upload limit/],
    [500, /Try again in a moment/]
  ];
  for (var i = 0; i < cases.length; i++) {
    var app = mount();
    var picker = app.picker;
    picker.responses = [failure(cases[i][0])];
    app.upload([file("x.txt")]);
    await flush();
    var text = app.status().textContent;
    assert(cases[i][1].test(text), "status " + cases[i][0] + " reads as its own sentence: " + text);
    assert.strictEqual(picker.reloads, 0, "a failed batch does not refresh the list");
  }
});

check("server-rejection-text-is-shown", async function () {
  var app = mount();
  var picker = app.picker;
  picker.responses = [failure(400, { message: "extension .exe is not accepted" })];
  app.upload([file("virus.exe")]);
  await flush();
  assert(/extension \.exe is not accepted/.test(app.status().textContent),
    "a 400 shows the server's own reason: " + app.status().textContent);
});

check("network-failure-is-typed", async function () {
  var app = mount();
  var picker = app.picker;
  picker.responses = [{ reject: new Error("Failed to fetch") }];
  app.upload([file("x.txt")]);
  await flush();
  var text = app.status().textContent;
  assert(/Could not reach the server/.test(text), "a dead connection reads as network: " + text);
  assert(!/Failed to fetch/.test(text), "the raw fetch error is never shown");
});

check("target-is-frozen-for-the-whole-batch", async function () {
  var state = { scope: "user", bucket: "b1", path: "one", items: [] };
  var app = mount(state);
  var state = { scope: "user", bucket: "b1", path: "one", items: [] };
  var picker = app.picker;
  app.upload([file("first.txt"), file("second.txt")]);
  state.path = "two";
  state.scope = "bot";
  await flush();
  assert.strictEqual(picker.bodies.length, 2, "both files are sent");
  assert.strictEqual(picker.bodies[0].path, "one/first.txt", "the first file keeps its folder");
  assert.strictEqual(picker.bodies[1].path, "one/second.txt", "a folder change mid-batch does not redirect the rest");
  assert.strictEqual(picker.bodies[1].scope, "user", "scope is frozen at the start of the batch");
});

check("picker-publishes-the-upload-surface", function () {
  var picker = read(PICKER);
  assert(/return \{ open: open, state: state, reload: reload, write: write \};/.test(picker),
    "the picker exposes open/state/reload/write");
  var write = picker.slice(picker.indexOf("function write(body)"));
  assert(write.indexOf('request("/api/files/write"') !== -1,
    "write goes through the picker's request wrapper (shell auth/retry)");
  assert(/body: JSON\.stringify\(body \|\| \{\}\)/.test(write), "write sends a JSON body");
  var upload = read(UPLOAD);
  assert(upload.indexOf("window.fetch") === -1, "the decorator never bypasses the picker's auth");
  assert(!/scope: "bot"/.test(upload), "no hardcoded bot scope in the decorator");
  assert(/scope: folder\.scope/.test(upload), "the body uses the frozen picker scope");
});

check("chat-and-assistant-post-the-same-fields", function () {
  var assistant = read(ASSISTANT);
  var at = assistant.indexOf('return D.req("/write"');
  assert(at > 0, "the assistant Drive view still posts /write");
  var body = assistant.slice(at, at + 400);
  ["bucket", "path", "content", "scope"].forEach(function (field) {
    assert(new RegExp("\\b" + field + ":").test(body), "assistant sends " + field);
  });
  var upload = read(UPLOAD);
  ["path", "content", "scope"].forEach(function (field) {
    assert(upload.indexOf(field + ":") !== -1, "chat upload also carries " + field);
  });
  assert(/body\.bucket = folder\.bucket/.test(upload), "chat upload also forwards the bucket");
});

check("catalogs-cover-every-string", function () {
  var upload = read(UPLOAD);
  var keys = [];
  var re = /(chat-drive-upload[-a-z]*)"/g, match;
  while ((match = re.exec(upload)) !== null) {
    if (keys.indexOf(match[1]) < 0) keys.push(match[1]);
  }
  assert.strictEqual(keys.length, 13, "every upload string goes through the catalog: " + keys.join(","));
  keys.forEach(function (key) {
    var placeholders = null;
    LOCALES.forEach(function (locale) {
      var catalog = read("botlib/locales/" + locale + "/ui-chat.ftl");
      var line = catalog.match(new RegExp("^" + key + " = (.+)$", "m"));
      assert(line && line[1].trim().length > 0, locale + " has a value for " + key);
      var found = (line[1].match(/\{\s*\$?([^{}]+?)\s*\}/g) || []).map(function (token) {
        return token.replace(/[{}$\s]/g, "");
      }).sort();
      if (placeholders === null) placeholders = found;
      else assert.deepStrictEqual(found, placeholders, key + " placeholders differ in " + locale);
    });
  });
});

check("files-stay-inside-the-size-budget", function () {
  [UPLOAD, PICKER].forEach(function (relative) {
    var lines = read(relative).split(/\r?\n/).length;
    assert(lines < 450, relative + " is " + lines + " lines (limit 450)");
  });
});

(async function main() {
  var failed = 0;
  for (var i = 0; i < checks.length; i++) {
    try {
      await checks[i].fn();
      console.log("ok   " + checks[i].name);
    } catch (error) {
      failed++;
      console.log("FAIL " + checks[i].name + "\n     " + (error && error.message));
    }
  }
  console.log("webtest-chat-drive-upload: " + (checks.length - failed) + "/" + checks.length + " passed");
  process.exitCode = failed ? 1 : 0;
}());
