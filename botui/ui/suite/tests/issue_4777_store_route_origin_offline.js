"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const context = {
  URL,
  window: {
    location: {
      href: "https://suite.example/suite/store/",
      origin: "https://suite.example",
    },
  },
};
vm.runInNewContext(
  fs.readFileSync("botui/ui/suite/store/openability.js", "utf8"),
  context
);
const verdict = (url) =>
  context.window.GBStoreOpenability.verdict({
    compiled: true,
    available: true,
    url,
  });

assert.equal(verdict("/suite/apps/docs.html").openable, true);
assert.equal(verdict("https://suite.example/suite/apps/docs.html").openable, true);
for (const route of [
  "https://attacker.example/app",
  "javascript:alert(1)",
  "data:text/html,unsafe",
  "#preview",
  "",
]) {
  assert.equal(verdict(route).openable, false, `route must be blocked: ${route}`);
  assert.equal(verdict(route).blocker, "no_route");
}

console.log("issue 4777 Store route origin checks: PASS");
