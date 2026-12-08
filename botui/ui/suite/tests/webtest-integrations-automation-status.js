"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const backend = fs.readFileSync(
  path.join(root, "botserver/crates/botintegrations/src/handlers_automations.rs"),
  "utf8"
);
const view = fs.readFileSync(
  path.join(root, "botui/ui/suite/integrations/modules/06_automations.js"),
  "utf8"
);

assert.match(backend, /last_run_status/);
assert.match(backend, /LIKE 'error:%'/);
assert.match(view, /item\.last_run_status \|\| item\.last_status/);
assert.match(view, /data-action="pause-automation"/);
assert.match(view, /data-action="delete-automation"/);

console.log("#3289 automation status/pause/delete contract passed");
