"use strict";

var h = require("./00_harness");
var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;
var hub = env.hub;
var s = env.sandbox;
var win = env.win;
var doc = env.doc;
var place = env.place;

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function ids(nodes) {
  return nodes.map(function (node) { return node.dataset.itemId; }).join(",");
}

function makeCanvas() {
  if (doc.querySelectorAll) {
    doc.querySelectorAll("#slide-canvas").forEach(function (node) {
      if (node.remove) node.remove();
    });
  }
  var canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  doc.body.appendChild(canvas);
  return canvas;
}

test("#4196 empty Recents leads with onboarding starters, not a no-match error", function () {
  env.reset();
  hub.open();
  assert(hub.category === "recent", "fresh open should stay on Recent");
  assert(hub.grid.querySelector(".sl-insert-empty") === null,
    "empty Recent reused the no-match message");
  assert(hub.grid.querySelector(".sl-insert-recent-empty") !== null,
    "empty Recent has no explanation");
  assert(hub.grid.querySelector(".sl-insert-browse-all") !== null,
    "empty Recent has no browse-all action");
  var cardIds = ids(hub.cards());
  ["layout-content", "layout-title", "layout-blank", "text-body"].forEach(function (id) {
    assert(cardIds.indexOf(id) >= 0, "starter missing from empty Recent: " + id);
  });
  assert(h.text(hub.status) === "<slides-insert-status-ready>",
    "fresh open announced a no-match status");
  var browse = hub.grid.querySelector(".sl-insert-browse-all");
  h.fire(browse, "click", {});
  assert(hub.category === "layouts", "browse-all did not open the full layouts catalog");
  assert(ids(hub.cards()).split(",").length === 6, "layouts catalog lost a layout");
  hub.close();
});

test("#4196 empty Favourites explains itself and offers browse-all; real no-match stays for queries", function () {
  env.reset();
  hub.open();
  hub.setCategory("favorites");
  assert(hub.grid.querySelector(".sl-insert-favorites-empty") !== null,
    "empty Favourites has no explanation");
  assert(hub.grid.querySelector(".sl-insert-empty") === null,
    "empty Favourites showed the no-match message");
  assert(hub.grid.querySelector(".sl-insert-browse-all") !== null,
    "empty Favourites has no way to browse all");
  hub.search.value = "zzzz-no-match";
  h.fire(hub.search, "input", {});
  assert(hub.grid.querySelector(".sl-insert-empty") !== null,
    "an actual query with no results lost the no-match message");
  assert(h.text(hub.status) === "<slides-insert-empty>", "no-match status missing");
  hub.close();
});

test("#4196 search spans categories and folds localized accents/synonyms", function () {
  env.reset();
  hub.open();
  hub.setCategory("layouts");
  hub.search.value = "star";
  h.fire(hub.search, "input", {});
  var found = ids(hub.cards());
  assert(found.indexOf("shape-star") >= 0 && found.indexOf("icon-star") >= 0,
    "cross-category search did not find shapes/icons: " + found);
  assert(found.indexOf("layout-title") < 0, "cross-category search kept unrelated layouts");

  var oldT = win.gbT;
  win.gbT = function (key, fallback) {
    if (key === "slides-insert-layout-title") return "Título";
    return fallback == null ? key : fallback;
  };
  try {
    hub.search.value = "titulo";
    h.fire(hub.search, "input", {});
    assert(ids(hub.cards()).indexOf("layout-title") >= 0,
      "accent-folded localized label search missed layout-title");
    hub.search.value = "textbox";
    h.fire(hub.search, "input", {});
    assert(ids(hub.cards()).indexOf("text-body") >= 0,
      "synonym search missed text-body");
  } finally {
    win.gbT = oldT;
  }
  hub.close();
});

