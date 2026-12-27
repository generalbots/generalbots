#!/usr/bin/env node
"use strict";
/* #4781 — ticket mutation helpers must not treat HTTP errors as success. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/tickets/tickets.js");
assert.match(source, /function requireSuccessfulTicketAction\(response\)[\s\S]*?if\s*\(!response\.ok\)\s*throw/,
  "non-success HTTP results reject before refresh");
assert.match(source, /function reportTicketActionFailure[\s\S]*?tickets-action-failed[\s\S]*?GBModal\.alert/,
  "mutation failures are reported through a localized alert");

for (const action of ["changeTicketStatus", "assignTicket", "deleteTicket", "resolveTicket", "closeTicket", "reopenTicket"]) {
  const start = source.indexOf(`window.${action} = function`);
  assert.ok(start >= 0, `${action} helper is present`);
  const end = source.indexOf("\n    window.", start + 1);
  const body = source.slice(start, end < 0 ? source.length : end);
  assert.match(body, /then\(requireSuccessfulTicketAction\)/, `${action} checks HTTP success`);
  assert.match(body, /reportTicketActionFailure/, `${action} reports request failure`);
}

for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/suite-tickets.ftl`);
  assert.strictEqual(catalog.split("\n").filter((line) => line.startsWith("tickets-action-failed =")).length, 1,
    `${locale} has one action-failure message`);
}
assert.match(read("botbook/src/07-user-interface/apps/tickets.md"),
  /check the HTTP result before\nrefreshing/);
console.log("issue 4781 Tickets HTTP action results: PASS");
