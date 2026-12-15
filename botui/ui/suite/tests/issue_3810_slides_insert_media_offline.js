"use strict";

// #3810 — Slides insert media source switch.
// The four real shipped modules run in the offline harness; the transport and
// Drive resolver are stubbed with synthetic filenames only.
var h = require("./webtest-slides-insert/00_harness");
var asyncTest = h.asyncTest;
var test = h.test;
var assert = h.assert;
var env = h.env;
var s = env.sandbox;
var hub = env.hub;
var place = env.place;

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function failResponse(status) {
  return {
    ok: false,
    status: status || 500,
    json: function () { return Promise.resolve({}); },
  };
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function field(name) {
  return hub.options.querySelector('[data-si-name="' + name + '"]');
}

function typeInto(name, value) {
  var input = field(name);
  assert(input, "missing field " + name);
  input.value = value;
  h.fire(input, "input", {});
  return input;
}

function previewImage() {
  return hub.preview.querySelector(".sl-insert-preview-image");
}

function previewVideo() {
  return hub.preview.querySelector(".sl-insert-preview-video");
}

function lastCall(path) {
  for (var i = env.fetchCalls.length - 1; i >= 0; i -= 1) {
    if (env.fetchCalls[i].url === path) return env.fetchCalls[i];
  }
  return null;
}

function callsTo(path) {
  return env.fetchCalls.filter(function (call) { return call.url === path; });
}

function openMedia(id) {
  hub.open();
  hub.setCategory("media");
  hub.select(id);
}

test("RUNTIME #3810: the video card asks for a video, not an image", function () {
  env.reset();
  openMedia("media-video");
  var names = Array.prototype.map.call(hub.options.querySelectorAll("[data-si-name]"), function (node) {
    return node.dataset.siName;
  }).join(",");
  assert(names === "url,alt", "video form still carries image fields: " + names);
  assert(field("file") === null && field("fit") === null && field("drivePath") === null,
    "video form kept the image-only controls");
  var label = hub.options.querySelector(".sl-insert-field-label");
  assert(h.text(label) === "<slides-insert-video-url-label>", "video URL label is not the video key");
  assert(hub.insertBtn.disabled === true, "video insert must start disabled");
  hub.close();
});

test("RUNTIME #3810: a video link previews as video and enables insertion", function () {
  env.reset();
  openMedia("media-video");
  typeInto("url", "https://qa.invalid/clip.mp4");
  var video = previewVideo();
  assert(video !== null, "supported video link did not render a video preview");
  assert(video.src === "https://qa.invalid/clip.mp4", "video preview src wrong");
  assert(previewImage() === null, "video preview used an image element");
  assert(hub.insertBtn.disabled === false, "supported video did not enable insert");
  assert(hub.optionValues().src === "https://qa.invalid/clip.mp4", "video src not staged");
  hub.close();
});

test("RUNTIME #3810: an unsupported video link stays disabled and explains why", function () {
  env.reset();
  openMedia("media-video");
  typeInto("url", "https://qa.invalid/notes.txt");
  assert(previewVideo() === null && previewImage() === null, "unsupported link rendered a player");
  assert(hub.insertBtn.disabled === true, "unsupported link enabled insert");
  assert(h.text(hub.status) === "<slides-insert-video-unsupported>", "no unsupported message");
  assert(hub.preview.querySelector(".sl-insert-preview-caption") !== null,
    "unsupported preview gave no caption");
  hub.close();
});

asyncTest("RUNTIME #3810: URL → Drive drops the URL picture and submits only the pick", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") return Promise.resolve(okResponse({ url: "/link/B.png" }));
    return Promise.resolve(okResponse());
  });
  openMedia("media-image");
  typeInto("url", "https://qa.invalid/A.png");
  assert(previewImage() && previewImage().src === "https://qa.invalid/A.png", "A did not preview");

  hub.select("media-drive");
  assert(previewImage() === null, "switching to Drive kept A's picture");
  assert(field("url") === null && field("file") === null,
    "the Drive card still exposes the URL and local-file inputs");
  assert(hub.optionValues().src === undefined, "A src leaked into the Drive form");
  assert(hub.insertBtn.disabled === true, "Drive insert enabled before the file resolves");

  typeInto("drivePath", "/B.png");
  return flush().then(flush).then(function () {
    assert(hub.optionCache && hub.optionCache.source === "drive", "Drive pick was not staged");
    var values = hub.optionValues();
    assert(values.src === "http://localhost/link/B.png", "Drive pick did not become B: " + values.src);
    assert(values.drivePath === "/B.png", "Drive pick lost the chosen path");
    assert(JSON.stringify(values).indexOf("qa.invalid/A.png") === -1, "A remained in the options");
    assert(hub.insertBtn.disabled === false, "resolved Drive pick did not enable insert");
    assert(previewImage() && previewImage().src === "http://localhost/link/B.png",
      "Drive pick preview is not B's resolved thumbnail");

    hub.doInsert();
    return flush();
  }).then(function () {
    var add = lastCall("/api/slides/element/add");
    assert(add, "Drive insert did not post an element");
    var body = JSON.parse(add.init.body);
    assert(body.src === "http://localhost/link/B.png", "posted src is not B: " + body.src);
    assert(body.element_type === "image", "Drive image insert changed element type");
    assert(body.drivePath === undefined, "posted payload kept a raw Drive path");
  });
});

