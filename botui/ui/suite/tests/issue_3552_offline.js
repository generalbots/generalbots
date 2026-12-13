#!/usr/bin/env node
"use strict";

/*
 * #3552 — style-loading matrix, window surface contracts and CSS leak guards.
 *
 * Offline only: reads the shipped fragments/CSS from disk and drives the real
 * window-manager modules in the shared tiny-DOM sandbox. No server, browser,
 * network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3552_offline.js
 */

var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var SUITE = path.resolve(__dirname, "..");
var SELECTED = ["designer", "clock", "weather", "calculator", "timer", "notepad", "plugins", "recycle"];
var TOKEN_FILES = [
  "css/identity-tokens.css",
  "identity/tokens.css",
  "css/palette-tokens.css",
  "css/palette-tokens-part2.css",
];

function repo(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function suiteFile(rel) { return path.join(SUITE, rel); }
function routeFor(id) {
  var registry = src("js/window-manager/01_registry.js");
  var match = new RegExp('id: "' + id + '"[^\\n]*hxGet: "([^"]+)"').exec(registry);
  assert(match, "registry has no route for " + id);
  return match[1];
}
function routeFile(route) {
  return path.join(SUITE, route.replace(/^\/suite\//, "").split("?")[0]);
}
function cssPath(href, base) {
  var clean = href.split("?")[0].split("#")[0];
  assert(!/^(https?:)?\/\//.test(clean), "external stylesheet leaked: " + href);
  if (clean.charAt(0) === "/") {
    assert(clean.indexOf("/suite/") === 0, "stylesheet outside /suite: " + href);
    return path.join(SUITE, clean.replace(/^\/suite\//, ""));
  }
  return path.resolve(base, clean);
}
function linkHrefs(html) {
  var hrefs = [];
  var tags = html.match(/<link\b[^>]*>/gi) || [];
  tags.forEach(function (tag) {
    if (!/rel\s*=\s*["']stylesheet["']/i.test(tag)) return;
    var match = /href\s*=\s*["']([^"']+)["']/i.exec(tag);
    if (match) hrefs.push(match[1]);
  });
  return hrefs;
}
function cssGraph(file, seen, depth) {
  if (seen[file] || (depth || 0) > 6) return [];
  seen[file] = true;
  assert(fs.existsSync(file), "missing stylesheet " + path.relative(SUITE, file));
  var text = fs.readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  var files = [file];
  var re = /@import\s+(?:url\(\s*)?(["']?)([^"')]+)\1\s*\)?[^;]*;/gi;
  var match;
  while ((match = re.exec(text)) !== null) {
    files = files.concat(cssGraph(cssPath(match[2].trim(), path.dirname(file)), seen, (depth || 0) + 1));
  }
  return files;
}
function styleFilesFor(route) {
  var hrefs = linkHrefs(fs.readFileSync(routeFile(route), "utf8"));
  assert(hrefs.length > 0, "no stylesheet link for " + route);
  var keys = hrefs.map(function (href) { return href.split("?")[0]; });
  keys.forEach(function (key) {
    assert(keys.filter(function (other) { return other === key; }).length === 1,
      "stylesheet loaded twice on " + route + ": " + key);
  });
  var seen = {};
  var files = [];
  hrefs.forEach(function (href) { files = files.concat(cssGraph(cssPath(href), seen, 0)); });
  return files;
}
function tokenDefinitions(files) {
  var defs = {};
  TOKEN_FILES.forEach(function (name) {
    var file = suiteFile(name);
    if (!fs.existsSync(file)) return;
    var text = fs.readFileSync(file, "utf8");
    var re = /(--id-[a-z0-9-]+)\s*:/g;
    var match;
    while ((match = re.exec(text)) !== null) defs[match[1]] = true;
  });
  files.forEach(function (file) {
    var text = fs.readFileSync(file, "utf8");
    var re = /(--id-[a-z0-9-]+)\s*:/g;
    var match;
    while ((match = re.exec(text)) !== null) defs[match[1]] = true;
  });
  return defs;
}

// ----- style-loading matrix ------------------------------------------------

test("style matrix resolves every selected app sheet exactly once", function () {
  SELECTED.forEach(function (id) {
    var files = styleFilesFor(routeFor(id));
    files.forEach(function (file) {
      assert(/\.css$/.test(file), id + " loads a non-CSS asset: " + file);
    });
  });
});

test("selected app fragments declare the owning surface", function () {
  SELECTED.forEach(function (id) {
    var html = fs.readFileSync(routeFile(routeFor(id)), "utf8");
    assert(html.indexOf('data-gb-app="' + id + '"') !== -1,
      id + " fragment does not declare data-gb-app=" + id);
  });
  var designer = repo("botui/ui/suite/designer.html");
  assert((designer.match(/\/suite\/designer\.css/g) || []).length === 1,
    "Designer loads designer.css once");
});

test("no selected app leaves an unresolved identity token", function () {
  SELECTED.forEach(function (id) {
    var files = styleFilesFor(routeFor(id));
    var defs = tokenDefinitions(files);
    files.forEach(function (file) {
      var text = fs.readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
      var re = /var\(\s*(--id-[a-z0-9-]+)\s*\)/g;
      var match;
      while ((match = re.exec(text)) !== null) {
        assert(defs[match[1]], id + " uses unresolved token " + match[1] + " in " + path.basename(file));
      }
    });
  });
});

test("selected app CSS never paints the shell or another window", function () {
  SELECTED.forEach(function (id) {
    styleFilesFor(routeFor(id)).forEach(function (file) {
      var rel = path.relative(SUITE, file).replace(/\\/g, "/");
      if (rel.indexOf("css/") === 0 || rel.indexOf("identity/") === 0 || rel.indexOf("js/") === 0) return;
      var text = fs.readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
      assert(!/^\s*\*\s*[,{]/m.test(text), id + " leaks a global universal reset in " + path.basename(file));
      assert(!/^\s*body\s*\{/m.test(text), id + " leaks a global body rule in " + path.basename(file));
      assert(!/^\s*:root\s*\{/m.test(text), id + " leaks root variables in " + path.basename(file));
    });
  });
});

// ----- window-manager contracts -------------------------------------------

function managerSandbox() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.location = { search: "", href: "" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.sessionStorage = {
    getItem: function () { return null; },
    setItem: function () {},
    removeItem: function () {},
  };
  sandbox.context.requestAnimationFrame = function (fn) { return sandbox.context.setTimeout(fn); };
  sandbox.context.requestIdleCallback = undefined;
  sandbox.context.fetch = function () { return Promise.resolve({ ok: false }); };
  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/01b_compat.js", sandbox);
  load("js/window-manager/02_class_core.js", sandbox);
  load("js/window-manager/03_window_chrome.js", sandbox);
  var WM = sandbox.context.__GBWindowManager;
  return { doc: doc, sandbox: sandbox, WM: WM, wm: new WM.WindowManager() };
}
function bodyFor(boot, id) {
  var body = boot.doc.createElement("div");
  body.id = "window-body-" + id;
  body.setAttribute("id", body.id);
  body.dataset.windowId = id;
  var content = boot.doc.createElement("div");
  content.className = "gb-window-content";
  body.querySelector = function (selector) {
    return selector === ".gb-window-content" ? content : null;
  };
  body.querySelectorAll = function (selector) {
    if (selector.indexOf("script") >= 0) return [];
    return body.links || [];
  };
  body.links = [];
  boot.doc._ids[body.id] = body;
  return body;
}
function windowElFor(boot, id, width) {
  var el = boot.doc.createElement("div");
  el.id = "window-" + id;
  el.getBoundingClientRect = function () { return { width: width }; };
  boot.doc._ids[el.id] = el;
  return el;
}
function linkStub() {
  return { sheet: null, handlers: {}, addEventListener: function (type, fn) { this.handlers[type] = fn; } };
}

test("cold launch reports loading, then ready, before revealing content", function () {
  var boot = managerSandbox();
  var body = bodyFor(boot, "clock");
  boot.wm._injectBodyContent("clock", '<div class="gb-clock" data-gb-app="clock">ready</div>');
  assert(body.getAttribute("data-gb-window-app") === "clock", "cold launch scopes the body");
  assert(body.getAttribute("data-gb-window-style") === "loading", "cold launch starts in loading state");
  assert(body.innerHTML.indexOf("gb-window-loading") !== -1, "cold launch shows the loading gate");
  flush(boot.sandbox, 4);
  assert(body.classList.contains("gb-window-ready"), "cold launch reveals once styles are ready");
  assert(body.getAttribute("data-gb-window-style") === "ready", "cold launch records ready state");
});

test("a failed or stalled stylesheet stays diagnosable", function () {
  var boot = managerSandbox();
  var body = bodyFor(boot, "clock");
  var failed = linkStub();
  body.links = [failed];
  boot.wm._revealWhenReady(body);
  failed.handlers.error();
  flush(boot.sandbox, 4);
  assert(body.getAttribute("data-gb-window-style") === "failed", "missing CSS is reported as failed");

  body = bodyFor(boot, "clock-timeout");
  body.links = [linkStub()];
  boot.wm._revealWhenReady(body);
  flush(boot.sandbox, 4);
  assert(body.getAttribute("data-gb-window-style") === "timed-out", "a stalled CSS load is reported");
  assert(body.classList.contains("gb-window-ready"), "the window still reveals readable text");
});

test("restoring a window re-scopes and re-checks its styles", function () {
  var boot = managerSandbox();
  var body = bodyFor(boot, "weather");
  boot.wm._injectBodyContent("weather", '<div data-gb-app="weather">weather</div>');
  flush(boot.sandbox, 4);
  assert(body.classList.contains("gb-window-ready"), "restore starts from a ready window");
  body.classList.remove("gb-window-ready");
  boot.wm._ensureWindowStyles("weather");
  flush(boot.sandbox, 4);
  assert(body.classList.contains("gb-window-ready"), "restore re-runs the style gate");
  boot.wm._injectBodyContent("weather", '<div data-gb-app="weather">weather again</div>');
  assert(body.getAttribute("data-gb-window-app") === "weather", "re-injection keeps the owning app");
  assert(!body.classList.contains("gb-window-ready"), "re-injection clears the stale ready state");
  flush(boot.sandbox, 4);
  assert(body.getAttribute("data-gb-window-style") === "ready", "the reused surface finishes ready");
  assert(boot.wm._windowAppId("designer-42") === "designer", "dynamic window ids resolve to the base app");
});

test("narrow windows get a width contract independent of the viewport", function () {
  var boot = managerSandbox();
  var win = windowElFor(boot, "timer", 390);
  boot.wm.openWindows.push({ id: "timer" });
  boot.wm._syncWindowWidthState("timer");
  assert(win.classList.contains("gb-window-narrow"), "390px window is narrow");
  assert(win.getAttribute("data-gb-window-width") === "narrow", "narrow state is exposed");
  win.getBoundingClientRect = function () { return { width: 1200 }; };
  boot.wm._syncWindowWidthState("timer");
  assert(!win.classList.contains("gb-window-narrow"), "1200px window drops the narrow contract");
  assert(win.getAttribute("data-gb-window-width") === "wide", "wide state is exposed");
  var partial = src("css/desktop/windows-partials/07_window_surface.css");
  ["gb-window-narrow", "data-gb-window-style", "data-gb-window-app", "isolation"].forEach(function (token) {
    assert(partial.indexOf(token) !== -1, "window surface contract covers " + token);
  });
  assert(src("css/desktop/windows.css").indexOf("07_window_surface.css") !== -1,
    "windows.css ships the surface contract");
  assert(repo("botui/ui/suite/desktop.html").indexOf("windows.css?v=16") !== -1,
    "desktop shell requests the new window styles");
});

h.finish();
