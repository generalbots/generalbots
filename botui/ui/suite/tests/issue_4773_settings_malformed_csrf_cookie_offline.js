#!/usr/bin/env node
"use strict";
/* #4773 — a malformed CSRF cookie must not throw before Settings can report authorization. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

let cookie = "csrf_token=%ZZ";
let status = 403;
const calls = [];
const window = {
  __GBSettingsMain: { apiUrl: value => "/api/directory" + value },
  fetch: async (url, options) => {
    calls.push({ url, options });
    return { redirected: false, ok: status === 200, status, json: async () => ({ rows: [] }) };
  }
};
const document = { get cookie() { return cookie; } };
vm.runInNewContext(fs.readFileSync(path.join(__dirname,
  "../settings/main/06_users_groups.js"), "utf8"), { window, document, URLSearchParams, Promise });

(async () => {
  const request = window.__GBSettingsMain._ugCommon.request;
  await assert.rejects(request("/users", "POST", { username: "Alice" }), error => error.status === 403);
  assert.strictEqual(calls[0].options.headers["X-CSRF-Token"], undefined,
    "malformed cookie is omitted and the server can return its normal permission error");
  cookie = "csrf_token=opaque%2Ftoken";
  status = 200;
  await request("/users", "POST", { username: "Alice" });
  assert.strictEqual(calls[1].options.headers["X-CSRF-Token"], "opaque/token");
  console.log("issue 4773 malformed CSRF cookie handling: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
