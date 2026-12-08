"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const form = fs.readFileSync(
  path.join(root, "botui/ui/suite/chat/modules/72_surface_forms.js"),
  "utf8"
);
const renderer = fs.readFileSync(
  path.join(root, "botui/ui/suite/chat/chat-render.js"),
  "utf8"
);

assert.ok(form.includes("gb_oauth_status=connected"));
assert.match(renderer, /params\.get\("gb_oauth_status"\)/);
assert.match(renderer, /status === "connected"/);
assert.match(renderer, /status === "error"/);
assert.match(renderer, /params\.delete\("gb_oauth_status"\)/);
assert.match(renderer, /setAttribute\("role", "status"\)/);
assert.match(renderer, /Provider connected successfully\./);
assert.match(renderer, /Provider connection was not completed\./);
assert.match(renderer, /retry\.href = "\/integrations"/);
assert.match(renderer, /state && String\(state\.provider_id \|\| ""\) === providerId/);
assert.match(renderer, /window\.sessionStorage\.removeItem\("gb_oauth_resume"\)/);
assert.ok(!renderer.includes("retry.href = \"http"), "retry stays same-origin");

console.log("#3289 OAuth callback success UI contract passed");
