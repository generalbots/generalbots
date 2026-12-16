"use strict";
/* #3961 — a long render keeps its accepted job id: checking status never
 * starts a second creation request.
 * Run: node botui/ui/suite/tests/issue_3961_video_check_job_status_offline.js */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function addId(doc, id, tag) {
  var el = doc.createElement(tag || "div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function videoSandbox() {
  var doc = makeDocument();
  var proto = Object.getPrototypeOf(doc.createElement("div"));
  if (!proto.append) proto.append = function () { for (var i = 0; i < arguments.length; i += 1) this.appendChild(arguments[i]); };
  ["templateGrid", "imageToVideoForm", "i2vPrompt", "i2vImage", "i2vDuration", "i2vStatus",
    "i2vResult", "i2vDownload", "btnRefreshTemplates", "i2vCheckStatus", "i2vNewClip",
    "btnSubmitImageToVideo", "i2vHistoryList", "i2vHistoryStatus", "i2vHistorySearch",
    "i2vHistoryMore", "i2vHistoryRefresh"].forEach(function (id) { addId(doc, id); });
  var sandbox = makeSandbox(doc);
  sandbox.context.FormData = function () {
    this._fields = {};
    this.set = function (key, value) { this._fields[key] = value; };
  };
  sandbox.context.Set = Set;
  sandbox.context.setTimeout = function (fn) { Promise.resolve().then(fn); return 1; };
  sandbox.context.sessionStorage = {
    _data: {},
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(this._data, key) ? this._data[key] : null; },
    setItem: function (key, value) { this._data[key] = String(value); },
    removeItem: function (key) { delete this._data[key]; },
  };
  var posts = [];
  var reads = [];
  sandbox.context.fetch = function (url, init) {
    var target = String(url);
    if (target === "/api/video/motion-templates") {
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve([{ id: "template-1", name: "Pan" }]); } });
    }
    if (target.indexOf("/api/video/image-to-video?") === 0) {
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ items: [], has_more: false }); } });
    }
    if (target === "/api/video/image-to-video" && init && init.method === "POST") {
      posts.push(init);
      return Promise.resolve({ ok: true, json: function () {
        return Promise.resolve({ export_id: "job-1", run: { status: "processing", name: "clip-1" } });
      } });
    }
    if (target.indexOf("/api/video/image-to-video/") === 0) {
      reads.push(target);
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ status: "processing" }); } });
    }
    return Promise.resolve({ ok: false, json: function () { return Promise.resolve({}); } });
  };
  load("video/modules/10_image_to_video.js", sandbox);
  return { doc: doc, context: sandbox.context, posts: posts, reads: reads };
}

function settle() {
  return new Promise(function (resolve) { setTimeout(resolve, 40); });
}

test("after 40 running checks, Check status reads the job instead of creating another", async function () {
  var run = videoSandbox();
  await settle();
  var grid = run.doc._ids["templateGrid"];
  assert(grid.children.length === 1, "the template card loaded");
  grid.children[0].click();
  assert(run.doc._ids["btnSubmitImageToVideo"].disabled === false, "choosing a template enables submit");

  run.doc._ids["i2vImage"].files = [{ name: "still.png", type: "image/png", size: 10 }];
  run.doc._ids["imageToVideoForm"]._listeners.submit[0]({ preventDefault: function () {} });
  await settle();
  await settle();

  assert(run.posts.length === 1, "one creation request was accepted (got " + run.posts.length + ")");
  assert(run.reads.length === 40, "the first window performed 40 status reads (got " + run.reads.length + ")");
  assert(run.doc._ids["i2vStatus"].textContent.indexOf("still rendering") !== -1,
    "the UI says the clip is still rendering: " + run.doc._ids["i2vStatus"].textContent);
  assert(run.doc._ids["i2vCheckStatus"].disabled === false,
    "Check status is enabled for the accepted job");

  run.doc._ids["i2vCheckStatus"].click();
  await settle();
  assert(run.posts.length === 1, "Check status sent no second creation POST");
  assert(run.reads.length === 41, "Check status read the existing job once (got " + run.reads.length + " reads)");
  assert(run.reads[40].indexOf("/job-1") !== -1, "the read targets the accepted export id");
});

h.finish();
