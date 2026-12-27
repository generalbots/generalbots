"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

async function main() {
  let deck = "deck-a", refreshed = 0, writes = 0, previewInput, posted, requestedSource;
  let preview = async function (op, input) {
    assert.equal(op, "picture"); previewInput = input;
    return { x: 127000, y: 254000, cx: 2540000, cy: 1270000 };
  };
  let failWrite = false;
  const window = { addEventListener() {}, gbSlidesDeckMeta: () => ({ revision: 7 }),
    GBSlidesCore: { preview: (...args) => preview(...args) },
    SlidesInsertPlace: {
      ensureDeckSaved: async () => {}, deck: () => deck, slide: () => 1,
      point: () => ({ x: 10, y: 20 }), newId: () => "png-a",
      post: async (route, payload) => {
        assert.equal(route, "/api/slides/element/add"); writes++; posted = payload;
        if (failWrite) throw new Error("server-refused"); return { saved: true };
      }, refresh: () => { refreshed++; }
    }
  };
  const context = { window, Uint8Array, Number, Array, Promise, Error, String,
    fetch: async (url, options) => {
      if (url === "/api/slides/picture/preview") {
        requestedSource = JSON.parse(options.body);
        let pending = true;
        return {
          ok: true, headers: { get: () => "70" },
          body: { getReader: () => ({
            read: async () => {
              if (!pending) return { done: true };
              pending = false;
              return { done: false, value: new Uint8Array(70) };
            },
            cancel: async () => {}
          }) }
        };
      }
      assert.match(url, /^\/api\/slides\/load\?/);
      return {ok:true,json:async()=>({updated_at:"2026-01-01T00:00:00.000Z",slides:[{}, {id:"slide-1"}]})};
    },
    atob: s => Buffer.from(s, "base64").toString("binary"),
    btoa: s => Buffer.from(s, "binary").toString("base64"), siT: (key, fallback) => fallback };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../slides/modules/picture_placement.js"), "utf8"), context);
  const options = { src: "data:image/png;base64," + Buffer.alloc(70).toString("base64"), alt: "α <logo>" };
  await window.SlidesPicturePlacement.place({ w: 200, h: 200 }, options);
  assert.equal(previewInput.header.length, 33);
  assert.equal(previewInput.byte_len, 70);
  assert.equal(posted.element.content.alt, options.alt);
  assert.equal(posted.source_revision, Date.parse("2026-01-01T00:00:00.000Z"));
  assert.equal(posted.source_slide_id, "slide-1");
  assert.equal(posted.element.width, 200);
  assert.equal(refreshed, 1);
  failWrite = true;
  await assert.rejects(window.SlidesPicturePlacement.place({}, options), /server-refused/);
  assert.equal(refreshed, 1);
  failWrite = false;
  preview = async () => { deck = "deck-b"; return {x:0,y:0,cx:12700,cy:12700}; };
  await assert.rejects(window.SlidesPicturePlacement.place({}, options));
  assert.equal(writes, 2);
  assert.equal(refreshed, 1);
  deck = "deck-a";
  preview = async () => { throw new Error("preview-unavailable"); };
  await assert.rejects(window.SlidesPicturePlacement.place({}, options), /preview-unavailable/);
  assert.equal(writes, 2);
  assert.equal(options.alt, "α <logo>");
  await assert.rejects(window.SlidesPicturePlacement.place({}, {src:"https://example.invalid/a.png"}));
  preview = async () => ({x:0,y:0,cx:12700,cy:12700});
  const folder = "default.gbai/users.gbdrive/alice";
  window.gbSlidesDeckMeta = () => ({source:{bucket:"default.gborg", path:folder + "/fixture.pptx"}});
  const expected = { bucket: "default.gborg", path: folder + "/insert-transparent.png", scope: "bot" };
  const attached = await window.SlidesPicturePlacement.previewDrive({drivePath: "insert-transparent.png"});
  assert.deepEqual(requestedSource, expected);
  assert.deepEqual(JSON.parse(JSON.stringify(attached.source)), expected);
  assert.equal(writes, 2);
  await window.SlidesPicturePlacement.place({}, {drivePath: "insert-transparent.png", alt: "My Files PNG"});
  assert.deepEqual(requestedSource, expected);
  assert.deepEqual(JSON.parse(JSON.stringify(posted.drive_source)), expected);
  assert.equal(posted.element.content.src, null);
  assert.equal(posted.element.content.alt, "My Files PNG");

  window.DriveModule = {myFilesLocation: () => ({bucket:"default.gbai", path:"users.gbdrive/alice", scope:"bot"})};
  await window.SlidesPicturePlacement.place({}, {drivePath:"insert-transparent.png"});
  assert.deepEqual(requestedSource, {bucket:"default.gbai", path:"users.gbdrive/alice/insert-transparent.png", scope:"bot"});
  await window.SlidesPicturePlacement.place({}, {drivePath:"insert-transparent.png", scope:"user"});
  assert.deepEqual(requestedSource, {bucket:"", path:"insert-transparent.png", scope:"user"});
  console.log("PASS: PNG placement preserves My Files identity across preview and insert, legacy personal scope, stale replies, and refusals");
}
main().catch(error => { console.error(error); process.exitCode = 1; });
