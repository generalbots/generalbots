"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const source = fs.readFileSync(path.join(__dirname, "../settings/settings-ai-accounts.js"), "utf8");
const start = source.indexOf("  function render(accounts)");
assert.ok(start > 0);
const card = new Function("window", source.slice(0, start) + "window.card = card; })(window); return window.card;")({});
function action(status, name) {
  const html = card({provider: "claude-code", status});
  const button = html.match(new RegExp('<button[^>]*data-ai-' + name + '="claude-code"[^>]*>'));
  assert.ok(button);
  return !button[0].includes(" hidden");
}
assert.equal(action("expired", "disconnect"), true);
assert.equal(action("expired", "connect"), true);
assert.equal(action("unlinked", "disconnect"), false);
assert.equal(action("linked", "connect"), false);
console.log("Settings #4773 expired and unlinked account actions: PASS");
