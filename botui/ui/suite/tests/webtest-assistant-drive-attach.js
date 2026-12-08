"use strict";
/* #3290 — offline contract for "attach a Drive file from the assistant composer".
   Mounts the real composer, the real Drive-attach module and the real shared
   picker (chat/chat-drive-picker.js) in a stub DOM with a stub transport, so the
   whole chain is pinned without a server:
     icon -> list -> folder -> pick -> download -> File -> chip -> next turn
   Run: node botui/ui/suite/tests/webtest-assistant-drive-attach.js */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./assistant-drive-stub-dom.js");

var ROOT = path.resolve(__dirname, "../../../..");
var PICKER = "botui/ui/suite/chat/chat-drive-picker.js";
var COMPOSER = "botui/ui/suite/assistant/modules/05_composer.js";
var DRIVE_ATTACH = "botui/ui/suite/assistant/modules/05i_drive_attach.js";
var API = "botui/ui/suite/assistant/modules/02_api.js";
var LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];
var MAX_BYTES = 50 * 1024 * 1024;

function read(relative) {
  var file = path.join(ROOT, relative);
  assert(fs.existsSync(file), "missing file: " + relative);
  return fs.readFileSync(file, "utf8");
}

function gbT(key, fallback, params) {
  return String(fallback === undefined ? key : fallback)
    .replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params || {}, name) ? String(params[name]) : token;
    });
}

function response(body, status) {
  return {
    ok: (status || 200) < 400,
    status: status || 200,
    json: function () { return Promise.resolve(body); },
    blob: function () {
      var size = body && body.bytes ? body.bytes : 64;
      return Promise.resolve(new Blob([Buffer.alloc(size)]));
    }
  };
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); })
    .then(function () { return new Promise(function (resolve) { setImmediate(resolve); }); });
}

/* A transport that records what the shell sent; `route` answers it. */
function transport(route) {
  var calls = [];
  function handler(url, init) {
    calls.push({ url: url, body: init && init.body ? JSON.parse(init.body) : null });
    return route(url, init);
  }
  handler.calls = calls;
  handler.downloads = function () {
    return calls.filter(function (call) { return call.url.indexOf("download") !== -1; });
  };
  return handler;
}

/* The assistant shell: its globals, its composer, its Drive-attach module and
   (unless a test drops it) the real shared picker. */
function mount(apiFetch, options) {
  options = options || {};
  var doc = dom.makeDocument();
  var chips = dom.attach(doc, "div", { id: "gbFileChips" });
  var input = dom.attach(doc, "textarea", { id: "gbInputDock" });
  var live = dom.attach(doc, "div", { id: "gbSrLive" });
  var button = dom.attach(doc, "button", { id: "gbDriveAttachDock", hidden: true });

  var A = {
    pendingFiles: [],
    isStreaming: false,
    locale: "en",
    botName: "default",
    compiledFeatures: ["drive"],
    sent: [],
    errors: [],
    announcements: [],
    apiCalls: []
  };
  A.t = function (key, fallback) { return gbT(key, fallback); };
  A.fmtBytes = function (bytes) { return Math.round(Number(bytes) / 1024) + " KB"; };
  A.announce = function (text) { A.announcements.push(text); live.textContent = text; };
  A.renderError = function (text) { A.errors.push(text); };
  A.renderUserMessage = function () {};
  A.showThinking = function () {};
  A.hideThinking = function () {};
  A.cancelGeneration = function () {};
  A.sendMessage = function (text, files, messageType) {
    A.sent.push({ text: text, files: files, messageType: messageType });
    return true;
  };
  A.attachCard = function (file, opts) {
    var card = dom.make("div", { className: "gb-attach-card" });
    card.setAttribute("data-name", file.name);
    if (opts && opts.removable) {
      var remove = dom.make("button", { className: "gb-attach-remove" });
      remove.addEventListener("click", opts.onRemove);
      card.appendChild(remove);
    }
    return card;
  };
  A.apiFetch = function (url, init) {
    A.apiCalls.push(url);
    return apiFetch(url, init);
  };

  function FileReader() { this.result = ""; }
  FileReader.prototype.readAsDataURL = function (file) {
    this.result = "data:application/pdf;base64," + Buffer.from("bytes:" + file.size).toString("base64");
    if (this.onload) this.onload();
  };

  var sandbox = {
    document: doc,
    File: File,
    Blob: Blob,
    FileReader: FileReader,
    Promise: Promise,
    Error: Error,
    JSON: JSON,
    Math: Math,
    Number: Number,
    String: String,
    Array: Array,
    Object: Object,
    Buffer: Buffer,
    setTimeout: function (fn) { fn(); },
    console: { error: function () {}, warn: function () {}, log: function () {} },
    gbT: gbT,
    GBAssistant: A,
    GBDrive: { scope: "user", bucket: "" },
    fetch: apiFetch
  };
  sandbox.window = sandbox;

  vm.runInNewContext(read(COMPOSER), sandbox, { filename: COMPOSER });
  vm.runInNewContext(read(DRIVE_ATTACH), sandbox, { filename: DRIVE_ATTACH });
  if (options.picker !== false) vm.runInNewContext(read(PICKER), sandbox, { filename: PICKER });
  A.initComposer();

  function overlay() { return doc.body.querySelector(".gb-drive-picker-overlay"); }

  return {
    A: A,
    doc: doc,
    button: button,
    input: input,
    overlay: overlay,
    status: function () {
      var panel = overlay();
      return panel ? panel.querySelector(".gb-drive-picker-status") : null;
    },
    rows: function () {
      var panel = overlay();
      return panel ? panel.querySelectorAll(".gb-drive-picker-row") : [];
    },
    row: function (name) {
      var found = this.rows().filter(function (row) {
        var cell = row.querySelector(".gb-drive-picker-name");
        return cell && cell.textContent === name;
      });
      return found.length ? found[0] : null;
    },
    chips: function () { return chips.querySelectorAll(".gb-attach-card"); }
  };
}

