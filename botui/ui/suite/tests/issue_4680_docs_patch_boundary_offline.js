#!/usr/bin/env node
"use strict";

/*
 * #4680 D02 — offline save-path contract for plain Word text-node edits.
 *
 * Edits crossing a hyperlink boundary or multiple formatting runs must use the
 * typed fidelity refusal path (`fidelity=model_only`,
 * `fidelity_reason=doc_save_fidelity_refused`) for both explicit save and
 * autosave, keep the opened Drive DOCX byte-for-byte unchanged, and retain the
 * edit in the Docs draft copy. Edits inside one bold run (Tax -> Fee & VAT)
 * and formatting-only rich edits must keep working.
 *
 * Run: node botui/ui/suite/tests/issue_4680_docs_patch_boundary_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const BOTDOCS = "botserver/crates/botdocs/src";

// 1. Plain run patcher refuses structural boundaries and multi-run ranges.
{
  const runs = read(`${BOTDOCS}/docx_patch/runs.rs`);
  assert.ok(runs.includes("changed_start < boundary && boundary < changed_end"));
  assert.ok(runs.includes("let touched = offsets"));
  assert.match(runs, /if touched > 1\s*\{\s*return None;/);
}

// 2. The rich editor selection path must gate changed text through the same
//    eligibility and must not fall through to patch_rich_paragraph when it
//    returns None.
{
  const patch = read(`${BOTDOCS}/docx_patch/mod.rs`);
  const gate = patch.indexOf("source.display_text != rich.text");
  const check = patch.indexOf(
    "paragraph_splices_with_depth(xml, &spans, *index, &rich.text, depth)",
    gate,
  );
  const richCall = patch.indexOf("patch_rich_paragraph(xml, &source, rich)", check);
  assert.ok(gate >= 0, "rich selection must check changed text against plain eligibility");
  assert.ok(check > gate, "changed rich text must call paragraph_splices_with_depth");
  assert.ok(patch.indexOf(".is_none()", check) > check, "refusal is keyed on None splices");
  assert.ok(richCall > check, "rich formatter only runs for eligible text edits or format-only deltas");
}

// 3. Autosave and save share the save-back path, whose default refusal is
//    model_only / doc_save_fidelity_refused and never a silent rebuild.
{
  const crud = read(`${BOTDOCS}/handlers_api/crud.rs`);
  const autosave = crud.slice(crud.indexOf("pub async fn handle_autosave"));
  assert.match(autosave, /handle_save_document\(State\(state\), user, Json\(req\)\)/);
  assert.match(crud, /save_with_write_back\(/);

  const lower = read(`${BOTDOCS}/storage_save_back/lower_fidelity.rs`);
  assert.match(lower, /patch_docx_with_content\(/);
  assert.match(lower, /if !request\.regenerate\.allows\(\)\s*\{\s*return Err\(refusal\(report\)\);/);

  const payload = read(`${BOTDOCS}/storage_save_back/payload.rs`);
  assert.match(payload, /SaveBackError::FidelityRefused/);
  assert.match(payload, /SaveFidelity::ModelOnly/);
  assert.match(payload, /fidelity_reason = Some\(error\.code\(\)\.to_string\(\)\)/);

  const error = read(`${BOTDOCS}/storage_save_back_error.rs`);
  assert.match(error, /Self::FidelityRefused \{ \.\. \} => "doc_save_fidelity_refused"/);

  const ui = read("botui/ui/suite/docs/modules/02_save.js");
  assert.match(ui, /saved\.fidelity !== "model_only"/);
  assert.match(ui, /reason !== "doc_save_fidelity_refused"/);
  assert.match(ui, /!saved\.untouched_source/);
}

// 4. Rust regression coverage for the rich selection path and save-back
//    model_only refusal stays in the tree.
{
  const richTests = read(`${BOTDOCS}/docx_patch_rich_tests.rs`);
  assert.match(richTests, /fn rich_editor_refuses_hyperlink_and_formatting_run_crossings/);
  assert.match(richTests, /fn rich_editor_plain_bold_replacement_keeps_hyperlink_bytes/);
  const saveTests = read(`${BOTDOCS}/storage_save_back_refusal_tests.rs`);
  assert.match(saveTests, /fn hyperlink_and_formatting_run_crossings_report_model_only_and_keep_source/);
}

console.log("PASS issue_4680_docs_patch_boundary_offline");
