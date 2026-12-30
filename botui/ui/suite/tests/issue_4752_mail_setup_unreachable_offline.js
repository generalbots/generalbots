#!/usr/bin/env node
"use strict";
/* #4752 — a mail-server reachability failure is not an account-list load error. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const window = {};
const document = { addEventListener() {}, querySelector() { return null; }, querySelectorAll() { return []; } };
vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../mail/modules/00c_mail_setup.js"), "utf8"),
  { window, document, String, Array, Object, RegExp, console }
);
const setup = window.GBMailSetup;
assert.ok(setup && typeof setup.classify === "function", "GBMailSetup exposes classify");

const english = "Could not reach the mail server mail.pragmatismo.com.br on port 587. Check your connection and retry.";
const portuguese = "Não foi possível contactar o servidor de e-mail. Nada foi enviado.";
const loaded = "Could not load your mail accounts. Nothing was sent.";
assert.equal(setup.classify(english), "server_unreachable");
assert.equal(setup.classify(portuguese), "server_unreachable");
assert.equal(setup.describe(english).code, "server_unreachable");
assert.equal(setup.describe(english).message, "Could not reach the mail server. Nothing was sent.");
assert.equal(setup.classify(loaded), "load_failed");
assert.equal(setup.classify("DB connection error: password_encrypted could not be read"), "load_failed");
console.log("issue 4752 mail setup unreachable classification: PASS");
