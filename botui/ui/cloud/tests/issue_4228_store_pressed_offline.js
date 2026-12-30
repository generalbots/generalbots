"use strict";
const h = require("../../suite/tests/shared_ui_harness");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const read = file => fs.readFileSync(path.resolve(__dirname, "..", file), "utf8");

h.test("Store calculator exposes selection changes to assistive technology", () => {
  const buttons = read("store.html").match(/<button class="calc-(prof|pkg)-btn"[^>]*>/g);
  h.assert(buttons.length === 19 && buttons.every(b => b.includes('aria-pressed="false"')),
    "every choice starts unpressed");
  const choice = profile => ({
    dataset: { profile },
    classList: { toggle(name, value) { this[name] = value; } },
    setAttribute(name, value) { this[name] = value; },
    closest() { return this; }
  });
  const profiles = [choice("first"), choice("second")];
  const packages = [choice(), choice()];
  const groups = { ".calc-prof-btn": profiles, ".calc-pkg-btn": packages };
  const context = { PROFILE_RECS: {}, document: {
    querySelectorAll: selector => groups[selector] || [], querySelector: () => null
  }};
  vm.runInNewContext(read("js/store/02_calc.js"), context);
  context.calcUpdate = () => {};
  for (const button of profiles) context.selectProfile(button.dataset.profile);
  for (const target of packages) context.selectLLM("fixture", 1, 0, { target, stopPropagation() {} });
  for (const group of [profiles, packages]) {
    group.forEach((button, i) => h.assert(button["aria-pressed"] === String(i === 1)
      && button.classList.active === (i === 1), "only the current choice is pressed"));
  }
  context.selectLLM(null, 0, 0);
  h.assert(packages.every(b => b["aria-pressed"] === "false"), "clearing resets the package");
});
h.finish();