function driveFile(name, size) {
  return new File([Buffer.alloc(size)], name, { type: "application/pdf" });
}

function listItems(url) {
  var inFolder = url.indexOf("path=users%2Fu1%2Fdocs") !== -1;
  if (inFolder) return [{ name: "brief.pdf", path: "users/u1/docs/brief.pdf", is_dir: false, size: 2048 }];
  return [
    { name: "docs", path: "users/u1/docs", is_dir: true, size: 0 },
    { name: "notes.txt", path: "users/u1/notes.txt", is_dir: false, size: 512 }
  ];
}

function happyRoute(url) {
  if (url.indexOf("/api/files/list") === 0) return Promise.resolve(response(listItems(url)));
  if (url.indexOf("/api/files/download-binary") === 0) return Promise.resolve(response({ bytes: 2048 }));
  return Promise.resolve(response(null, 404));
}

/* ---- checks ------------------------------------------------------------- */
var checks = [];
function check(name, fn) { checks.push({ name: name, fn: fn }); }

check("icon-opens-the-shared-picker", function () {
  var app = mount(transport(function () { return Promise.resolve(response([])); }));
  assert.strictEqual(app.button.hidden, false, "the Drive button shows when the build has drive");
  app.button.fire("click");
  var panel = app.overlay();
  assert(panel, "clicking it opens the picker over the conversation");
  var dialog = panel.querySelector(".gb-drive-picker");
  assert.strictEqual(dialog.getAttribute("role"), "dialog", "the panel is a dialog");
  assert.strictEqual(dialog.getAttribute("aria-modal"), "true", "and is modal");
  assert.strictEqual(app.doc.activeElement, panel.querySelector(".gb-drive-picker-search"),
    "the caret starts in the folder search");
});

check("no-drive-feature-means-no-button", function () {
  var app = mount(transport(function () { return Promise.resolve(response([])); }));
  app.A.compiledFeatures = [];
  app.A.syncDriveButton(app.button);
  assert.strictEqual(app.button.hidden, true, "no drive feature, no Drive button");
  assert.strictEqual(app.button.getAttribute("aria-hidden"), "true", "and it leaves the a11y tree");
  assert.strictEqual(app.button.tabIndex, -1, "and the tab order");
});

check("missing-picker-is-reported-not-thrown", function () {
  var app = mount(transport(function () { return Promise.resolve(response([])); }), { picker: false });
  app.A.openDrivePicker();
  assert.strictEqual(app.A.errors.length, 1, "the shell reports the failure");
  assert(/Drive/.test(app.A.errors[0]), "and names Drive: " + app.A.errors[0]);
});

