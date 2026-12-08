"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/chat/chat-render.js"),
  "utf8"
);

assert.match(source, /gb_oauth_resume/);
assert.match(source, /state\.provider_id/);
assert.match(source, /sessionStorage\.removeItem\("gb_oauth_resume"\)/);
assert.match(source, /history\.replaceState/);
assert.match(source, /params\.delete\("gb_oauth_resume"\)/);

console.log("#3289 OAuth resume cleanup contract passed");
