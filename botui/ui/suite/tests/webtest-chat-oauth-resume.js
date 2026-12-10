"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/chat/modules/72_surface_forms.js"),
  "utf8"
);

assert.match(source, /window\.sessionStorage\.setItem\(resumeKey, JSON\.stringify\(resumeState\)\)/);
assert.match(source, /provider_id: String\(profile\.id \|\| ""\)/);
assert.ok(source.includes('var resumeTarget = resumePath + "?gb_oauth_resume="'));
assert.ok(source.includes('var resumePath = "/suite/partials/chat.html"'));
assert.match(source, /window\.location\.pathname/);
assert.match(source, /encodeURIComponent\(resumeTarget\)/);
assert.match(source, /session storage/);

console.log("#3289 OAuth resume state persistence contract passed");
