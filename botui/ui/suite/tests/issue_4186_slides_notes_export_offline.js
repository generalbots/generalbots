#!/usr/bin/env node
"use strict";
/*
 * #4186 — offline regression for Slides speaker-notes export when a deck has no
 * notes master. The Rust preserve path must synthesize the minimal notes master
 * graph instead of refusing notes edits, while truly dangling/malformed master
 * references stay honest refusals. The client keeps its refusal handling for
 * those genuine failures.
 * Run: node botui/ui/suite/tests/issue_4186_slides_notes_export_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const notesCreate = read("botserver/crates/botslides/src/pptx/notes_create.rs");
const synthesis = read("botserver/crates/botslides/src/pptx/notes_master_synthesis.rs");
const guard = read("botserver/crates/botslides/src/pptx/notes_creation_guard.rs");
const preserve = read("botserver/crates/botslides/src/pptx/preserve.rs");
const notesExport = read("botserver/crates/botslides/src/pptx/notes_export.rs");
const notesTests = read("botserver/crates/botslides/src/pptx/issue_4186_notes_export_tests.rs");
const toolbar = read("botui/ui/suite/slides/modules/08_toolbar.js");

assert.ok(
  synthesis.includes("fn package_claims_notes_master(") &&
    synthesis.includes("fn synthesize_notes_master(") &&
    synthesis.includes("NOTES_MASTER_CONTENT_TYPE") &&
    synthesis.includes("THEME_CONTENT_TYPE") &&
    synthesis.includes("THEME_REL") &&
    synthesis.includes("ppt/notesMasters/notesMaster") &&
    synthesis.includes("ppt/theme/theme"),
  "missing notes master synthesis owns master/theme/content-type graph constants"
);

assert.ok(
  notesCreate.includes("synthesize_notes_master(original, &existing)?") &&
    notesCreate.includes("package_claims_notes_master(original, &existing)?") &&
    notesCreate.includes("NOTES_MASTER_CONTENT_TYPE") &&
    notesCreate.includes("THEME_CONTENT_TYPE") &&
    notesCreate.includes("complete_master_link(original, &plan.master_part)"),
  "notes creation synthesizes a missing master and refuses claimed-but-invalid masters"
);

assert.ok(
  guard.includes("<{prefix}notesMasterIdLst><{prefix}notesMasterId ") &&
    guard.includes("notesMasterIdLst"),
  "presentation manifest gets the notesMasterIdLst entry"
);

assert.ok(
  preserve.includes("notes_master_unsupported(original)?") &&
    preserve.includes("PptxPatchWarning::NotesMasterMissing") &&
    !preserve.includes("notes_master(original)?.is_none()"),
  "preserve path synthesizes absent masters but keeps the typed refusal for unsupported cases"
);

assert.ok(
  notesExport.includes("fn notes_master_xml()") &&
    notesExport.includes("fn ensure_notes_content_types(") &&
    notesExport.includes("fn insert_notes_master_id("),
  "regenerated PPTX export still writes its notes master for decks with notes"
);

assert.ok(
  notesTests.includes("fn deck_without_notes_master_exports_with_valid_synthesized_master_and_notes()") &&
    notesTests.includes("fn existing_theme_and_unrelated_parts_are_preserved_on_notes_export()") &&
    notesTests.includes("fn export_wrapper_does_not_refuse_synthesized_notes()") &&
    notesTests.includes("fn dangling_notes_master_reference_is_still_refused_honestly()"),
  "Rust regression covers synthesis, preservation, export wrapper and honest refusal"
);

assert.ok(
  toolbar.includes('if (code === "slides_export_refused")') &&
    toolbar.includes("This presentation cannot be exported safely") &&
    toolbar.includes('if (code === "stale_revision" || status === 409)'),
  "client still reports genuine export refusals instead of swallowing 409"
);

console.log("issue 4186 Slides notes export offline: PASS");
