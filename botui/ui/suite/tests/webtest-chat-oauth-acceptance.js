"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const callback = fs.readFileSync(
  path.join(root, "botserver/crates/botintegrations/src/oauth/callback.rs"),
  "utf8"
);
const form = fs.readFileSync(
  path.join(root, "botui/ui/suite/chat/modules/72_surface_forms.js"),
  "utf8"
);

assert.match(callback, /\.filter\(\|value\| value\.starts_with\('\/'\)\)/);
assert.match(callback, /unwrap_or\("\/integrations"\)/);
assert.match(form, /encodeURIComponent\(resumeTarget\)/);
assert.match(form, /gb_oauth_resume=/);
assert.match(form, /gb_oauth_status=connected/);

console.log("#3289 OAuth source acceptance contract passed");
