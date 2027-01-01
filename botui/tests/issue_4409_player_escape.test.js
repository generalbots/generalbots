"use strict";

// #4409: Escape and drawer cleanup must stay inside the Player instance that owns the event.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.join(__dirname, "..", "..");
const PLAYER = path.join(ROOT, "botui", "ui", "suite", "player", "modules");
const lifecycle = fs.readFileSync(path.join(PLAYER, "01b_lifecycle.js"), "utf8");
const init = fs.readFileSync(path.join(PLAYER, "99_init.js"), "utf8");

function makeClassList(open) {
  const names = new Set(open ? ["library-open"] : []);
  return {
    contains: name => names.has(name),
    remove: (...values) => values.forEach(value => names.delete(value))
  };
}
function makeApp(open) {
  const nodes = new Map();
  const app = {
    id: "player-app",
    addEventListener(type, fn) { if (type === "keydown") this.keydown = fn; },
    removeEventListener() {},
    classList: makeClassList(open),
    contains: node => node === app || Array.from(nodes.values()).some(item => item === node || item.contains && item.contains(node)),
    querySelector: selector => nodes.get(selector.slice(1)) || null
  };
  for (const id of ["playerSidebar", "playlist-panel", "playerDrawerBackdrop", "playerDrawerToggle", "btn-queue"]) {
    nodes.set(id, { id, style: {}, hidden: false, attrs: {}, contains: node => node === nodes.get(id),
      setAttribute(name, value) { this.attrs[name] = value; }, getClientRects: () => [], focus() {} });
  }
  return app;
}

const first = makeApp(false);
const second = makeApp(true);
const listeners = [];
const document = {
  body: {}, documentElement: {}, activeElement: null,
  getElementById: id => id === "player-app" ? first : null,
  querySelector: () => null,
  contains: () => true,
  addEventListener(type, fn) { if (type === "keydown") listeners.push(fn); },
  removeEventListener() {}
};
const window = {};
const context = {
  window, document, console,
  PL: { owner: null }, plDrawerTrigger: null,
  plOwnerIsActive: owner => !!owner.active && context.PL.owner === owner,
  plSetDrawerVisibility(node, open) { if (node) node.style.visibility = open ? "visible" : ""; }
};
vm.createContext(context);
vm.runInContext(lifecycle + "\n" + init.slice(init.indexOf("function plCloseDrawers("), init.indexOf("\nfunction plToggleLibrary(")) + "\nthis.bind = plBindKeyboard;", context);
const owner = { root: second, active: true, cleanups: [] };
context.PL.owner = owner;
context.bind(owner);
let prevented = 0, stopped = 0;
const target = { closest: () => null };
second.contains = node => node === second || node === target;
const event = { key: "Escape", target, preventDefault() { prevented++; }, stopPropagation() { stopped++; } };
// Exercise the root listener, then the document fallback as a separate event.
assert.strictEqual(second.id, "player-app", "owner.root is the Player app node itself");
second.keydown(event);
assert.strictEqual(second.classList.contains("library-open"), false, "root Escape closes the owning drawer");
assert.strictEqual(first.classList.contains("library-open"), false, "first window remains closed");
assert.strictEqual(prevented, 1);
assert.strictEqual(stopped, 1);
assert.strictEqual(second.querySelector("#playerDrawerBackdrop").hidden, true, "owning backdrop is hidden");
assert.strictEqual(second.querySelector("#playerDrawerToggle").attrs["aria-expanded"], "false");

second.classList = makeClassList(true);
const fallbackEvent = { key: "Escape", target, preventDefault() { prevented++; }, stopPropagation() { stopped++; } };
listeners[0](fallbackEvent);
assert.strictEqual(second.classList.contains("library-open"), false, "document fallback closes the owning drawer");
assert.strictEqual(first.classList.contains("library-open"), false, "document fallback does not target the first window");
assert.strictEqual(second.querySelector("#playerDrawerBackdrop").hidden, true);
console.log("Player owner-scoped Escape regression: PASS (root + document handlers, scoped drawer feedback)");
