#!/usr/bin/env node
"use strict";

/*
 * #3810 — the Insert Media hub kept the previously staged picture when the
 * user switched source (URL → Drive, Drive → URL). The old URL was merged over
 * the new form by optionValues(), the preview still showed A, and a Drive path
 * could be posted as a raw src without going through share-link.
 *
 * These cases run the shipped insert modules in the tiny DOM harness:
 *   - switching source clears the staged value, preview and Insert state;
 *   - only the current source is returned, never a mix of url/drivePath/file;
 *   - URL → Drive inserts the Drive pick after resolving share-link;
 *   - Drive → URL inserts the URL and never touches the old Drive value;
 *   - a late Drive resolution cannot overwrite a later URL selection.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3810_slides_media_source_switch_offline.js
 */

var h = require("./webtest-slides-insert/00_harness");

var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;
var hub = env.hub;
var place = env.place;
var s = env.sandbox;

var URL_A = "https://qa.invalid/A.png";
var DRIVE_B = "/B.png";

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function field(name) {
  return hub.options.querySelector('[data-si-name="' + name + '"]');
}

function typeValue(name, value) {
  var input = field(name);
  assert(input, "missing media source field " + name);
  input.value = value;
  h.fire(input, "input", {});
}

function previewSrc() {
  var image = hub.preview.querySelector(".sl-insert-preview-image");
  return image ? image.src : "";
}

function sourceKeys(options) {
  return Object.keys(options || {}).filter(function (key) {
    return key === "src" || key === "url" || key === "drivePath" || key === "file";
  }).sort().join(",");
}

function insertAndWait() {
  return new Promise(function (resolve, reject) {
    var original = place.place;
    place.place = function () {
      var result = original.apply(place, arguments);
      Promise.resolve(result).then(function () {
        place.place = original;
        resolve();
      }, function (error) {
        place.place = original;
        reject(error);
      });
      return result;
    };
    hub.doInsert();
  });
}

function tick() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function elementBody() {
  var call = env.fetchCalls.filter(function (item) {
    return item.url === "/api/slides/element/add";
  }).pop();
  assert(call, "no element/add request was posted");
  return JSON.parse(call.init.body);
}

function openMedia(id) {
  hub.open();
  hub.setCategory("media");
  hub.select(id);
}

// A FileReader the test resolves by hand, so a slow read can land after the
// user has already chosen another source (11/11b media generation guard).
function fakeReader() {
  function Reader() {
    this.result = "";
    Reader.pending.push(this);
  }
  Reader.pending = [];
  Reader.prototype.readAsDataURL = function () {};
  return Reader;
}

test("[RUNTIME] #3810 an empty media selection cannot be inserted", function () {
  env.reset();
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  assert(hub.insertBtn.disabled === true, "URL source should wait for a value");
  hub.select("media-drive");
  assert(hub.insertBtn.disabled === true, "Drive source should wait for a value");
  hub.doInsert();
  assert(env.fetchCalls.length === 0, "doInsert posted an unresolved media source");
  hub.close();
});

test("[RUNTIME] #3810 URL → Drive clears the staged URL and preview", function () {
  env.reset();
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  typeValue("url", URL_A);
  assert(previewSrc() === URL_A, "URL preview was not rendered");
  assert(hub.optionValues().src === URL_A, "URL was not staged");
  assert(hub.insertBtn.disabled === false, "URL insert did not enable");

  hub.select("media-drive");
  assert(hub.optionCache === null, "Drive switch kept the URL cache");
  assert(previewSrc() === "", "Drive switch kept the URL preview");
  assert(hub.insertBtn.disabled === true, "Drive switch kept Insert enabled without a file");
  assert(sourceKeys(hub.optionValues()) === "", "Drive switch returned a stale source");
  assert(!field("url").value, "URL field survived the Drive switch");

  typeValue("drivePath", DRIVE_B);
  assert(previewSrc() === "", "a typed Drive path should not borrow the URL preview");
  assert(hub.optionValues().drivePath === DRIVE_B, "Drive path was not staged");
  assert(sourceKeys(hub.optionValues()) === "drivePath", "Drive switch staged more than one source");
  hub.close();
});

test("[RUNTIME] #3810 editing another source replaces the staged one", function () {
  env.reset();
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  typeValue("url", URL_A);
  typeValue("drivePath", DRIVE_B);
  assert(!field("url").value, "typing a Drive path kept the URL value");
  assert(previewSrc() === "", "typing a Drive path kept the URL preview");
  assert(sourceKeys(hub.optionValues()) === "drivePath", "both source values were staged");
  typeValue("url", URL_A);
  assert(!field("drivePath").value, "typing a URL kept the Drive path value");
  assert(previewSrc() === URL_A, "typing a URL did not replace the preview");
  assert(sourceKeys(hub.optionValues()) === "src", "the old Drive path was staged again");
  hub.close();
});

asyncTest("[RUNTIME] #3810 URL → Drive inserts only the resolved Drive file", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") {
      return Promise.resolve(okResponse({ url: "/link/B.png" }));
    }
    return Promise.resolve(okResponse());
  });
  hub.open();
  hub.setCategory("media");
  hub.select("media-image");
  typeValue("url", URL_A);
  hub.select("media-drive");
  typeValue("drivePath", DRIVE_B);
  return insertAndWait().then(function () {
    assert(env.fetchCalls.length === 2, "Drive insert should share-link then element/add");
    var share = JSON.parse(env.fetchCalls[0].init.body);
    assert(share.path === DRIVE_B, "share-link used the stale URL instead of the Drive path");
    var body = elementBody();
    assert(body.src === "http://localhost/link/B.png", "final src is not the resolved Drive link");
    assert(sourceKeys(body) === "src", "final payload contains more than one source");
    assert(JSON.stringify(body).indexOf("A.png") < 0, "the old URL leaked into the final insert");
  });
});

