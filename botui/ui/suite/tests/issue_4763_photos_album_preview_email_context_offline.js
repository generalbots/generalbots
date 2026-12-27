#!/usr/bin/env node
"use strict";
/* #4763 — email sharing must target the photo currently open from an album. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const repo = path.resolve(__dirname, "../../../..");
const read = (name) => fs.readFileSync(path.join(repo, name), "utf8");

const nodes = Object.create(null);
function node(id) {
  return nodes[id] || (nodes[id] = {
    id,
    style: {},
    dataset: {},
    classList: { toggle() {} },
    attrs: { "aria-hidden": "true" },
    isConnected: true,
    addEventListener() {},
    setAttribute(key, value) { this.attrs[key] = value; },
    getAttribute(key) { return this.attrs[key] || null; },
    removeAttribute(key) { delete this.attrs[key]; },
    focus() {},
  });
}
const root = {
  gbPhotos: { blobUrlFor: async () => "blob:photo" },
  querySelector(selector) { return selector.startsWith("#") ? node(selector.slice(1)) : null; },
};
const document = {
  currentScript: { parentElement: { querySelector: () => root } },
  activeElement: null,
  querySelector: (selector) => selector === ".gb-photos" ? root : null,
  addEventListener() {},
};
const window = {};
vm.runInNewContext(read("botui/ui/suite/photos/modules/02_lightbox.js"), { window, document });

// Album preview calls lightbox.open directly with its member path, without a .photo-tile click.
root.gbPhotosLightbox.open({ path: "Drive/album-photo.jpg", name: "Album photo.jpg" });
assert.deepStrictEqual(
  JSON.parse(JSON.stringify(root.gbPhotosLightbox.getContext())),
  { path: "Drive/album-photo.jpg", name: "Album photo.jpg" },
  "email context follows the currently opened album photo",
);
root.gbPhotosLightbox.close();
assert.strictEqual(root.gbPhotosLightbox.getContext(), null, "closed lightbox has no share target");

const email = read("botui/ui/suite/photos/modules/03_email.js");
assert.match(email, /lightbox\.getContext\(\)/, "email action reads the open lightbox context");
assert.doesNotMatch(email, /closest\("\.photo-tile"\)/,
  "email target does not depend on a prior gallery tile click");
console.log("issue 4763 Photos album-preview email context: PASS");
