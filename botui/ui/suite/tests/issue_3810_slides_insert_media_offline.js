"use strict";

// #3810 — Slides insert media source switch.
// Complements issue_3810_slides_media_source_switch_offline.js (URL <-> Drive)
// with the remaining cases: the video card and a failed Drive pick. The four
// real shipped modules run in the offline harness; transport and the Drive
// resolver are stubbed with synthetic filenames only.
var h = require("./webtest-slides-insert/00_harness");
var asyncTest = h.asyncTest;
var test = h.test;
var assert = h.assert;
var env = h.env;
var s = env.sandbox;
var hub = env.hub;
var place = env.place;

var URL_A = "https://qa.invalid/A.png";
var DRIVE_B = "/B.png";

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

function sourceKeys(values) {
  return Object.keys(values || {}).filter(function (key) {
    return key === "src" || key === "url" || key === "drivePath" || key === "file";
  }).sort().join(",");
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

function attach() {
  h.fire(hub.options.querySelector(".sl-insert-resolve"), "click", {});
}

test("RUNTIME #3810: the video card asks for a video, not an image", function () {
  env.reset();
  openMedia("media-video");
  var names = Array.prototype.map.call(hub.options.querySelectorAll("[data-si-name]"), function (node) {
    return node.dataset.siName;
  }).join(",");
  assert(names === "url,alt", "video form still carries image fields: " + names);
  assert(field("file") === null && field("fit") === null, "video form kept the image-only controls");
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
  typeInto("url", URL_A);
  assert(previewImage() && previewImage().src === URL_A, "A did not preview");

  hub.select("media-drive");
  assert(previewImage() === null, "switching to Drive kept A's picture");
  assert(hub.optionCache === null, "switching to Drive kept A's cache");
  assert(sourceKeys(hub.optionValues()) === "", "A src leaked into the Drive form");
  assert(hub.insertBtn.disabled === true, "Drive insert enabled before a file is chosen");

  typeInto("drivePath", DRIVE_B);
  assert(hub.optionValues().drivePath === DRIVE_B, "Drive pick was not staged");
  assert(hub.insertBtn.disabled === false, "chosen Drive path did not enable insert");

  hub.doInsert();
  return flush().then(flush).then(function () {
    var share = lastCall("/api/files/share-link");
    assert(share && JSON.parse(share.init.body).path === DRIVE_B,
      "share-link did not resolve the chosen Drive file");
    var add = lastCall("/api/slides/element/add");
    assert(add, "Drive insert did not post an element");
    var body = JSON.parse(add.init.body);
    assert(body.src === "http://localhost/link/B.png", "posted src is not B: " + body.src);
    assert(body.element_type === "image", "Drive image insert changed element type");
    assert(JSON.stringify(body).indexOf("qa.invalid/A.png") === -1, "A leaked into the insert");
  });
});

asyncTest("RUNTIME #3810: Drive → URL replaces B with the typed link and drops the path", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") return Promise.resolve(okResponse({ url: "/link/B.png" }));
    return Promise.resolve(okResponse());
  });
  openMedia("media-drive");
  typeInto("drivePath", DRIVE_B);
  attach();
  return flush().then(flush).then(function () {
    assert(previewImage() && previewImage().src === "http://localhost/link/B.png",
      "Drive B was not attached as a preview");

    hub.select("media-image");
    assert(previewImage() === null, "switching to URL kept B's picture");
    assert(hub.optionCache === null, "switching to URL kept B's cache");
    assert(hub.insertBtn.disabled === true, "URL insert enabled before a link is typed");
    assert(sourceKeys(hub.optionValues()) === "", "B source leaked into the URL form");

    typeInto("url", "https://qa.invalid/C.png");
    assert(hub.optionValues().src === "https://qa.invalid/C.png", "typed URL did not replace B");
    assert(hub.optionValues().drivePath === undefined || hub.optionValues().drivePath === "",
      "Drive path leaked into the URL source");
    assert(previewImage() && previewImage().src === "https://qa.invalid/C.png", "C did not preview");

    env.fetchCalls.length = 0;
    hub.doInsert();
    return flush().then(flush);
  }).then(function () {
    assert(callsTo("/api/files/share-link").length === 0, "URL insert called share-link");
    var body = JSON.parse(lastCall("/api/slides/element/add").init.body);
    assert(body.src === "https://qa.invalid/C.png", "posted src is not C: " + body.src);
    assert(JSON.stringify(body).indexOf("link/B.png") === -1, "B leaked into the URL insert");
  });
});

