#!/usr/bin/env node
"use strict";

/*
 * #4685 D07 — offline UI proof for the four Docs save outcomes and the
 * returned revision contract.
 *
 * 1. Original-preserved, draft-only, revision-conflict, model-only and
 *    explicit regenerated-copy outcomes are visually distinct.
 * 2. A supported save records the returned `new_version` and sends it as the
 *    next `expected_version`.
 * 3. A 409 conflict-guard merge retries on the returned revision, keeps both
 *    overlapping blocks and remains a conflict review, not a clean Saved.
 * Run: node botui/ui/suite/tests/issue_4685_d07_ui_states_revision_offline.js
 */

const h = require("./issue_4685_d07_ui_harness");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

(async function main() {
  // --- 1. distinct UI states ---------------------------------------------
  const notice = h.makeNotice();
  const preserved = notice.show({
    id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "report.docx", in_place: true },
    fidelity: "preserved",
    message: "Saved to report.docx (original preserved)",
  });
  const inPlace = notice.show(h.inPlaceResponse(1, 2));
  check(
    preserved.title === "Saved" && preserved.className.indexOf("is-ok") !== -1 &&
      preserved.text.indexOf("Fidelity: preserved — the original package was kept") !== -1 &&
      inPlace.title === "Saved" &&
      inPlace.text.indexOf("Written in place: docs/u/doc-1.json") !== -1 &&
      inPlace.text.indexOf("Fidelity: in place") !== -1 &&
      preserved.text !== inPlace.text,
    "original-preserved and in-place receipts both succeed but name different outcomes"
  );

  const draftPage = h.makeDocsPage({
    responses: [{
      status: 413,
      body: { success: false, code: "office_payload_too_large", error: "Document too large" },
    }],
  });
  await h.schedule(draftPage, "<p>draft only edit</p>", "Report");
  const draftNotice = h.noticeInfo(draftPage);
  const draft = draftPage.sandbox.GBOfflineDraft.load("docs:doc-1");
  const draftBanner = h.findNode(draftPage.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  check(
    draftPage.saveStatus.textContent === "Save failed — draft kept locally" &&
      draftNotice.visible && draftNotice.title === "Save failed" &&
      draftNotice.className.indexOf("is-error") !== -1 &&
      draftNotice.text.indexOf("Why: the request exceeds a spreadsheet memory, size or range limit") !== -1 &&
      !!(draft && draft.c === "<p>draft only edit</p>") &&
      !!draftBanner && h.textOf(draftBanner).indexOf("local draft is available") !== -1,
    "draft-only failure is distinguished from Saved and preserves the local body"
  );

  const conflictPage = h.makeDocsPage({
    responses: [{
      status: 409,
      body: {
        error: "The document changed since you loaded it",
        code: "doc_save_version_conflict", id: "doc-1",
        expected_version: 1, current_version: 2,
        current_content: "<p>remote edit</p>",
      },
    }],
  });
  await h.schedule(conflictPage, "<p>conflict local edit</p>", "Report");
  const conflictNotice = h.noticeInfo(conflictPage);
  const conflictDraft = conflictPage.sandbox.GBOfflineDraft.load("docs:doc-1");
  check(
    conflictPage.calls.length === 1 &&
      conflictPage.saveStatus.textContent === "Save failed — draft kept locally" &&
      conflictPage.saveStatus.textContent !== "All changes saved" &&
      conflictNotice.visible && conflictNotice.title === "Save failed" &&
      conflictNotice.className.indexOf("is-error") !== -1 &&
      conflictNotice.text.indexOf("Why: the opened file changed on Drive since it was opened") !== -1 &&
      conflictNotice.text.indexOf("Next step: Reload the latest Drive file or use Save a copy") !== -1 &&
      !!(conflictDraft && conflictDraft.c === "<p>conflict local edit</p>") &&
      conflictNotice.text !== draftNotice.text,
    "revision conflict is distinguished from draft-only and never paints Saved"
  );

  const modelOnlyResponse = {
    id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: false },
    fidelity: "model_only", fidelity_reason: "doc_save_fidelity_refused",
    untouched_source: { bucket: "u.gbai", path: "report.docx", in_place: false },
    docx_patch: {
      preserved: 0, re_emitted: 0,
      warnings: [{ code: "table_style_change", table: 0 }],
    },
    message: "Saved to docs/u/doc-1.json (the opened file report.docx was left untouched)",
  };
  const modelOnly = notice.show(modelOnlyResponse);
  const regenerated = notice.show({
    id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.regenerated.docx", in_place: false },
    fidelity: "regenerated", fidelity_reason: "table_style_change",
    docx_patch: {
      preserved: 0, re_emitted: 1,
      warnings: [{ code: "table_style_change", table: 0 }],
    },
    message: "Saved a lower-fidelity copy; the opened file report.docx was left untouched",
  });
  check(
    modelOnly.title === "Saved with a warning" &&
      modelOnly.className.indexOf("is-warn") !== -1 &&
      modelOnly.text.indexOf("The opened file was left untouched: report.docx") !== -1 &&
      modelOnly.text.indexOf("Fidelity: editor model only") !== -1,
    "model-only refusal names the untouched original and is never a clean Saved"
  );
  check(
    regenerated.title === "Saved with a warning" &&
      regenerated.className.indexOf("is-warn") !== -1 &&
      regenerated.text.indexOf("Written as a copy: docs/u/doc-1.regenerated.docx") !== -1 &&
      regenerated.text.indexOf("Fidelity: regenerated — rebuilt from the editor model") !== -1 &&
      regenerated.text.indexOf("Some formatting from the source may be lost.") !== -1 &&
      regenerated.text !== modelOnly.text && regenerated.title !== inPlace.title,
    "explicit regenerated copy is distinguished from preserved, model-only and clean Saved"
  );

  // --- 2. supported save returns and reuses the revision ------------------
  const revisionPage = h.makeDocsPage({
    guard: true,
    responses: [
      { status: 200, body: h.inPlaceResponse(1, 2) },
      { status: 200, body: h.inPlaceResponse(2, 3) },
    ],
  });
  check(
    revisionPage.article.dataset.serverVersion === "1",
    "opening at revision 1 records that base revision"
  );
  await h.schedule(revisionPage, "<p>first supported edit</p>", "Report");
  check(
    revisionPage.calls.length === 1 &&
      h.parseBody(revisionPage.calls[0]).expected_version === 1 &&
      revisionPage.article.dataset.serverVersion === "2" &&
      revisionPage.saveStatus.textContent === "All changes saved" &&
      revisionPage.sandbox.GBOfflineDraft.load("docs:doc-1") === null &&
      h.noticeInfo(revisionPage).title === "Saved",
    "a supported edit records the returned new_version as its source revision"
  );
  await h.schedule(revisionPage, "<p>second supported edit</p>", "Report");
  check(
    revisionPage.calls.length === 2 &&
      h.parseBody(revisionPage.calls[1]).expected_version === 2 &&
      h.parseBody(revisionPage.calls[1]).content === "<p>second supported edit</p>" &&
      revisionPage.article.dataset.serverVersion === "3" &&
      revisionPage.saveStatus.textContent === "All changes saved",
    "the next edit sends the returned revision as expected_version"
  );

  // --- 3. 409 recovery keeps both versions and never false-conflicts ------
  const mergePage = h.makeDocsPage({
    guard: true,
    responses: [
      {
        status: 409,
        body: {
          error: "The document changed since you loaded it",
          code: "doc_save_version_conflict", id: "doc-1",
          expected_version: 1, current_version: 2,
          current_content: "<p>remote edit</p>",
          retry_with: { expected_version: 2 },
        },
      },
      { status: 200, body: h.inPlaceResponse(2, 3) },
    ],
  });
  await h.schedule(mergePage, "<p>local edit</p>", "Report");
  const firstConflictBody = h.parseBody(mergePage.calls[0]);
  const mergedRetryBody = mergePage.calls.length > 1 ? h.parseBody(mergePage.calls[1]) : {};
  const mergeNotice = h.noticeInfo(mergePage);
  check(
    mergePage.calls.length === 2 &&
      firstConflictBody.expected_version === 1 &&
      firstConflictBody.content === "<p>local edit</p>" &&
      mergedRetryBody.expected_version === 2 &&
      mergedRetryBody.content.indexOf('data-gb-conflict-side="local"') !== -1 &&
      mergedRetryBody.content.indexOf("<p>local edit</p>") !== -1 &&
      mergedRetryBody.content.indexOf('data-gb-conflict-side="remote"') !== -1 &&
      mergedRetryBody.content.indexOf("<p>remote edit</p>") !== -1 &&
      mergedRetryBody.allow_regenerate === undefined &&
      mergedRetryBody.overwrite === undefined,
    "409 recovery merges both revisions and retries on the returned revision only"
  );
  check(
    mergePage.saveStatus.textContent === "Conflict — both versions kept; review the document" &&
      mergePage.saveStatus.getAttribute("data-conflict") === "1" &&
      mergePage.saveStatus.textContent !== "Another editor saved first — your draft is still kept" &&
      mergePage.article.dataset.serverVersion === "3" &&
      mergePage.sandbox.GBOfflineDraft.load("docs:doc-1") === null &&
      (!mergeNotice.visible || mergeNotice.title !== "Saved"),
    "a merged overlapping save stays a conflict review, not a stale warning or clean Saved"
  );

  if (failures.length) {
    console.error("#4685 D07 UI/revision checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4685 D07 UI/revision checks passed: " + passed);
})().catch(function (error) {
  console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
