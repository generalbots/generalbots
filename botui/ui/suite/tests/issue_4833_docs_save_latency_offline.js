#!/usr/bin/env node
"use strict";

/* #4833 — offline latency regression contract for the Docs block-patch save path.
 *
 * Live verification found that a ~160 B block patch still spent minutes in
 * server-side work after the body/meta write. The hot save path must:
 *   1. resolve the stored document once per save (title, namespace and block
 *      patch reuse that load) instead of re-reading it for each helper;
 *   2. skip the load-time DOCX table upgrade unless `word/document.xml`
 *      actually has `w:tbl`, and use the owner-scoped package cache;
 *   3. skip per-paragraph preservation work on byte-identical paragraphs and
 *      on plain documents without fields/reviews/notes/bookmarks;
 *   4. not repeat the same whole-document preservation pass.
 *
 * Run: node botui/ui/suite/tests/issue_4833_docs_save_latency_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const BOTDOCS = "botserver/crates/botdocs/src";

function indexOfOrFail(source, needle, label) {
  const at = source.indexOf(needle);
  assert.ok(at >= 0, `${label}: expected ${needle}`);
  return at;
}

// 1. Load-time table upgrade is gated on an actual w:tbl in document.xml.
{
  const upgrade = read(`${BOTDOCS}/storage_docx_upgrade.rs`);
  const gate = indexOfOrFail(
    upgrade,
    "if !document_xml_has_table(&document_xml)",
    "table-upgrade gate",
  );
  const convert = indexOfOrFail(
    upgrade,
    "let imported = convert(package_bytes)",
    "table-upgrade conversion",
  );
  assert.ok(gate < convert, "w:tbl check must run before full DOCX -> HTML conversion");
  assert.match(upgrade, /fn document_xml_has_table/);
  assert.match(upgrade, /fn upgrade_with_converter/);
  assert.match(
    upgrade,
    /if stored_html_has_table\(content\)\s*\{\s*return;/,
    "already-upgraded body must skip the package download entirely",
  );
}

// 2. Save handlers resolve the stored document once and reuse it.
{
  const drive = read(`${BOTDOCS}/storage_drive.rs`);
  assert.match(
    drive,
    /upgrade_loaded_content\(state, user_identifier, doc_id, &mut content\)\.await;/,
    "document loads keep the guarded table-upgrade hook",
  );

  const crud = read(`${BOTDOCS}/handlers_api/crud.rs`);
  const prepare = read(`${BOTDOCS}/handlers_api/save_prepare.rs`);
  assert.match(prepare, /fn save_namespace_with_stored/);
  assert.match(prepare, /fn effective_title\(stored: Option<&Document>/);
  assert.match(prepare, /fn effective_content\(\s*stored: Option<&Document>/);
  assert.match(prepare, /fn saved_stored_document/);
  assert.match(read(`${BOTDOCS}/handlers_api/mod.rs`), /mod save_prepare;/);
  for (const handler of ["handle_docs_save", "handle_save_document"]) {
    const body = crud.slice(crud.indexOf(`pub async fn ${handler}`));
    const namespaceCall = body.indexOf("save_namespace_with_stored");
    const storedCall = body.indexOf("saved_stored_document");
    assert.ok(namespaceCall >= 0 && storedCall > namespaceCall, `${handler} must reuse one stored-document load`);
    assert.equal(
      body.includes("effective_title(&state"),
      false,
      `${handler} must not reload the document for the title`,
    );
    assert.equal(
      body.includes("save_content(&state"),
      false,
      `${handler} must not reload the document for a block patch`,
    );
  }

  const blockPatch = read(`${BOTDOCS}/handlers_api/save_block_patch.rs`);
  assert.match(blockPatch, /pub\(crate\) fn patch_content\(/);
  assert.match(blockPatch, /stored: Option<&Document>/);
  assert.equal(
    blockPatch.includes("load_document_from_drive"),
    false,
    "block patch must consume the preloaded stored document, not reload it",
  );
}

// 3. Preservation passes skip unchanged/plain work instead of rescanning
//    every paragraph for each check.
{
  const validate = read(`${BOTDOCS}/docx_fidelity/validate.rs`);
  assert.match(validate, /before_xml\[old_span\.start\.\.old_span\.end\]/);
  assert.match(validate, /validate_text_edit_allowed_with_depth/);

  const fingerprint = read(`${BOTDOCS}/docx_fidelity/fingerprint.rs`);
  assert.match(fingerprint, /let has_source_markers = \[/);
  assert.match(fingerprint, /let has_paragraph_properties = xml\.contains\("pPr"\)/);
  assert.match(fingerprint, /paragraph_anchors\.resize_with\(spans\.len\(\), Vec::new\)/);

  for (const [file, needle] of [
    ["docx_fidelity/review_threads.rs", "fn has_review_pairing_markup"],
    ["docx_fidelity/review.rs", "has_review_pairing_markup(xml)"],
    ["docx_fidelity/anchors.rs", "if !xml.contains(\"bookmarkStart\")"],
    ["docx_fidelity/anchors.rs", "w:footnoteReference"],
    ["docx_fidelity/notes.rs", "if !xml.contains(\"footnoteReference\")"],
    ["docx_fidelity/fields.rs", "if !xml.contains(\"w:fldChar\")"],
  ]) {
    assert.ok(read(`${BOTDOCS}/${file}`).includes(needle), `${file} missing fast path: ${needle}`);
  }

  const patch = read(`${BOTDOCS}/docx_patch/mod.rs`);
  assert.ok(
    patch.indexOf("let source_text = paragraph_text_with_depth") >
      patch.indexOf("let rich_paragraphs = content_html"),
    "raw run text must be computed lazily after the rich comparison",
  );

  const finish = read(`${BOTDOCS}/docx_patch/finish.rs`);
  assert.equal(
    finish.includes("validate_document_preservation(before, after)"),
    false,
    "finish_patch must not repeat the preservation pass core already ran",
  );
}

console.log("issue_4833_docs_save_latency_offline: OK");