asyncTest("RUNTIME #3810: Drive → URL replaces B with the typed link and drops the path", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") return Promise.resolve(okResponse({ url: "/link/B.png" }));
    return Promise.resolve(okResponse());
  });
  openMedia("media-drive");
  typeInto("drivePath", "/B.png");
  return flush().then(flush).then(function () {
    assert(hub.optionValues().src === "http://localhost/link/B.png", "Drive B was not resolved");

    hub.select("media-image");
    assert(previewImage() === null, "switching to URL kept B's picture");
    assert(hub.insertBtn.disabled === true, "URL insert enabled before a link is typed");
    assert(hub.optionValues().src === undefined, "B src leaked into the URL form");

    typeInto("url", "https://qa.invalid/C.png");
    var values = hub.optionValues();
    assert(values.src === "https://qa.invalid/C.png", "typed URL did not become the source");
    assert(values.drivePath === undefined, "Drive path leaked into the URL source");
    assert(JSON.stringify(values).indexOf("link/B.png") === -1, "resolved B leaked into the URL source");
    assert(previewImage() && previewImage().src === "https://qa.invalid/C.png", "C did not preview");
    assert(hub.insertBtn.disabled === false, "typed URL did not enable insert");
    hub.close();
  });
});

asyncTest("RUNTIME #3810: image → video clears the image; image stays an image at commit", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  openMedia("media-image");
  typeInto("url", "https://qa.invalid/P.png");
  assert(previewImage() !== null, "image preview missing before the switch");

  hub.select("media-video");
  assert(previewImage() === null && previewVideo() === null, "image preview survived image → video");
  assert(hub.insertBtn.disabled === true, "video insert enabled by an inherited image src");
  assert(hub.optionValues().src === undefined, "image src leaked into the video form");

  typeInto("url", "https://qa.invalid/clip.mp4");
  return place.place(sFind("media-video"), hub.optionValues()).then(function () {
    var call = lastCall("/api/slides/media");
    assert(call, "video did not post to the slide media endpoint");
    var body = JSON.parse(call.init.body);
    assert(body.presentation_id === "<deck>" && body.slide_index === 0, "video deck/slide wrong");
    assert(body.media.media_type === "video", "video payload media_type is not video");
    assert(body.media.mime === "video/mp4", "video payload mime missing");
    assert(body.media.src === "https://qa.invalid/clip.mp4", "video payload src wrong");
    assert(body.media.width === 480 && body.media.height === 270, "video geometry changed");
    assert(body.element_type === undefined, "video was submitted as a slide element");
    assert(callsTo("/api/slides/element/add").length === 0, "video fell through to element/add");

    return place.place(sFind("media-image"), { src: "https://qa.invalid/P.png", fit: "contain" });
  }).then(function () {
    var body = JSON.parse(lastCall("/api/slides/element/add").init.body);
    assert(body.element_type === "image", "image insert lost its image type");
    assert(body.src === "https://qa.invalid/P.png", "image insert lost its src");
    assert(body.media_type === undefined, "image insert leaked a media type");
    hub.close();
  });
});