asyncTest("[RUNTIME] #3810 Drive → URL inserts only the URL", function () {
  env.reset();
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") {
      return Promise.resolve(okResponse({ url: "/link/B.png" }));
    }
    return Promise.resolve(okResponse());
  });
  hub.open();
  hub.setCategory("media");
  hub.select("media-drive");
  typeValue("drivePath", DRIVE_B);
  h.fire(hub.options.querySelector(".sl-insert-resolve"), "click", {});
  return tick().then(function () {
    assert(previewSrc() === "http://localhost/link/B.png", "Drive preview was not staged");
    hub.select("media-image");
    assert(hub.optionCache === null, "URL switch kept the resolved Drive cache");
    assert(previewSrc() === "", "URL switch kept the Drive preview");
    assert(hub.insertBtn.disabled === true, "URL switch kept Insert enabled without a URL");
    assert(sourceKeys(hub.optionValues()) === "", "URL switch returned the stale Drive source");
    assert(!field("drivePath").value, "Drive path survived the URL switch");
    typeValue("url", URL_A);
    assert(previewSrc() === URL_A, "new URL preview was not rendered");
    env.fetchCalls.length = 0;
    return insertAndWait();
  }).then(function () {
    assert(env.fetchCalls.length === 1, "URL insert must not call share-link");
    var body = elementBody();
    assert(body.src === URL_A, "final src is not the current URL");
    assert(sourceKeys(body) === "src", "final payload contains more than one source");
    assert(JSON.stringify(body).indexOf("B.png") < 0, "the old Drive value leaked into the final insert");
  });
});

asyncTest("[RUNTIME] #3810 a late Drive resolution cannot overwrite a newer URL", function () {
  env.reset();
  var release = null;
  env.setFetchHandler(function (url) {
    if (url === "/api/files/share-link") {
      return new Promise(function (resolve) { release = resolve; });
    }
    return Promise.resolve(okResponse());
  });
  hub.open();
  hub.setCategory("media");
  hub.select("media-drive");
  typeValue("drivePath", DRIVE_B);
  h.fire(hub.options.querySelector(".sl-insert-resolve"), "click", {});
  hub.select("media-image");
  typeValue("url", URL_A);
  assert(release, "Drive resolution was not started");
  release(okResponse({ url: "/link/B.png" }));
  return tick().then(function () {
    assert(previewSrc() === URL_A, "late Drive resolution replaced the URL preview");
    assert(hub.optionValues().src === URL_A, "late Drive resolution replaced the staged URL");
    assert(sourceKeys(hub.optionValues()) === "src", "late Drive source leaked into the URL choice");
    return insertAndWait();
  }).then(function () {
    var body = elementBody();
    assert(body.src === URL_A, "late Drive resolution changed the posted src");
    assert(JSON.stringify(body).indexOf("B.png") < 0, "late Drive resolution leaked into the insert");
  });
});

asyncTest("[RUNTIME] #3810 a late file read cannot overwrite a newer Drive pick", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  var Reader = fakeReader();
  s.FileReader = Reader;
  openMedia("media-upload");
  var fileInput = field("file");
  fileInput.files = [{ size: 1200, name: "A.png" }];
  h.fire(fileInput, "change", {});
  var pending = Reader.pending[0];
  assert(pending, "the local pick did not start a read");

  hub.select("media-drive");
  typeValue("drivePath", DRIVE_B);
  pending.result = "data:image/png;base64,QUFB";
  pending.onload();
  return tick().then(function () {
    assert(previewSrc() === "", "late file A replaced the Drive preview");
    assert(!hub.optionCache || hub.optionCache.source !== "file",
      "late file A kept the stale cache");
    assert(hub.optionValues().drivePath === DRIVE_B, "the newer Drive pick was lost");
    assert(sourceKeys(hub.optionValues()) === "drivePath", "late file leaked into the source");
    hub.close();
  });
});

test("[RUNTIME] #3810 cancelling the file pick clears the staged image", function () {
  env.reset();
  var Reader = fakeReader();
  s.FileReader = Reader;
  openMedia("media-upload");
  var fileInput = field("file");
  fileInput.files = [{ size: 900, name: "A.png" }];
  h.fire(fileInput, "change", {});
  Reader.pending[0].result = "data:image/png;base64,QUFB";
  Reader.pending[0].onload();
  assert(previewSrc() === "data:image/png;base64,QUFB", "a chosen local file did not preview");
  assert(hub.insertBtn.disabled === false, "a chosen local file did not arm Insert");

  fileInput.files = [];
  h.fire(fileInput, "change", {});
  assert(previewSrc() === "", "a cancelled pick kept the picture");
  assert(hub.insertBtn.disabled === true, "a cancelled pick kept Insert armed");
  assert(sourceKeys(hub.optionValues()) === "", "a cancelled pick kept a source");
  hub.close();
});

test("[RUNTIME] #3810 an oversized local image is rejected, not staged", function () {
  env.reset();
  s.FileReader = fakeReader();
  openMedia("media-upload");
  var fileInput = field("file");
  fileInput.files = [{ size: 1024 * 1024 + 1, name: "big.png" }];
  h.fire(fileInput, "change", {});
  assert(previewSrc() === "" && hub.insertBtn.disabled === true,
    "an oversized image was staged");
  assert(h.text(hub.status) === "<slides-insert-file-too-large>", "oversize gave no reason");
  assert(!fileInput.value, "the oversized pick stayed in the field");
  hub.close();
});

h.finish();
