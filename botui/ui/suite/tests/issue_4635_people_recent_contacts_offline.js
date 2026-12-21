#!/usr/bin/env node
"use strict";
/*
 * #4635 — People Recent tab normalizes/stores recent contacts so click and
 * Enter open the contact panel, and uses localized empty/error copy.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const boot = read("botui/ui/suite/people/modules/people-state/03_directory_boot.js");
assert.match(boot, /apiGetPeople\("\?recent=true&limit=10"\)/);
assert.match(boot, /scope\.normalizeContact\(p\)/);
assert.match(boot, /state\.recentContacts = people/);
assert.match(boot, /a\.updatedAt \|\| a\.createdAt/);
assert.match(boot, /p\.firstName/);
assert.match(boot, /el\.addEventListener\("click"/);
assert.match(boot, /el\.addEventListener\("keydown"/);
assert.match(boot, /people-no-recent-contacts/);
assert.match(boot, /people-recent-unavailable/);
assert.match(read("botui/ui/suite/people/modules/people-state/01_state_helpers.js"), /recentContacts: \[\]/);
assert.match(read("botui/ui/suite/people/modules/people-state/02b_contact_profile.js"), /state\.recentContacts \|\| \[\]/);
for (const loc of ["en","pt-BR","es","fr","de","it","ja","ko","ru","zh-CN"]) {
  const ftl = read(`botlib/locales/${loc}/contacts.ftl`);
  assert.match(ftl, /people-no-recent-contacts\s*=/, `${loc}: empty recent key`);
}
console.log("issue 4635 people recent contacts: PASS");