asyncTest("RUNTIME #3810: a failed Drive pick clears the choice and stays disabled", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") return Promise.resolve(failResponse(500));
    return Promise.resolve(okResponse());
  });
  openMedia("media-drive");
  typeInto("drivePath", "/missing.png");
  return flush().then(flush).then(function () {
    assert(hub.optionCache === null, "failed pick left a staged source");
    assert(previewImage() === null, "failed pick rendered a preview");
    assert(hub.insertBtn.disabled === true, "failed pick left insert enabled");
    assert(h.text(hub.status) === "<slides-insert-drive-link-failed>", "failed pick gave no error status");

    hub.select("media-image");
    typeInto("url", "https://qa.invalid/ok.png");
    assert(hub.insertBtn.disabled === false, "a later URL choice did not recover the form");
    assert(hub.optionValues().src === "https://qa.invalid/ok.png", "recovered URL not staged");
    hub.close();
  });
});

asyncTest("RUNTIME #3810: close/reopen and a deck change never reuse a cached source", function () {
  env.reset();
  openMedia("media-image");
  typeInto("url", "https://qa.invalid/A.png");
  hub.close();
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  assert(hub.insertBtn.disabled === true, "reopened hub kept the old selection ready");
  assert(hub.optionValues().src === undefined, "reopened hub kept the old src");
  assert(previewImage() === null, "reopened hub kept the old picture");

  typeInto("url", "https://qa.invalid/Z.png");
  s.getSlidesPresentationId = function () { return "<deck2>"; };
  typeInto("alt", "synthetic");
  return place.place(sFind("media-image"), hub.optionValues()).then(function () {
    var body = JSON.parse(lastCall("/api/slides/element/add").init.body);
    assert(body.presentation_id === "<deck2>", "payload used a cached deck id");
    hub.close();
  });
});

test("STATIC #3810: the shipped modules keep video on the media model", function () {
  var catalog = h.readSuite("slides/modules/10_insert_catalog.js");
  var dialog = h.readSuite("slides/modules/11_insert_dialog.js");
  var actions = h.readSuite("slides/modules/12_insert_actions.js");
  var placeSrc = h.readSuite("slides/modules/13_insert_place.js");
  assert(catalog.indexOf("SI_VIDEO_OPTIONS") >= 0, "video has no dedicated option set");
  assert(/media-video[\s\S]{0,160}options: SI_VIDEO_OPTIONS/.test(catalog),
    "the video card does not use the video options");
  assert(dialog.indexOf("sl-insert-preview-video") >= 0, "no video preview element");
  assert(actions.indexOf("slides-insert-drive-required") >= 0, "Drive pick never asks for a file");
  assert(placeSrc.indexOf('"/api/slides/media"') >= 0, "video does not post to the media endpoint");
  assert(placeSrc.indexOf('if (item.kind === "image") {') >= 0,
    "video was folded back into the image payload");
  [catalog, dialog, actions, placeSrc].forEach(function (src, index) {
    assert(!/<script|cdn\.|unpkg|jsdelivr|cdnjs/i.test(src), "remote asset in insert module " + index);
  });
});

function sFind(id) {
  return s.siFind(id);
}

h.finish();