test("#4196 six layouts render distinguishable geometry miniatures", function () {
  env.reset();
  hub.open();
  hub.setCategory("layouts");
  var cards = hub.cards();
  assert(cards.length === 6, "expected six layout cards");
  var signatures = {};
  cards.forEach(function (card) {
    assert(card.className.indexOf("sl-insert-card-layout") >= 0,
      "layout card is not rendered as a miniature: " + card.dataset.itemId);
    var mini = card.querySelector(".sl-insert-mini-layout");
    assert(mini !== null, "layout card has no miniature: " + card.dataset.itemId);
    var elements = card.querySelectorAll(".sl-insert-mini-element");
    var layout = card.dataset.itemId.replace("layout-", "");
    if (layout === "blank") {
      assert(elements.length === 0, "blank layout miniature must be genuinely empty");
      assert(mini.className.indexOf("sl-insert-mini-blank") >= 0, "blank miniature not marked");
    } else {
      assert(elements.length > 0, "layout miniature is blank white: " + layout);
      elements.forEach(function (el) {
        assert(el.style.left && el.style.top && el.style.width && el.style.height,
          "placeholder geometry is missing on " + layout);
        assert(h.text(el).length > 0, "placeholder has no sample text on " + layout);
      });
    }
    signatures[layout] = elements.map(function (el) {
      return [el.dataset.role, el.style.left, el.style.top, el.style.width, el.style.height].join(":");
    }).join("|");
  });
  assert(Object.keys(signatures).length === 6, "not all layouts rendered");
  assert(signatures["two-column"].indexOf("left") >= 0 && signatures["two-column"].indexOf("right") >= 0,
    "two-column miniature lost its two columns");
  assert(signatures.image.indexOf("picture") >= 0, "image miniature lost its picture fill");
  assert(signatures.title !== signatures.content && signatures.content !== signatures.section,
    "layout miniatures are not distinguishable");

  hub.select("layout-two-column");
  var preview = hub.preview.querySelector(".sl-insert-preview-layout");
  assert(preview !== null, "larger layout preview is missing");
  assert(preview.className.indexOf("sl-insert-mini-two_column") >= 0,
    "larger preview does not show the selected layout");
  assert(preview.querySelectorAll(".sl-insert-mini-element").length === 3,
    "larger two-column preview lost placeholder geometry");
  hub.close();
});

test("#4196 title/content starter exposes editable placeholders and blank stays blank", function () {
  env.reset();
  hub.open();
  hub.setCategory("layouts");
  hub.select("layout-content");
  var title = hub.options.querySelector('[data-si-name="title"]');
  var body = hub.options.querySelector('[data-si-name="body"]');
  assert(title !== null && body !== null, "starter slide has no title/content fields");
  assert(title.getAttribute("placeholder") === "<label-title>", "title placeholder is not localized");
  assert(body.getAttribute("placeholder") === "<slides-insert-text-placeholder>",
    "content placeholder is not localized");
  var titleBox = hub.preview.querySelector(".sl-insert-mini-role-title");
  h.fire(titleBox, "click", {});
  assert(doc.activeElement === title, "clicking the preview title did not focus its field");
  title.value = "Quarterly review";
  h.fire(title, "input", {});
  var updated = hub.preview.querySelector(".sl-insert-mini-role-title");
  assert(h.text(updated) === "Quarterly review", "preview did not follow the editable title");
  hub.select("layout-blank");
  assert(hub.options.querySelectorAll(".sl-insert-field").length === 0,
    "blank layout must not add placeholder fields");
  assert(hub.preview.querySelector(".sl-insert-mini-layout").querySelectorAll(".sl-insert-mini-element").length === 0,
    "blank preview must stay empty");
  hub.close();
});

test("#4196 layout action separates New slide from Apply layout and shows relevant guidance", function () {
  env.reset();
  hub.open();
  hub.setCategory("layouts");
  hub.select("layout-two-column");
  assert(hub.insertBtn.getAttribute("data-action") === "new-slide",
    "primary layout action is not identified as a new slide");
  var apply = hub.dialog.querySelector(".sl-insert-apply-layout");
  assert(apply !== null, "no separate Apply layout action");
  assert(apply.getAttribute("data-action") === "apply-layout", "apply action missing identity");
  var note = hub.options.querySelector(".sl-insert-layout-note");
  assert(note !== null && h.text(note) === "<slides-insert-insert-after>",
    "layout guidance is not the new-slide note");
  assert(h.text(note).indexOf("drop-hint") < 0, "layout kept the pointer-drop hint");
  hub.select("shape-rectangle");
  assert(hub.dialog.querySelector(".sl-insert-apply-layout") === null,
    "non-layout item kept the Apply layout action");
  hub.close();
});