check("pick-lists-navigates-downloads-and-lands-in-the-turn", async function () {
  var api = transport(happyRoute);
  var app = mount(api);
  app.button.fire("click");
  await flush();

  assert.strictEqual(api.calls[0].url.indexOf("/api/files/list?scope=user"), 0,
    "listing goes through the shell fetch with the Drive view's scope: " + api.calls[0].url);
  assert.strictEqual(app.rows().length, 2, "both entries render");
  assert.strictEqual(app.status().getAttribute("role"), "status", "the empty/error region is a status");
  assert.strictEqual(app.status().getAttribute("aria-live"), "polite", "and announces politely");

  app.row("docs").fire("click");
  await flush();
  assert(api.calls[1].url.indexOf("path=users%2Fu1%2Fdocs") > 0,
    "a folder click re-lists that folder: " + api.calls[1].url);

  app.row("brief.pdf").fire("click");
  await flush();
  var download = api.calls[api.calls.length - 1];
  assert.strictEqual(download.url, "/api/files/download-binary", "the file is fetched as bytes");
  assert.strictEqual(download.body.path, "users/u1/docs/brief.pdf", "the body names the picked path");
  assert.strictEqual(download.body.scope, "user", "and its scope");
  assert(!("bucket" in download.body), "an unresolved bucket is not sent");

  assert.strictEqual(app.A.pendingFiles.length, 1, "the file joins the composer's pending list");
  var file = app.A.pendingFiles[0];
  assert(file instanceof File, "it is a real File, so the disk attachment path applies unchanged");
  assert.strictEqual(file.name, "brief.pdf", "the name comes from the Drive entry");
  assert.strictEqual(file.size, 2048, "the size is the downloaded size: " + file.size);
  assert(!app.overlay(), "the panel closes after attaching");
  assert.strictEqual(app.doc.activeElement, app.input, "the caret returns to the message box");
  assert.strictEqual(app.chips().length, 1, "a chip appears in the composer");
  assert.strictEqual(app.chips()[0].getAttribute("data-name"), "brief.pdf", "the chip names the file");

  app.A.sendFromComposer("read this");
  assert.strictEqual(app.A.sent.length, 1, "the next turn is sent");
  var payload = app.A.sent[0];
  assert.strictEqual(payload.text, "read this", "the text travels with the file");
  assert.strictEqual(payload.files.map(function (f) { return f.name; }).join(","), "brief.pdf",
    "the turn carries the Drive file");
  assert(payload.files[0].content_base64.length > 0, "and its bytes as content_base64");
  assert.strictEqual(app.A.pendingFiles.length, 0, "the composer is emptied after sending");
});

check("the-chip-removes-the-file", function () {
  var app = mount(transport(happyRoute));
  app.A.addPickedFile(driveFile("report.pdf", 2048));
  assert.strictEqual(app.A.pendingFiles.length, 1, "the file is pending");
  app.chips()[0].querySelector(".gb-attach-remove").fire("click");
  assert.strictEqual(app.A.pendingFiles.length, 0, "removing the chip drops the file");
  assert.strictEqual(app.chips().length, 0, "and the chip itself");
});

check("empty-folder-and-api-failure-stay-in-the-panel", async function () {
  var empty = mount(transport(function () { return Promise.resolve(response([])); }));
  empty.button.fire("click");
  await flush();
  assert(empty.overlay(), "an empty folder keeps the panel open");
  assert(/empty/i.test(empty.status().textContent), "the empty state is announced: " +
    empty.status().textContent);

  var failing = mount(transport(function () { return Promise.resolve(response(null, 500)); }));
  failing.button.fire("click");
  await flush();
  assert(failing.overlay(), "an API failure keeps the panel usable");
  assert(/Could not list Drive/.test(failing.status().textContent), "the failure is announced: " +
    failing.status().textContent);
});

