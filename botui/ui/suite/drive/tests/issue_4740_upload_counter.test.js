"use strict";

const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const bar = { style: {}, setAttribute(key, value) { this[key] = value; } };
const nodes = {"gb-upload-bar": bar, "gb-upload-label": {}, "gb-upload-detail": {}};
const context = {
    document: {getElementById: id => nodes[id]},
    gbT: (_, fallback) => fallback,
    setTimeout: () => {},
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../modules/05d_upload_files.js"), "utf8"), context);
for (const total of [0, 1, 4]) {
    context.updateUploadProgress({}, 0, total, "test.csv");
    assert.equal(nodes["gb-upload-label"].textContent, "Uploading test.csv");
    context.hideUploadProgress({}, total);
    assert.equal(bar.style.width, "100%");
    assert.equal(bar["aria-valuenow"], "100");
    assert.equal(nodes["gb-upload-detail"].textContent, total + " / " + total);
    assert.equal(nodes["gb-upload-label"].textContent, "Upload complete");
}
console.log("Drive upload completion counters passed");
