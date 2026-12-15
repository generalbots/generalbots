"use strict";

/*
 * #4138 — package-script path guard.
 *
 * `npm test` is a long `node … && node … && …` chain. When one entry names a
 * file that is not in the checkout, the suite runs for minutes and then dies
 * with `MODULE_NOT_FOUND`, hiding the stale entry. This guard parses every
 * `node <path>` entry in every package.json script, resolves it against the
 * package directory (the cwd npm uses) and fails before the suite starts with
 * the exact missing path.
 *
 * It checks files only — it does not execute them. A renamed regression test
 * must update the command in the same commit; this guard makes that explicit.
 *
 * Run: node tests/test_entry_paths.test.js
 *      node tests/test_entry_paths.test.js /tmp/fixture/package.json
 */

const fs = require("fs");
const path = require("path");

const packageJson = process.argv[2]
  ? path.resolve(process.argv[2])
  : path.join(__dirname, "..", "package.json");
const packageDir = path.dirname(packageJson);

let failures = 0;
let entries = 0;
let scripts = 0;

function fail(message) {
  failures++;
  console.error("FAIL " + message);
}

let manifest;
try {
  manifest = JSON.parse(fs.readFileSync(packageJson, "utf8"));
} catch (error) {
  console.error(`FAIL cannot read ${packageJson}: ${error.message}`);
  process.exit(1);
}

const scriptTable = manifest.scripts || {};
const scriptNames = Object.keys(scriptTable);

for (const name of scriptNames) {
  const command = scriptTable[name];
  if (typeof command !== "string" || command.trim() === "") {
    fail(`script "${name}" is empty or not a string`);
    continue;
  }

  scripts++;
  let matched = 0;
  // `node <path>`; skip node options such as `node --check`.
  for (const match of command.matchAll(/\bnode\s+((?!--)[^\s&|;]+)/g)) {
    const raw = match[1].replace(/^['"]|['"]$/g, "");
    if (!raw || raw.includes("$")) continue;
    matched++;
    entries++;

    const target = path.resolve(packageDir, raw);
    let present = false;
    try {
      present = fs.statSync(target).isFile();
    } catch (error) {
      present = false;
    }

    if (!present) {
      fail(
        `script "${name}" references a missing test file: ${raw}\n` +
        `       resolved: ${target}\n` +
        `       npm would stop here with MODULE_NOT_FOUND`,
      );
    }
  }

  if (matched === 0) {
    fail(`script "${name}" has no "node <path>" entry to verify: ${command}`);
  }
}

if (entries === 0) {
  fail("no node test entries found in " + packageJson);
}

if (failures > 0) {
  console.error(
    `test_entry_paths: ${failures} problem(s) in ${entries} entries across ` +
    `${scripts} scripts`,
  );
  process.exit(1);
}

console.log(
  `test_entry_paths: ${entries} node entries across ${scripts} scripts, all present`,
);