check("oversize-never-downloads", async function () {
  var api = transport(function (url) {
    if (url.indexOf("/api/files/list") === 0) {
      return Promise.resolve(response([
        { name: "huge.pdf", path: "users/u1/huge.pdf", is_dir: false, size: MAX_BYTES + 1 }
      ]));
    }
    return Promise.resolve(response({ bytes: 10 }));
  });
  var app = mount(api);
  app.button.fire("click");
  await flush();
  app.row("huge.pdf").fire("click");
  await flush();
  assert.strictEqual(app.A.pendingFiles.length, 0, "nothing reaches the composer");
  assert.strictEqual(api.downloads().length, 0, "nothing is downloaded for a file over the limit");
  assert(/too large/i.test(app.status().textContent), "the refusal is shown where the click was: " +
    app.status().textContent);
  assert(app.overlay(), "the panel stays open so another file can be picked");
});

check("the-composer-honours-its-own-limit-and-names-duplicates", function () {
  var app = mount(transport(happyRoute));
  app.A.addPickedFile(driveFile("huge.pdf", MAX_BYTES + 1));
  assert.strictEqual(app.A.pendingFiles.length, 0, "a file over 50 MB never becomes pending");
  assert.strictEqual(app.chips().length, 0, "no chip is created");
  assert(/too large/i.test(app.A.errors.join(" ")), "the existing message is reused: " +
    app.A.errors.join(" "));

  app.A.addPickedFile(driveFile("report.pdf", 2048));
  app.A.addPickedFile(driveFile("report.pdf", 2048));
  assert.strictEqual(app.A.pendingFiles.length, 1, "the same file is not queued twice");
  assert(/already attached/i.test(app.A.announcements.join(" ")),
    "the second pick is announced: " + app.A.announcements.join(" "));
});

check("the-wire-vocabulary-still-matches-the-server", function () {
  /* botserver/src/core/bot/pipeline/exec/attachment.rs:36 reads a top-level
     `files`/`file` whose entries carry `name` + `content_base64`. */
  var api = read(API);
  assert(/content_base64:/.test(read(COMPOSER)), "the composer encodes each attachment");
  assert(/payload\.files = files/.test(api), "02_api.js sends the files array");
  assert(/payload\.file = files\[0\]/.test(api), "02_api.js also sends the first file");
});

check("every-string-the-picker-shows-is-catalogued", function () {
  var keys = [];
  var re = /(^|[^A-Za-z0-9_$.])t\("([a-z][a-z0-9-]+)"/g;
  var match;
  var source = read(PICKER);
  while ((match = re.exec(source)) !== null) if (keys.indexOf(match[2]) < 0) keys.push(match[2]);
  assert(keys.length >= 11, "the picker routes its strings through the catalog: " + keys.join(","));
  LOCALES.forEach(function (locale) {
    var dir = path.join(ROOT, "botlib/locales", locale);
    var catalog = fs.readdirSync(dir).filter(function (name) {
      return /\.ftl$/.test(name);
    }).map(function (name) { return fs.readFileSync(path.join(dir, name), "utf8"); }).join("\n");
    keys.forEach(function (key) {
      var line = catalog.match(new RegExp("^" + key + " = (.+)$", "m"));
      assert(line && line[1].trim().length > 0, locale + " has a value for " + key);
    });
  });
});

check("the-assistant-shell-ships-the-strings-and-the-markup", function () {
  ["en", "pt-BR", "it", "ru"].forEach(function (locale) {
    var bundle = read("botui/ui/suite/assistant/i18n/" + locale + ".js");
    ["drive-picker-title", "drive-picker-empty", "drive-picker-list-error", "drive-picker-too-big",
      "assistant-attach-from-drive", "attach.duplicate"].forEach(function (key) {
      assert(bundle.indexOf('"' + key + '"') !== -1, locale + " assistant bundle has " + key);
    });
  });
  var html = read("botui/ui/suite/assistant/assistant.html");
  assert(/id="gbDriveAttachDock"/.test(html), "the composer carries the Drive button");
  assert(/data-i18n-aria="assistant-attach-from-drive"/.test(html), "the button is translated");
  assert(/chat-drive-picker\.js/.test(html), "the assistant loads the shared picker");
  assert(/05i_drive_attach\.js/.test(html), "and the module that drives it");
});

check("files-stay-inside-the-size-budget", function () {
  [PICKER, COMPOSER, DRIVE_ATTACH].forEach(function (relative) {
    assert(read(relative).split(/\r?\n/).length < 450, relative + " stays under 450 lines");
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
  console.log("webtest-assistant-drive-attach: " + (checks.length - failed) + "/" + checks.length + " passed");
  process.exitCode = failed ? 1 : 0;
}());