asyncTest("RUNTIME #3810: image → video clears the image; video posts a video payload", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  openMedia("media-image");
  typeInto("url", "https://qa.invalid/P.png");
  assert(previewImage() !== null, "image preview missing before the switch");

  hub.select("media-video");
  assert(previewImage() === null && previewVideo() === null, "image preview survived image → video");
  assert(hub.insertBtn.disabled === true, "video insert enabled by an inherited image src");
  assert(sourceKeys(hub.optionValues()) === "", "image src leaked into the video form");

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

asyncTest("RUNTIME #3810: an unsupported video is rejected again at commit", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  return place.place(sFind("media-video"), { src: "https://qa.invalid/notes.txt" }).then(function () {
    throw new Error("an unsupported video link must not be inserted");
  }, function (error) {
    assert(error.message === "<slides-insert-video-unsupported>", "unexpected commit error");
    assert(env.fetchCalls.length === 0, "unsupported video reached the network");
  });
});

asyncTest("RUNTIME #3810: a failed Drive pick inserts nothing and stays recoverable", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") return Promise.resolve(failResponse(500));
    return Promise.resolve(okResponse());
  });
  openMedia("media-drive");
  typeInto("drivePath", "/missing.png");
  attach();
  return flush().then(flush).then(function () {
    assert(previewImage() === null, "failed pick rendered a preview");
    assert(h.text(hub.status) === "<slides-insert-drive-link-failed>", "failed pick gave no error status");
    hub.doInsert();
    return flush().then(flush);
  }).then(function () {
    assert(callsTo("/api/slides/element/add").length === 0, "failed pick still inserted an element");
    assert(h.text(hub.status) === "<slides-insert-status-failed>", "commit failure not reported");
    assert(hub.insertBtn.disabled === false, "failed insert left the button disabled");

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
  typeInto("url", URL_A);
  hub.close();
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  assert(hub.insertBtn.disabled === true, "reopened hub kept the old selection ready");
  assert(hub.optionValues().src === undefined, "reopened hub kept the old src");
  assert(previewImage() === null, "reopened hub kept the old picture");

  typeInto("url", "https://qa.invalid/Z.png");
  var originalDeck = s.getSlidesPresentationId;
  s.getSlidesPresentationId = function () { return "<deck2>"; };
  return place.place(sFind("media-image"), hub.optionValues()).then(function () {
    var body = JSON.parse(lastCall("/api/slides/element/add").init.body);
    assert(body.presentation_id === "<deck2>", "payload used a cached deck id");
    hub.close();
  }).finally(function () {
    // The next case must not insert into this deck.
    s.getSlidesPresentationId = originalDeck;
  });
});

asyncTest("RUNTIME #3810: Insert on a video posts the media model and closes the hub", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  openMedia("media-video");
  typeInto("url", "https://qa.invalid/clip.mp4");
  assert(hub.insertBtn.disabled === false, "a playable link did not arm video Insert");
  hub.doInsert();
  return flush().then(flush).then(function () {
    var media = lastCall("/api/slides/media");
    assert(media, "video Insert did not post the media endpoint");
    var body = JSON.parse(media.init.body);
    assert(body.presentation_id === "<deck>" && body.slide_index === 0,
      "video Insert used the wrong deck or slide");
    assert(body.element_type === undefined && body.src === undefined,
      "video Insert leaked the image element payload");
    assert(callsTo("/api/slides/element/add").length === 0, "video fell through to element/add");
    var saved = body.media;
    assert(saved.media_type === "video" && saved.src === "https://qa.invalid/clip.mp4",
      "the posted media is not the stored video model");
    assert(saved.width === 480 && saved.height === 270, "video geometry changed");
    assert(saved.controls === true && saved.poster === null, "video playback defaults changed");
    assert(hub.dialog === null, "video Insert left the hub open");
    assert(env.toasts.length === 1 && env.toasts[0].kind === "success",
      "video Insert reported no success");
    assert(s.siRecentIds()[0] === "media-video", "video Insert was not remembered");
  });
});

