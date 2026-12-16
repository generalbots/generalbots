"use strict";

/*
 * #3712 — the canvas drop handler must survive the DataTransfer shapes real
 * browsers produce: a DOMStringList (`.contains`, no `.indexOf`), custom MIME
 * types stripped during the drop, a `text/plain` fallback, and a synthetic
 * event where `getData` throws. The server-rendered legacy insert forms are
 * asserted here too because the Node harness cannot boot the Rust router.
 *
 * Run: node botui/ui/suite/tests/webtest-slides-insert.js
 */

var h = require("./00_harness");
var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;
var hub = env.hub;
var place = env.place;
var doc = env.doc;

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function canvas() {
  var node = doc.createElement("div");
  node.id = "slide-canvas";
  doc.body.appendChild(node);
  return node;
}

function dto(types, values) {
  return {
    types: types,
    getData: function (type) {
      return Object.prototype.hasOwnProperty.call(values || {}, type) ? values[type] : "";
    },
  };
}

function mutableDto() {
  var store = {};
  var transfer = {
    types: [],
    effectAllowed: "",
    setData: function (type, value) {
      store[type] = String(value);
      if (transfer.types.indexOf(type) < 0) transfer.types.push(type);
    },
    getData: function (type) {
      return Object.prototype.hasOwnProperty.call(store, type) ? store[type] : "";
    },
  };
  return transfer;
}

function capturePlace(invoke) {
  var original = place.place;
  var args = null;
  var captured = null;
  place.place = function () {
    args = Array.prototype.slice.call(arguments);
    captured = original.apply(place, args);
    return captured;
  };
  try {
    invoke();
  } catch (error) {
    place.place = original;
    throw error;
  }
  return Promise.resolve(captured).then(function () {
    place.place = original;
    return args;
  }, function (error) {
    place.place = original;
    throw error;
  });
}

function dropEvent(target, transfer, x, y) {
  return h.fire(doc, "drop", {
    target: target,
    dataTransfer: transfer,
    clientX: x || 0,
    clientY: y || 0,
  });
}

test("[RUNTIME] #3712 dragover accepts a DOMStringList without indexOf", function () {
  env.reset();
  hub.open();
  var target = canvas();
  var types = {
    0: "application/x-slides-insert",
    length: 1,
    contains: function (name) { return name === "application/x-slides-insert"; },
  };
  var transfer = dto(types, {});
  var event = h.fire(doc, "dragover", { target: target, dataTransfer: transfer });
  assert(event.defaultPrevented === true, "a DOMStringList drag was not accepted");
  assert(transfer.dropEffect === "copy", "drop effect was not set");
  hub.close();
});

asyncTest("[RUNTIME] #3712 a stripped custom MIME type falls back to the dragstart cache", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  hub.setCategory("shapes");
  var card = hub.cards().filter(function (node) {
    return node.dataset.itemId === "shape-star";
  })[0];
  var start = mutableDto();
  h.fire(card, "dragstart", { dataTransfer: start });
  assert(start.effectAllowed === "copy", "dragstart did not mark a copy");
  assert(start.getData("text/plain") === "slides-insert:shape-star",
    "dragstart did not provide the text/plain fallback");

  var target = canvas();
  // The browser exposes no MIME type and no data at drop time.
  var transfer = { types: [], getData: function () { throw new Error("blocked"); } };
  return capturePlace(function () {
    dropEvent(target, transfer, 80, 60);
  }).then(function (args) {
    assert(args && args[0].id === "shape-star", "the cached drag payload was lost");
    assert(JSON.stringify(args[2]) === JSON.stringify({ x: 80, y: 60 }),
      "the pointer position was lost");
    assert(hub._dragPayload === null, "the drag cache must be cleared after a drop");
    assert(hub.dialog === null, "the drop did not close the dialog");
  });
});

