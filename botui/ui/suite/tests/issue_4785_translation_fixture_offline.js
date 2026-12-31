"use strict";

/* #4785 — the sample tenant must exercise glossary review and approval without
 * a provider call. This is a source-level contract check for the Rust seed. */
const fs = require("fs");
const seed = fs.readFileSync(
  "botserver/crates/botsampledata/src/branch/common/workplace.rs", "utf8"
);

function includes(source, needle, message) {
  if (!source.includes(needle)) throw new Error(message + ": missing " + needle);
}

const branch = "botserver/crates/botsampledata/src/branch";
const inventory = fs.readFileSync(branch + "/inventory.rs", "utf8");
const layers = fs.readFileSync(branch + "/layers.rs", "utf8");
includes(inventory, "tables: super::layers::TRANSLATION_TABLES", "pack uses shared table list");
const owned = layers.match(/const TRANSLATION_TABLES:[^=]*=\s*&\[([^\]]*)\]/);
if (!owned) throw new Error("Translation pack table list missing");

for (const table of [
  "translation_glossaries",
  "translation_terms",
  "translation_jobs",
  "translation_segments",
  "translation_versions",
  "translation_version_segments",
  "translation_spend",
]) {
  includes(owned[1], `"${table}"`, `inventory owns ${table}`);
  includes(seed, `INSERT INTO ${table}`, `seed writes ${table}`);
}

includes(seed, "(\"term-invoice\", \"invoice\", \"fatura\")", "invoice term id is deterministic");
includes(seed, "(\"term-ledger\", \"ledger\", \"livro razão\")", "ledger term id is deterministic");
includes(seed, 'row_id(branch, "translation", key)', "fixture ids are branch-scoped");
for (const key of ["segment-0", "segment-1", "segment-2"]) {
  includes(seed, `\"${key}\"`, `fixture key ${key} is deterministic`);
}
includes(seed, 'row_id(branch, "translation", "version-1")', "version id is deterministic");

includes(seed, '"invoice", "fatura"', "invoice glossary term is seeded");
includes(seed, '"ledger", "livro razão"', "ledger glossary term is seeded");
includes(seed, '"The invoice is overdue."', "mismatch segment is seeded");
includes(seed, '"O pagamento está atrasado."', "mismatch target is visible");
includes(seed, "'Seeded approved version'", "approved version is seeded");
includes(seed, "ON CONFLICT (owner_id, day) DO NOTHING", "spend seed is idempotent");
includes(seed, "record(\n            conn,\n            run,\n            branch,\n            \"translation\",\n            \"translation_version_segments\"", "version segments are purge-registered");

if (seed.includes("reqwest") || seed.includes("provider")) {
  throw new Error("sample fixture must not call a paid translation provider");
}

console.log("issue 4785 Translation fixture: PASS");
