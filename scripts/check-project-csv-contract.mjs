#!/usr/bin/env node
/**
 * #3735 — project CSV source contract.
 *
 * The project exporter and importer share one CSV shape. The importer must
 * delegate field splitting to the `csv` crate (quoted commas, newlines and
 * `""` escapes) and must read the `progress`/`percent` column, while the
 * exporter must keep writing it. A future edit that goes back to
 * `line.split(',')` or drops the progress column fails here, before CI spends
 * time compiling.
 *
 * Exit 0 when the contract holds, 1 with the reasons otherwise.
 */
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const importer = "botserver/crates/botproject/src/import/import_csv.rs";
const importMod = "botserver/crates/botproject/src/import/mod.rs";
const exportFile = "botserver/crates/botproject/src/export.rs";
const manifest = "botserver/crates/botproject/Cargo.toml";

const problems = [];

function read(relative) {
  const absolute = path.join(root, relative);
  try {
    return fs.readFileSync(absolute, "utf8");
  } catch {
    problems.push(`${relative}: file is missing or unreadable`);
    return "";
  }
}

function requireAll(file, text, needles) {
  for (const needle of needles) {
    if (!text.includes(needle)) {
      problems.push(`${file}: expected to find ${JSON.stringify(needle)}`);
    }
  }
}

const importSource = read(importer);
const importModSource = read(importMod);
const exportSource = read(exportFile);
const manifestSource = read(manifest);

// The importer owns the CSV field model: the crate, not a comma split.
requireAll(importer, importSource, ["csv::ReaderBuilder", '"progress"', '"percent_complete"']);
if (importSource.includes("split(',')") || importSource.includes(".lines()")) {
  problems.push(`${importer}: must not split rows on commas or line endings by hand`);
}

// The module has to be wired into the import dispatcher.
requireAll(importMod, importModSource, ["mod import_csv;"]);
if (!manifestSource.includes("csv = { workspace = true }")) {
  problems.push(`${manifest}: the botproject crate must depend on the workspace csv crate`);
}

// The exporter keeps the column the importer reads.
requireAll(exportFile, exportSource, [
  "name,start,end,duration,progress",
  "task.percent_complete",
]);
if (!exportSource.includes("fn export_csv")) {
  problems.push(`${exportFile}: export_csv is missing`);
}

// A regression suite for both halves lives next to the importer.
const tests = "botserver/crates/botproject/src/import/import_csv_tests.rs";
const testSource = read(tests);
requireAll(tests, testSource, ["quoted_newline", "percent_values", "escaped_quotes"]);

if (problems.length > 0) {
  console.error("Project CSV contract: FAIL");
  for (const problem of problems) {
    console.error(`  - ${problem}`);
  }
  process.exit(1);
}

console.log("Project CSV contract: ok (quoted fields + progress round-trip)");