asyncTest("[RUNTIME] #3712 a text/plain insert id is accepted", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  var target = canvas();
  var transfer = dto(["text/plain"], { "text/plain": "slides-insert:chart-pie" });
  return capturePlace(function () {
    dropEvent(target, transfer, 10, 20);
  }).then(function (args) {
    assert(args[0].id === "chart-pie", "the text/plain insert id was ignored");
    assert(args[0].kind === "chart", "the wrong catalog item was selected");
  });
});

asyncTest("[RUNTIME] #3712 a text/plain Drive file is treated as an image drop", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse({ url: "/dropped.png" })); });
  hub.open();
  var target = canvas();
  var transfer = dto(["text/plain"], {
    "text/plain": JSON.stringify({ path: "/docs/a.png" }),
  });
  return capturePlace(function () {
    dropEvent(target, transfer, 10, 20);
  }).then(function (args) {
    assert(args[0].id === "media-image", "the Drive drop did not choose the image insert");
    assert(args[1].drivePath === "/docs/a.png", "the Drive path was lost");
  });
});

asyncTest("[RUNTIME] #3712 plain text dropped on the canvas becomes a text element", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  var target = canvas();
  var transfer = dto(["text/plain"], { "text/plain": "Pasted from another window" });
  return capturePlace(function () {
    dropEvent(target, transfer, 10, 20);
  }).then(function (args) {
    assert(args[0].id === "text-body", "plain text did not become a text insert");
    assert(args[1].text === "Pasted from another window", "the dropped text was lost");
  });
});

test("[RUNTIME] #3712 a folder Drive drop is ignored", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  var target = canvas();
  var transfer = dto(["application/x-gb-drive-file"], {
    "application/x-gb-drive-file": JSON.stringify({ path: "/docs", type: "folder" }),
  });
  var before = env.fetchCalls.length;
  dropEvent(target, transfer, 10, 20);
  assert(env.fetchCalls.length === before, "a folder drop issued an insert request");
  assert(hub.dialog !== null, "a folder drop closed the dialog");
  hub.close();
});

test("[STATIC] #3712 legacy modals submit to the server-rendered insert route", function () {
  var forms = h.readRepo(
    "botserver/crates/botslides/src/ui_fragments/toolbar/element_forms.rs",
  );
  assert(forms.indexOf("/suite/slides/forms/insert-apply") >= 0,
    "the legacy forms do not target the server-side insert route");
  assert(forms.indexOf("/api/slides/element/add") === -1,
    "the legacy forms still post form fields to the JSON element API");
  assert(forms.indexOf("hx-target=\"#slides-content\"") >= 0,
    "the legacy insert does not swap the refreshed slide");
  assert(forms.indexOf("afterSlideInsert") === -1,
    "the legacy insert still depends on the JavaScript refresh hook");

  var routes = h.readRepo("botserver/crates/botslides/src/ui_fragments/mod.rs");
  assert(routes.indexOf("/suite/slides/forms/insert-apply") >= 0,
    "the server-side insert route is not registered");

  var handler = h.readRepo("botserver/crates/botslides/src/ui_fragments/legacy_insert.rs");
  ["serde_json::from_slice", "percent_decode", "split_once('=')", "handle_add_element",
    "hx-swap-oob", "load_or_blank"].forEach(function (needle) {
    assert(handler.indexOf(needle) >= 0, "legacy insert path missing " + needle);
  });
});

test("[STATIC] #3712 drop handler normalizes dataTransfer instead of trusting indexOf", function () {
  var source = h.readSuite("slides/modules/12_insert_actions.js");
  assert(source.indexOf("SlidesInsertHub.transferTypes") >= 0,
    "the module has no DataTransfer type normalizer");
  assert(source.indexOf("SlidesInsertHub.dropPayload") >= 0,
    "the module has no drop payload resolver");
  assert(source.indexOf("_dragPayload") >= 0,
    "the module does not cache the dragstart payload");
  assert(source.indexOf("event.dataTransfer.types.indexOf") === -1,
    "the drop handler still assumes types is an Array");
});
