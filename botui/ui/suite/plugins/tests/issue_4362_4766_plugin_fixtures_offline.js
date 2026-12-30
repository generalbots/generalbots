"use strict";
// #4362 / #4766 — keep the inert sample fixture contract discoverable to UI/UAT.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../..");
const fixtureDir = path.join(root, "botserver/crates/botdesigner/fixtures/plugins");
const readJson = name => JSON.parse(fs.readFileSync(path.join(fixtureDir, name), "utf8"));
const enabled = readJson("sample_enabled_4766.json");
const disabled = readJson("sample_disabled_4766.json");
const invalid = readJson("invalid_signature_4766.json");
const seed = readJson("seed_plugins_4766.json");
const app = fs.readFileSync(path.join(root, "botbook/src/07-user-interface/apps/plugins.md"), "utf8");
const server = fs.readFileSync(path.join(root, "botserver/crates/botdesigner/src/plugin_manifest/seed.rs"), "utf8");
const routes = fs.readFileSync(path.join(root, "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs"), "utf8");

assert.equal(enabled.name, "sample-crm");
assert.equal(enabled.enabled, true);
assert.deepEqual(enabled.functions.map(item => item.name), ["lookup_customer"]);
assert.equal(disabled.name, "sample-notes");
assert.equal(disabled.enabled, false);
assert.deepEqual(disabled.functions.map(item => item.name), ["list_notes"]);
assert.equal(invalid.name, "sample-invalid");
assert.notEqual(invalid.signature, enabled.signature);
assert.equal(seed.objects.length, 3);
for (const object of seed.objects) {
    assert.ok(fs.existsSync(path.join(fixtureDir, object.fixture)), `${object.fixture} exists`);
}
assert.match(routes, /\.route\("\/api\/ui\/plugins\/sample", post\(super::seed::handle_seed_sample_plugins\)\)/);
assert.match(server, /Existing objects are skipped \(never overwritten\)/);
assert.match(app, /`POST \/api\/ui\/plugins\/sample`/);
assert.match(app, /fresh disposable workspace/);
assert.match(app, /do not contact the host/);
console.log("issue 4362/4766 plugin fixture and UAT contract: PASS");
