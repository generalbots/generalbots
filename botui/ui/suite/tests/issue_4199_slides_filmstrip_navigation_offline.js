#!/usr/bin/env node
"use strict";

/*
 * #4199 — Slides filmstrip first click, bulk selection, reorder controls,
 * keyboard/touch navigation and failure/stale handling.
 *
 * Runs the shipped 91_filmstrip.js and 04_events.js against the offline DOM.
 * No server, browser, database or cargo.
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var DECK = "deck-4199";
var passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function fire(node, type, props) {
  var event = Object.assign({
    type: type,
    target: node,
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () { this._stopped = true; }
  }, props || {});
  node.dispatchEvent(event);
  return event;
}

function fireDoc(doc, type, detail, props) {
  var event = Object.assign({
    type: type,
    detail: detail || {},
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () { this._stopped = true; }
  }, props || {});
  doc.dispatchEvent(event);
  return event;
}

function viewHtml(index, total) {
  return '<div class="sl-view" id="slides-view" data-presentation-id="' + DECK +
    '" data-current-slide="' + index + '"><div class="sl-status-bar">Slide ' +
    (index + 1) + " de " + total + "</div></div>";
}

function makeWorld(options) {
  var opts = options || {};
  var doc = createDocument();
  var count = opts.count || 5;
  var app = doc.createElement("div");
  app.id = "slides-app";
  app.className = "gb-app slides-app";
  doc.body.appendChild(app);
  var sidebar = doc.createElement("aside");
  sidebar.className = "slides-sidebar";
  sidebar.id = "slides-sidebar";
  app.appendChild(sidebar);
  var host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  host.className = "sidebar-content";
  sidebar.appendChild(host);
  var rail = doc.createElement("div");
  rail.className = "sl-thumb-rail";
  rail.setAttribute("data-deck-id", DECK);
  host.appendChild(rail);
  var thumbs = [];
  for (var i = 0; i < count; i += 1) {
    var thumb = doc.createElement("div");
    thumb.className = "sl-thumb";
    thumb.setAttribute("data-index", String(i));
    thumb.setAttribute("data-slide", String(i));
    thumb.setAttribute("data-thumb-key", "slide-" + i);
    var actions = doc.createElement("div");
    actions.setAttribute("style", "position:absolute;top:4px;right:4px;");
    var duplicate = doc.createElement("button");
    duplicate.setAttribute("type", "button");
    duplicate.setAttribute("title", "Duplicate slide");
    actions.appendChild(duplicate);
    var remove = doc.createElement("button");
    remove.setAttribute("type", "button");
    remove.setAttribute("title", "Delete slide");
    actions.appendChild(remove);
    thumb.appendChild(actions);
    var label = doc.createElement("div");
    label.textContent = "Slide " + (i + 1);
    thumb.appendChild(label);
    var preview = doc.createElement("div");
    preview.className = "sl-thumb-preview";
    preview.textContent = "preview-" + i;
    thumb.appendChild(preview);
    rail.appendChild(thumb);
    thumbs.push(thumb);
  }
  var content = doc.createElement("div");
  content.id = "slides-content";
  content.className = "slides-content";
  content.innerHTML = opts.initialViewHtml || viewHtml(0, count);
  app.appendChild(content);
  var canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  content.appendChild(canvas);
  var status = doc.createElement("div");
  status.id = "slides-tools-status";
  status.className = "slides-tools-status";
  status.setAttribute("role", "status");
  status.setAttribute("aria-live", "polite");
  app.appendChild(status);

  var calls = [];
  var fetches = [];
  var win = {
    gbT: function (key, fallback, params) {
      var text = fallback == null ? key : fallback;
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          text = String(text).split("{" + name + "}").join(String(params[name]));
          text = String(text).split("{$" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
    setTimeout: function (fn) { if (typeof fn === "function") fn(); return 1; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    addEventListener: function () {},
    removeEventListener: function () {},
    getSlidesPresentationId: function () { return DECK; },
    refreshSlideView: function () {},
    __SLIDES_PRESENTATION_ID: DECK,
    GBShared: { auth: { headers: function (headers) { return headers || {}; } } }
  };
  if (opts.htmx !== false) {
    win.htmx = {
      process: function () {},
      ajax: function (method, url, config) {
        var cfg = {
          headers: Object.assign({}, (config && config.headers) || {}),
          path: "/suite/slides/fragments/presentation-view",
          parameters: {}
        };
        fireDoc(doc, "htmx:configRequest", cfg);
        var call = { method: method, url: url, options: config || {}, config: cfg };
        calls.push(call);
        return call;
      }
    };
  }
  if (opts.fetch) {
    win.fetch = function (url, init) {
      fetches.push({ url: url, init: init || {} });
      return opts.fetch(url, init, fetches.length);
    };
  }
  var sandbox = {
    window: win,
    document: doc,
    console: { log: function () {}, warn: function () {}, error: function () {} },
    setTimeout: win.setTimeout,
    clearTimeout: win.clearTimeout,
    setInterval: win.setInterval,
    clearInterval: win.clearInterval,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    isNaN: isNaN,
    parseInt: parseInt,
    encodeURIComponent: encodeURIComponent
  };
  if (win.fetch) sandbox.fetch = win.fetch;
  win.window = win;
  var context = vm.createContext(sandbox);
  ["slides/modules/91a_thumb_window.js",
   "slides/modules/91d_thumb_window_dom.js",
   "slides/modules/91e_thumb_window_bind.js",
   "slides/modules/04_events.js",
   "slides/modules/91_filmstrip.js"].forEach(function (rel) {
    vm.runInContext(readSuite(rel), context, { filename: rel });
  });
  return {
    doc: doc,
    win: win,
    thumbs: thumbs,
    host: host,
    content: content,
    status: status,
    calls: calls,
    fetches: fetches,
    filmstrip: win.GBSlidesFilmstrip,
    bar: function () { return doc.getElementById("sl-filmstrip-bar"); },
    live: function () { return doc.getElementById("sl-filmstrip-live"); }
  };
}

function respondSuccess(world, call, index) {
  var target = world.doc.getElementById("slides-content");
  var before = {
    target: target,
    requestConfig: call.config,
    serverResponse: viewHtml(index, world.thumbs.length),
    shouldSwap: true,
    successful: true
  };
  fireDoc(world.doc, "htmx:beforeSwap", before);
  if (!before.shouldSwap) return false;
  target.innerHTML = before.serverResponse;
  fireDoc(world.doc, "htmx:afterSwap", { target: target, requestConfig: call.config });
  fireDoc(world.doc, "htmx:afterRequest", {
    target: target,
    requestConfig: call.config,
    successful: true
  });
  return true;
}

function respondInvalid(world, call) {
  var target = world.doc.getElementById("slides-content");
  var before = {
    target: target,
    requestConfig: call.config,
    serverResponse: '<div id="sl-error" class="gb-state-error">Erro:</div>',
    shouldSwap: true,
    successful: true
  };
  fireDoc(world.doc, "htmx:beforeSwap", before);
  if (before.shouldSwap) target.innerHTML = before.serverResponse;
  fireDoc(world.doc, "htmx:afterRequest", {
    target: target,
    requestConfig: call.config,
    successful: true
  });
  return before.shouldSwap;
}

function pointerSelect(thumb, modifiers) {
  var props = Object.assign({ button: 0, clientX: 10, clientY: 10 }, modifiers || {});
  fire(thumb, "pointerdown", props);
  fire(thumb, "pointerup", props);
}

var tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("[RUNTIME] one normal tap/click navigates once with no selection, bar, reorder or save", function () {
  var world = makeWorld();
  var filmstrip = world.filmstrip;
  check(world.thumbs[0].classList.contains("active"), "initial active thumb follows the canvas");
  check(world.bar().hidden === true, "the reorder bar starts hidden");
  pointerSelect(world.thumbs[3], { clientX: 12, clientY: 12 });
  check(world.calls.length === 0, "pointerdown/up alone does not navigate before click");
  fire(world.thumbs[3], "click");
  check(world.calls.length === 1, "one click issues exactly one navigation request");
  check(world.calls[0].url.indexOf("slide=3") !== -1, "the request targets the clicked slide");
  check(filmstrip.selection().length === 0, "simple navigation does not create a bulk selection");
  check(world.bar().hidden === true, "simple navigation does not show reorder controls");
  check(filmstrip.isOrderDirty() === false, "simple navigation records no pending order");
  check(!world.thumbs[0].classList.contains("active"), "previous thumb is no longer current");
  check(world.thumbs[3].classList.contains("active"), "clicked thumb is the current slide");
  check(world.thumbs[3].getAttribute("aria-current") === "true", "current slide is announced semantically");
  check(world.live().textContent === "Slide 4 / 5", "live region announces the position");
  check(respondSuccess(world, world.calls[0], 3) === true, "valid response swaps");
  check(world.content.textContent.indexOf("Slide 4 de 5") !== -1, "footer/canvas view shows the requested slide");
  check(filmstrip.selection().length === 0 && world.bar().hidden === true,
    "successful navigation still has no bulk selection or bar");
  fire(world.thumbs[3].querySelector("button"), "click");
  check(world.calls.length === 1, "delete/duplicate controls stay out of navigation");
});

test("[RUNTIME] ctrl/shift multi-select shows controls; Save order stays disabled until a move", function () {
  var reorderPayloads = [];
  var world = makeWorld({
    fetch: function (url, init) {
      reorderPayloads.push({ url: url, body: JSON.parse(init.body) });
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ ok: true }); } });
    }
  });
  var filmstrip = world.filmstrip;
  pointerSelect(world.thumbs[1], { ctrlKey: true });
  check(filmstrip.selection().length === 1, "ctrl-click toggles one thumb");
  check(world.calls.length === 0, "ctrl-click does not navigate");
  check(world.bar().hidden === true, "a single selection does not show reorder controls");
  pointerSelect(world.thumbs[3], { ctrlKey: true });
  check(filmstrip.selection().length === 2, "second ctrl-click adds to the selection");
  check(world.bar().hidden === false, "real multi-selection shows the action bar");
  check(world.bar().querySelector(".sl-filmstrip-count").textContent === "2 slides selected",
    "the bar counts the real bulk selection");
  var saveButton = world.bar().querySelector('[data-film="save"]');
  check(saveButton.textContent === "Save order", "Save has a specific label");
  check(saveButton.disabled === true, "Save order is disabled before any order change");
  check(world.bar().querySelector('[data-film="undo"]').disabled === true,
    "Undo is disabled before any order change");
  pointerSelect(world.thumbs[0], { shiftKey: true });
  check(filmstrip.selection().length === 4, "shift-click selects the range from the anchor");
  pointerSelect(world.thumbs[1], { ctrlKey: true });
  check(filmstrip.selection().length === 3, "ctrl-click removes a selected thumb");
  fire(world.thumbs[0], "keydown", { key: "Escape" });
  check(filmstrip.selection().length === 0, "Escape clears bulk selection");
  check(world.bar().hidden === true, "clearing selection hides the bar");
  check(world.calls.length === 0 && reorderPayloads.length === 0,
    "bulk selection alone never navigates or saves");

  pointerSelect(world.thumbs[1], { ctrlKey: true });
  pointerSelect(world.thumbs[3], { ctrlKey: true });
  fire(world.bar().querySelector('[data-film="before"]'), "click");
  check(filmstrip.isOrderDirty() === true, "moving a block records a pending order");
  check(saveButton.disabled === false, "Save order enables after a real move");
  var afterMove = world.host.querySelectorAll(".sl-thumb").map(function (thumb) {
    return thumb.getAttribute("data-thumb-key");
  });
  check(afterMove.join(",") === "slide-1,slide-3,slide-0,slide-2,slide-4", "the block moved before the first slide");
  fire(saveButton, "click");
  return flush().then(function () {
    check(reorderPayloads.length === 1, "Save posts one reorder request");
    check(reorderPayloads[0].url === "/api/slides/slide/reorder", "reorder endpoint is used only on Save");
    check(reorderPayloads[0].body.slide_order.join(",") === "1,3,0,2,4",
      "payload keeps the original indices in the new order");
    check(saveButton.disabled === true, "Save order disables again after saving");
    check(world.calls.length === 0, "reordering does not navigate the canvas");
  });
});

test("[RUNTIME] pointer movement past the drag threshold suppresses the trailing click", function () {
  var world = makeWorld();
  fire(world.thumbs[2], "pointerdown", { button: 0, clientX: 10, clientY: 10 });
  fireDoc(world.doc, "pointermove", { clientX: 40, clientY: 10 });
  fireDoc(world.doc, "pointerup", { clientX: 40, clientY: 10 });
  fire(world.thumbs[2], "click");
  check(world.calls.length === 0, "a drag gesture does not trigger navigation");
  check(world.filmstrip.selection().length === 0, "a drag on an unselected thumb does not leave a selection");
  pointerSelect(world.thumbs[2], { clientX: 20, clientY: 20 });
  fire(world.thumbs[2], "click");
  check(world.calls.length === 1, "the next simple tap navigates normally");
});

test("[RUNTIME] keyboard arrows/Home/End, Shift range, Ctrl toggle and Escape", function () {
  var world = makeWorld();
  var filmstrip = world.filmstrip;
  var thumb0 = world.thumbs[0];
  fire(thumb0, "keydown", { key: "ArrowDown" });
  check(world.calls.length === 1 && world.calls[0].url.indexOf("slide=1") !== -1,
    "ArrowDown navigates to the next slide once");
  check(world.doc.activeElement === world.thumbs[1], "focus follows the active slide key");
  check(world.thumbs[1].classList.contains("active"), "keyboard navigation updates the current thumb");
  check(world.live().textContent === "Slide 2 / 5", "keyboard navigation announces position");
  fire(world.thumbs[1], "keydown", { key: "End" });
  check(world.calls.length === 2 && world.calls[1].url.indexOf("slide=4") !== -1, "End jumps to the last slide");
  fire(world.thumbs[4], "keydown", { key: "Home" });
  check(world.calls.length === 3 && world.calls[2].url.indexOf("slide=0") !== -1, "Home jumps to the first slide");
  fire(world.thumbs[0], "keydown", { key: "End", shiftKey: true });
  check(filmstrip.selection().length === 5, "Shift+End selects the range from the anchor");
  check(world.calls.length === 3, "range selection does not navigate");
  fire(world.thumbs[4], "keydown", { key: "Enter", ctrlKey: true });
  check(filmstrip.selection().length === 4, "Ctrl+Enter toggles one thumb");
  fire(world.thumbs[4], "keydown", { key: "Escape" });
  check(filmstrip.selection().length === 0 && world.bar().hidden === true,
    "Escape clears keyboard multi-selection");
});

test("[RUNTIME] failed slide load keeps the previous page, rolls back current and offers retry", function () {
  var world = makeWorld();
  var filmstrip = world.filmstrip;
  var original = world.content.innerHTML;
  fire(world.thumbs[2], "click");
  check(world.calls.length === 1, "click requests the slide");
  check(world.thumbs[2].classList.contains("active"), "optimistic current thumb while loading");
  var swapped = respondInvalid(world, world.calls[0]);
  check(swapped === false, "an error fragment is never swapped into the canvas");
  check(world.content.innerHTML === original, "previous page markup is preserved");
  check(world.thumbs[0].classList.contains("active") && !world.thumbs[2].classList.contains("active"),
    "current highlight rolls back to the previous slide");
  check(filmstrip.current() === "slide-0", "filmstrip current key rolls back");
  check(world.status.textContent.indexOf("current deck was not changed") !== -1,
    "failure explains that the previous page was kept");
  var retry = world.status.querySelector(".sl-nav-retry");
  check(!!retry, "a retry control is offered");
  fire(retry, "click");
  check(world.calls.length === 2 && world.calls[1].url.indexOf("slide=2") !== -1,
    "retry re-requests the same slide");
  check(respondSuccess(world, world.calls[1], 2) === true, "retry success swaps the view");
  check(world.content.textContent.indexOf("Slide 3 de 5") !== -1, "retry shows the requested slide");
  check(world.status.querySelector(".sl-nav-retry") === null, "success clears the retry control");
});

test("[RUNTIME] stale completion after rapid clicks cannot replace the newer slide", function () {
  var world = makeWorld();
  fire(world.thumbs[1], "click");
  fire(world.thumbs[3], "click");
  check(world.calls.length === 2, "two rapid clicks issue two requests");
  check(world.thumbs[3].classList.contains("active"), "newest clicked thumb owns the current state");
  check(respondSuccess(world, world.calls[1], 3) === true, "newer response swaps");
  check(world.content.textContent.indexOf("Slide 4 de 5") !== -1, "newer slide is on the page");
  check(respondSuccess(world, world.calls[0], 1) === false, "older completion is rejected before swap");
  check(world.content.textContent.indexOf("Slide 4 de 5") !== -1, "stale response leaves the newer page intact");
  check(world.thumbs[3].classList.contains("active") && !world.thumbs[1].classList.contains("active"),
    "stale completion does not move the current highlight");
  check(world.filmstrip.current() === "slide-3", "stable slide key remains the newer slide");
});

test("[STATIC] filmstrip CSS keeps the bar stable and controls/section badges off the number/preview", function () {
  var css = readSuite("slides/slides-filmstrip.css");
  check(/\.sl-filmstrip-bar\s*\{[^}]*position:\s*absolute/s.test(css),
    "the reorder bar overlays instead of pushing the rail");
  check(/\.sl-thumb-actions\s*\{[^}]*position:\s*static\s*!important/s.test(css),
    "thumbnail actions are moved out of the preview hit area");
  check(/\[data-section-name\]::after\s*\{[^}]*position:\s*static\s*!important/s.test(css),
    "section badges no longer overlap the slide number");
  var js = readSuite("slides/modules/91_filmstrip.js");
  check(js.indexOf("data-thumb-key") !== -1, "filmstrip current/selection keys use the stable thumb key");
  check(js.indexOf("slides-filmstrip-save-order") !== -1, "Save order has a specific label key");
  check(js.indexOf("Escape") !== -1 && js.indexOf("Home") !== -1 && js.indexOf("End") !== -1,
    "keyboard navigation implements Escape/Home/End");
});

(async function () {
  var failed = 0;
  for (var i = 0; i < tests.length; i += 1) {
    try {
      await tests[i].fn();
      console.log("[PASS] " + tests[i].name);
    } catch (error) {
      failed += 1;
      console.log("[FAIL] " + tests[i].name + " :: " + (error && error.message ? error.message : error));
    }
  }
  console.log("\npassed " + passed + " checks, failed tests " + failed);
  process.exitCode = failed ? 1 : 0;
})();
