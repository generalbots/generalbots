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
  assert.match(fingerprint, /let has_source_markers =/);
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

// 4. Remaining full-document passes on the 10k save path are gated by cheap
//    probes or skipped entirely for plain virtualized documents.
{
  const fingerprint = read(`${BOTDOCS}/docx_fidelity/fingerprint.rs`);
  for (const needle of [
    "fn contains_any(xml: &str, needles: &[&str]) -> bool",
    "let has_revisions = contains_any",
    "let has_sections = xml.contains(\"sectPr\")",
    "fn paragraph_pPr(own: &str) -> Vec<String>",
    "fn sect_pr_elements(xml: &str) -> Vec<String>",
  ]) {
    assert.ok(fingerprint.includes(needle), `fingerprint missing fast guard: ${needle}`);
  }
  assert.ok(
    fingerprint.includes("targets.iter().all(|target| !xml.contains(target))"),
    "outer_elements/tag_slices must probe before walking every tag",
  );

  const validate = read(`${BOTDOCS}/docx_fidelity/validate.rs`);
  assert.match(validate, /let has_paragraph_markers = \|fp: &StructuralFingerprint\|/);
  assert.match(validate, /if !has_paragraph_markers\(&before\) && !has_paragraph_markers\(&after\)/);

  const review = read(`${BOTDOCS}/docx_fidelity/review.rs`);
  assert.match(
    review,
    /fn collect_comment_ids\(xml: &str\)[\s\S]{0,220}has_review_pairing_markup\(xml\)/,
    "comment-id scan must stop when the part has no review markup",
  );

  const fidelityPackage = read(`${BOTDOCS}/docx_fidelity/package.rs`);
  for (const needle of [
    "fn read_parts_skipping(",
    "fn validate_package_with_document(",
    "skip == Some(name.as_str())",
    "if !has_comment_anchor",
    "part_names(original)",
  ]) {
    assert.ok(fidelityPackage.includes(needle), `package validation missing fast path: ${needle}`);
  }
  assert.equal(
    fidelityPackage.includes("Cursor::new(bytes.to_vec())"),
    false,
    "package validation must borrow the archive bytes instead of cloning the whole package",
  );

  const scan = read(`${BOTDOCS}/docx_patch/scan.rs`);
  for (const needle of [
    "pub(crate) fn own_fragment",
    "pub(crate) fn plain_paragraph_text",
    "let next_open = xml[pos..].find(\"<w:p\")",
  ]) {
    assert.ok(scan.includes(needle), `paragraph scan missing fast path: ${needle}`);
  }

  const mod = read(`${BOTDOCS}/docx_patch/mod.rs`);
  assert.ok(mod.includes("let plain_default_style = styles.map_or(true"), "plain source fast path missing");
  assert.ok(mod.includes("visible_texts[slot] == rich.text"), "plain paragraph compare missing");
  assert.ok(mod.includes("let has_zones = content_html.contains(\"docs-header-zone\")"));
  assert.ok(mod.includes("windows(6)"), "table probe must not lowercase the full HTML body");

  const tables = read(`${BOTDOCS}/docx_patch/tables.rs`);
  assert.ok(tables.includes("plan_table_edits"), "table planner still present");
  const tableScan = read(`${BOTDOCS}/docx_patch/table_scan.rs`);
  assert.ok(tableScan.includes("if !contains_ascii_ci(html, b\"<table\")"));
  assert.ok(tableScan.includes("if !xml.contains(\"<w:tbl\")"));

  const patchPackage = read(`${BOTDOCS}/docx_patch/package.rs`);
  assert.match(patchPackage, /fn rewrite_package_known/);
  const finishSource = read(`${BOTDOCS}/docx_patch/finish.rs`);
  assert.ok(
    finishSource.includes("rewrite_package_known"),
    "finish_patch must avoid inflating the original document part just to prove it changed",
  );
  assert.ok(
    finishSource.includes("validate_package_with_document"),
    "package validation must reuse the already decompressed document parts",
  );

  const upgrade = read(`${BOTDOCS}/storage_docx_upgrade.rs`);
  for (const needle of [
    "fn table_free_packages()",
    "fn package_key(package_bytes: &[u8]) -> String",
    "if known_table_free {",
  ]) {
    assert.ok(upgrade.includes(needle), `table upgrade probe missing cache: ${needle}`);
  }
  assert.equal(
    upgrade.includes("stored_html.to_ascii_lowercase().contains"),
    false,
    "table probe must not allocate a lowercased copy of the whole body",
  );

  const sections = read(`${BOTDOCS}/docx_fidelity/sections.rs`);
  assert.match(sections, /document_xml\.matches\("<w:sectPr"\)\.count\(\) == 1/);
  const bindings = read(`${BOTDOCS}/docx_fidelity/section_bindings.rs`);
  assert.match(bindings, /let sections = document_xml\.matches\("<w:sectPr"\)\.count\(\);/);

  const history = read(`${BOTDOCS}/handlers_api/history.rs`);
  assert.equal(
    history.includes("serde_json::from_value::<Document>"),
    false,
    "history snapshot must not round-trip the body through JSON on every save",
  );
}

