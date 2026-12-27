#!/usr/bin/env node
"use strict";
/* #4762 — activity timeline ignores malformed identity collections safely. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/people/modules/people-state/06_relationship_history.js"), "utf8");
const window = { __peopleScope: {} };
vm.runInNewContext(source, { window });
const history = window.GBPeopleHistory;
assert.ok(history, "People relationship history engine loads");

const mixed = history.normalizeRecord({
  id: "activity-1", contact_id: "person-1", person_ids: "not-an-array",
  attendees: { contact_id: "person-2" }, recipients: 12,
}, "xrm");
assert.deepStrictEqual(Array.from(mixed.personIds), ["person-1"], "malformed collections are ignored while scalar identity is retained");
const valid = history.normalizeRecord({
  id: "activity-2", person_ids: ["person-1"], attendees: [{ contact_id: "person-2" }], recipients: [{ contactId: "person-3" }],
}, "xrm");
assert.deepStrictEqual(Array.from(valid.personIds), ["person-1", "person-2", "person-3"], "valid identity collections still contribute timeline participants");
console.log("issue 4762 people timeline malformed identity collections: PASS");
