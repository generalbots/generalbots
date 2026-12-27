#!/usr/bin/env node
"use strict";
/* #4741 — base64 Drive text downloads must decode UTF-8, not binary Latin-1. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { TextDecoder } = require("util");
const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/editor/modules/03_editor_boot_vibe.js"), "utf8");
const match = source.match(/function decodeBase64Utf8\(encoded\) \{[\s\S]*?\n    \}/);
assert.ok(match, "UTF-8 base64 decoder is present");
const decode = new Function("atob", "TextDecoder", `${match[0]}; return decodeBase64Utf8;`)(
  (value) => Buffer.from(value, "base64").toString("binary"), TextDecoder);
const text = "café — 你好 — 👩🏽‍💻\n";
assert.strictEqual(decode(Buffer.from(text, "utf8").toString("base64")), text,
  "multibyte Unicode text survives a Drive download round-trip");
assert.throws(() => decode(Buffer.from([0xc3, 0x28]).toString("base64")),
  /encoded data|invalid/i, "invalid UTF-8 is rejected instead of silently corrupted");
assert.match(source, /var decoded = decodeBase64Utf8\(data\.content\)/,
  "the Drive file load uses the UTF-8 decoder");
assert.match(fs.readFileSync(path.join(root, "botbook/src/12-ecosystem-reference/dev-tools/editor.md"), "utf8"),
  /Base64 file downloads are decoded as UTF-8/);
console.log("issue 4741 Editor UTF-8 download: PASS");
