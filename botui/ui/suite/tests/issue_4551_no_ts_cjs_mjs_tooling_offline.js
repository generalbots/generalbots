#!/usr/bin/env node
"use strict";

/*
 * #4551 — tracked repository has no .ts/.tsx/.mts/.cts/.cjs/.mjs files and the
 * Rust-only tooling guard checks those extensions case-insensitively.
 * Run: node botui/ui/suite/tests/issue_4551_no_ts_cjs_mjs_tooling_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

const tracked = execFileSync("git", ["ls-files", "--cached"], { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 })
  .split(/\r?\n/).filter(Boolean);
const forbidden = tracked.filter((file) => /\.(?:ts|tsx|mts|cts|cjs|mjs)$/i.test(file));
assert.deepStrictEqual(forbidden, [], `tracked TypeScript/module files remain: ${forbidden.join(", ")}`);

const guard = read("scripts/botcheck/src/bin/check-rust-only-tooling.rs");
assert.match(guard, /const FORBIDDEN_SCRIPT_EXTENSIONS: \[&str; 6\] = \["ts", "tsx", "mts", "cts", "cjs", "mjs"\];/);
assert.match(guard, /fn is_forbidden_script_file\(path: &str\) -> bool/);
assert.match(guard, /path\.to_ascii_lowercase\(\)/);
assert.match(guard, /forbidden TypeScript\/module file/);
assert.match(guard, /scripts\/legacy\.mjs/);
assert.match(guard, /web\/types\.d\.ts/);

for (const rel of [
  "botbook/site/astro.config.js",
  "botbook/site/src/content.config.js",
  "botbook/site/src/lib/books.js",
  "botbook/site/src/lib/nav.js",
  "botskills/engineering/systematic-debugging/condition-based-waiting-example.js",
  "botskills/research/last30days/scripts/lib/vendor/bird-search/bird-search.js",
  "botui/ui/suite/public/sounds/manifest.js",
  "botui/ui/suite/vendor/pdfjs/pdf.min.js",
  "botui/ui/suite/vendor/pdfjs/pdf.worker.min.js"
]) {
  assert.ok(exists(rel), `${rel} exists`);
}
for (const rel of [
  "botbook/site/astro.config.mjs",
  "botbook/site/src/content.config.ts",
  "botbook/site/src/lib/books.ts",
  "botbook/site/src/lib/nav.ts",
  "botskills/engineering/systematic-debugging/condition-based-waiting-example.ts",
  "botskills/research/last30days/scripts/lib/vendor/bird-search/bird-search.mjs",
  "botui/ui/suite/public/sounds/manifest.ts",
  "botui/ui/suite/vendor/pdfjs/pdf.min.mjs",
  "botui/ui/suite/vendor/pdfjs/pdf.worker.min.mjs"
]) {
  assert.ok(!exists(rel), `${rel} was removed`);
}

assert.match(read("botbook/site/astro.config.js"), /defineConfig/);
assert.match(read("botbook/site/src/content.config.js"), /defineCollection/);
assert.match(read("botbook/site/src/lib/books.js"), /@typedef \{"lite" \| "standard" \| "ops" \| "dev"\} BookId/);
assert.match(read("botui/ui/suite/assistant/modules/18b_pdf_view.js"), /pdf\.min\.js/);
assert.match(read("botui/ui/suite/assistant/modules/18b_pdf_view.js"), /pdf\.worker\.min\.js/);
assert.match(read("botskills/engineering/systematic-debugging/condition-based-waiting.md"), /condition-based-waiting-example\.js/);
assert.match(read("botskills/research/last30days/scripts/lib/vendor/bird-search/package.json"), /"main": "bird-search\.js"/);
assert.match(read("scripts/botcheck/src/bin/last30days/group18.rs"), /bird-search\/bird-search\.js/);
assert.match(read("scripts/botcheck/src/bin/last30days/group17.rs"), /bird-search\.js/);
assert.match(read("scripts/botcheck/runtime-baseline.json"), /bird-search\.js/);
assert.ok(!read("scripts/botcheck/runtime-baseline.json").includes("bird-search.mjs"));

console.log("issue 4551 no tracked TypeScript/CJS/MJS and guard: PASS");