asyncTest("#4196 starter slide commits title/content in one action and undoes as one action", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  var canvas = makeCanvas();
  hub.open();
  hub.setCategory("layouts");
  hub.select("layout-content");
  hub.options.querySelector('[data-si-name="title"]').value = "Launch";
  hub.options.querySelector('[data-si-name="body"]').value = "Plan";
  hub.doInsert();
  return flush().then(flush).then(function () {
    assert(env.fetchCalls.length === 1 && env.fetchCalls[0].url === "/api/slides/slide/add",
      "starter slide did not use one slide/add request");
    var body = JSON.parse(env.fetchCalls[0].init.body);
    assert(body.layout === "content" && body.title === "Launch" && body.body === "Plan",
      "starter title/content missing from slide/add");
    assert(place.canUndoInsert() === true, "insertion did not arm one-step undo");
    return place.undoLast();
  }).then(function () {
    assert(env.fetchCalls.length === 2 && env.fetchCalls[1].url === "/api/slides/slide/delete",
      "undo did not remove the inserted slide as one action");
    assert(JSON.parse(env.fetchCalls[1].init.body).slide_index === 1,
      "undo targeted the wrong slide index");
    if (canvas.parentNode) canvas.parentNode.removeChild(canvas);
  });
});

asyncTest("#4196 Apply layout warns, preserves text and only updates geometry", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  var canvas = makeCanvas();
  var element = doc.createElement("div");
  element.className = "sl-element";
  element.dataset.id = "el-1";
  element.dataset.type = "text";
  element.textContent = "Existing content";
  canvas.appendChild(element);
  hub.open();
  hub.setCategory("layouts");
  hub.select("layout-two-column");
  h.fire(hub.dialog.querySelector(".sl-insert-apply-layout"), "click", {});
  assert(hub.dialog.querySelector(".sl-insert-reflow-warning") !== null,
    "Apply layout did not warn before reflowing existing content");
  assert(env.fetchCalls.length === 0, "Apply layout wrote before confirmation");
  h.fire(hub.dialog.querySelector(".sl-insert-apply-confirm"), "click", {});
  return flush().then(flush).then(function () {
    assert(env.fetchCalls.length === 1 && env.fetchCalls[0].url === "/api/slides/element/update",
      "confirmed apply did not update the existing element");
    var body = JSON.parse(env.fetchCalls[0].init.body);
    assert(body.element_id === "el-1" && body.x === 50 && body.y === 40 &&
      body.width === 860 && body.height === 60,
      "apply payload lost geometry: " + JSON.stringify(body));
    assert(body.text === undefined, "apply rewrote existing text");
    assert(env.fetchCalls.every(function (call) { return call.url.indexOf("/delete") < 0; }),
      "apply deleted existing content");
    if (canvas.parentNode) canvas.parentNode.removeChild(canvas);
  });
});

asyncTest("#4196 Text box can be placed by click/drag on the stage without drag-and-drop", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  var canvas = makeCanvas();
  hub.open();
  hub.setCategory("text");
  hub.select("text-body");
  hub.options.querySelector('[data-si-name="text"]').value = "Typed later";
  h.fire(hub.preview.querySelector(".sl-insert-place-stage"), "click", {});
  assert(hub.dialog === null, "stage placement did not close the dialog");
  h.fire(doc, "pointerdown", { target: canvas, clientX: 100, clientY: 80, button: 0 });
  h.fire(doc, "pointermove", { target: canvas, clientX: 300, clientY: 180 });
  h.fire(doc, "pointerup", { target: canvas, clientX: 300, clientY: 180 });
  return flush().then(flush).then(function () {
    assert(env.fetchCalls.length === 1 && env.fetchCalls[0].url === "/api/slides/element/add",
      "stage text placement did not insert one element");
    var body = JSON.parse(env.fetchCalls[0].init.body);
    assert(body.element_type === "text" && body.text === "Typed later", "placed text wrong");
    assert(body.x === 100 && body.y === 80 && body.width === 200 && body.height === 100,
      "drag geometry wrong: " + JSON.stringify(body));
    if (canvas.parentNode) canvas.parentNode.removeChild(canvas);
  });
});

test("#4196 static: miniatures use theme tokens, masters and a small-window collapse", function () {
  var catalog = h.readSuite("slides/modules/10_insert_catalog.js");
  var fields = h.readSuite("slides/modules/11b_insert_fields.js");
  var css = h.readSuite("slides/slides-insert.css");
  assert(catalog.indexOf("siMasterState") >= 0 && catalog.indexOf("SI_LAYOUT_DEFS") >= 0,
    "layout definitions/masters helper missing");
  assert(fields.indexOf("--sl-insert-theme-accent") >= 0 &&
    fields.indexOf("sl-insert-mini-role-") >= 0,
    "theme-aware miniature generation missing");
  assert(css.indexOf("@media (max-width: 900px)") >= 0 &&
    css.indexOf(".sl-insert-preview { display: none; }") >= 0,
    "small-window preview collapse missing");
});