asyncTest("RUNTIME #3810: every playable container posts a video media payload", function () {
  var cases = [["webm", "video/webm"], ["mov", "video/quicktime"],
    ["m4v", "video/x-m4v"], ["ogv", "video/ogg"]];
  return cases.reduce(function (chain, pair) {
    return chain.then(function () {
      env.reset();
      env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
      var src = "https://qa.invalid/clip." + pair[0] + "?v=1";
      return place.place(sFind("media-video"), { src: src }).then(function () {
        var body = JSON.parse(lastCall("/api/slides/media").init.body);
        assert(body.media.media_type === "video", pair[0] + " was not a video payload");
        assert(body.media.src === src, pair[0] + " src changed");
        assert(body.media.mime === pair[1], pair[0] + " mime is " + body.media.mime);
        assert(body.element_type === undefined, pair[0] + " leaked an element payload");
      });
    });
  }, Promise.resolve());
});

asyncTest("RUNTIME #3810: a video link that stops being playable cannot be committed", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  openMedia("media-video");
  typeInto("url", "https://qa.invalid/clip.mp4");
  assert(hub.insertBtn.disabled === false, "mp4 did not arm Insert");
  typeInto("url", "https://qa.invalid/notes.txt");
  assert(hub.insertBtn.disabled === true, "an unsupported link stayed insertable");
  assert(hub.preview.querySelector(".sl-insert-preview-caption") !== null,
    "the unsupported link gave no reason");
  hub.doInsert();
  return flush().then(flush).then(function () {
    assert(callsTo("/api/slides/media").length === 0,
      "an unsupported video reached the media endpoint");
    assert(callsTo("/api/slides/element/add").length === 0,
      "an unsupported video became an element");
    typeInto("url", "https://qa.invalid/clip.webm");
    hub.doInsert();
    return flush().then(flush);
  }).then(function () {
    var body = JSON.parse(lastCall("/api/slides/media").init.body);
    assert(body.media.src === "https://qa.invalid/clip.webm", "the fixed link did not insert");
    hub.close();
  });
});

test("RUNTIME #3810: image → video → image never reuses either picture", function () {
  env.reset();
  openMedia("media-image");
  typeInto("url", URL_A);
  assert(previewImage() && previewImage().src === URL_A, "image A did not preview");
  hub.select("media-video");
  typeInto("url", "https://qa.invalid/clip.mp4");
  assert(previewVideo() !== null && previewImage() === null, "video mixed with the image preview");
  hub.select("media-image");
  assert(previewImage() === null && previewVideo() === null, "the image card kept a video frame");
  assert(hub.insertBtn.disabled === true, "the image card was armed by an inherited video link");
  assert(sourceKeys(hub.optionValues()) === "", "the video link leaked into the image form");
  typeInto("url", "https://qa.invalid/C.png");
  assert(previewImage() && previewImage().src === "https://qa.invalid/C.png",
    "the new image C did not preview");
  assert(sourceKeys(hub.optionValues()) === "src", "the image form staged more than one source");
  hub.close();
});

test("STATIC #3810: the shipped modules keep video on the media model", function () {
  var catalog = h.readSuite("slides/modules/10_insert_catalog.js");
  var dialog = h.readSuite("slides/modules/11_insert_dialog.js");
  var placeSrc = h.readSuite("slides/modules/13_insert_place.js");
  assert(catalog.indexOf("SI_VIDEO_OPTIONS") >= 0, "video has no dedicated option set");
  assert(/media-video[\s\S]{0,160}options: SI_VIDEO_OPTIONS/.test(catalog),
    "the video card does not use the video options");
  assert(dialog.indexOf("sl-insert-preview-video") >= 0, "no video preview element");
  assert(placeSrc.indexOf('"/api/slides/media"') >= 0, "video does not post to the media endpoint");
  assert(placeSrc.indexOf('if (item.kind === "image") {') >= 0,
    "video was folded back into the image payload");
  [catalog, dialog, placeSrc].forEach(function (src, index) {
    assert(!/<script|cdn\.|unpkg|jsdelivr|cdnjs/i.test(src), "remote asset in insert module " + index);
  });
});

function sFind(id) {
  return s.siFind(id);
}

h.finish();