// 5. A cold/slow worker on the first edit must keep the compact payload, and
//    the worker/WASM is warmed when the virtualized document attaches.
{
  const conflict = read("botui/ui/suite/docs/modules/02a_save_conflict.js");
  assert.equal(
    conflict.includes("finish(null)"),
    false,
    "a slow worker must not downgrade the first compact edit to whole content",
  );
  assert.match(conflict, /finish\(\{\s*outcome:\s*local\s*\}\)/,
    "timeout uses the locally validated block-delta plan");
  const client = read("botui/ui/suite/docs/docs-block-delta-client.js");
  assert.match(client, /function warm\(client\)/);
  assert.match(client, /gb-docs-block-delta-init/);
  assert.match(client, /var client = enhance\(createClient\(config\)\);\s*warm\(client\);/);
  const integration = read("botui/ui/suite/docs/modules/96_virtual_integration.js");
  assert.match(integration, /docsBlockDeltaClient\(\)/,
    "virtualized afterLoad prewarms the block-delta worker");
}

// 6. Server block-patch saves skip repeat Drive sidecar reads: the DOCX
//    fingerprint is cached in-process and unbound docs skip the binding read.
{
  const scope = read(`${BOTDOCS}/storage_cache_scope.rs`);
  for (const needle of [
    "fn content_hashes()",
    "cache_content_hash",
    "cached_content_hash",
    "fn forget_document(doc_id: &str)",
  ]) {
    assert.ok(scope.includes(needle), `source fingerprint cache missing: ${needle}`);
  }
  const source = read(`${BOTDOCS}/storage_docx_source.rs`);
  const cachedCheck = indexOfOrFail(
    source,
    "if let Some(cached) = cached_content_hash(user_identifier, doc_id)",
    "cached DOCX fingerprint check",
  );
  const driveRead = indexOfOrFail(
    source,
    "let Ok(bytes) = store.read(&path).await else",
    "cold DOCX fingerprint read",
  );
  assert.ok(cachedCheck < driveRead,
    "the in-process fingerprint must answer before the Drive fingerprint GET");
  const binding = read(`${BOTDOCS}/state_save_binding.rs`);
  assert.match(binding, /fn save_binding_absent/);
  assert.match(binding, /fn mark_save_binding_absent/);
  const payload = read(`${BOTDOCS}/storage_save_back/payload.rs`);
  assert.match(payload, /state\.save_binding_absent\(user_id, doc_id\)\.await/);
  assert.match(payload, /mark_save_binding_absent\(user_id, doc_id\)\.await/);
  const state = read(`${BOTDOCS}/state.rs`);
  assert.match(state, /save_binding_absent:\s*tokio::sync::Mutex/);
}

console.log("issue_4833_docs_save_latency_offline: OK");
