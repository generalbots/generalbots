"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const handlers = {};
const ctx = {
  beginPath() {}, fillRect() {}, moveTo() {}, lineTo() {}, stroke() {}, arc() {}, fill() {},
};
const canvas = {
  width: 0,
  height: 0,
  parentElement: {},
  getContext() { return ctx; },
  getBoundingClientRect() { return { left: 0, top: 0, width: 100, height: 80 }; },
  addEventListener(name, handler) { handlers[name] = handler; },
  setPointerCapture() {},
  releasePointerCapture() {},
  setAttribute() {},
  focus() {},
  toDataURL() { return "data:image/png;base64,test"; },
};
const window = {
  devicePixelRatio: 1,
  addEventListener() {},
  requestAnimationFrame(callback) { callback(); return 1; },
  getComputedStyle() { return { backgroundColor: "rgba(0, 0, 0, 0)", color: "#111" }; },
};
const context = { window, Number };
vm.runInNewContext(fs.readFileSync("botui/ui/suite/kyc/kyc-signature-pad.js", "utf8"), context);
const pad = window.KYCSignaturePad.create(canvas);
const pointer = (pointerId, x, y) => ({ pointerId, button: 0, clientX: x, clientY: y, preventDefault() {} });

handlers.pointerdown(pointer(1, 10, 10));
handlers.pointermove(pointer(1, 20, 20));
handlers.pointercancel(pointer(1, 20, 20));
assert.equal(pad.hasStrokes(), false, "cancelled pointer input is discarded");
assert.equal(pad.methodKey(), "draw", "cancelled input does not mark a submitted method");

handlers.pointerdown(pointer(2, 10, 10));
handlers.pointermove(pointer(2, 20, 20));
handlers.pointerup(pointer(2, 20, 20));
assert.equal(pad.getStrokes().length, 1, "a completed pointer stroke is retained");

console.log("issue 4749 KYC cancelled signature stroke: PASS");
