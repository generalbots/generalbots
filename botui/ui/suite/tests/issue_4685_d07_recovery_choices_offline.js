#!/usr/bin/env node
"use strict";

/*
 * #4685 D07 — offline proof that every explicit recovery choice preserves the
 * unsaved body, never retries/rebuilds automatically, and remains reachable at
 * 360px with the restored-draft banner and status actions.
 * Run: node botui/ui/suite/tests/issue_4685_d07_recovery_choices_offline.js
 */

const h = require("./issue_4685_d07_ui_harness");
const { isReachableButton } = require("./issue_4685_save_dom_harness");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

(async function main() {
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
  const regeneratedResponse = {
    id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.regenerated.docx", in_place: false },
    fidelity: "regenerated", fidelity_reason: "table_style_change",
    docx_patch: {
      preserved: 0, re_emitted: 1,
      warnings: [{ code: "table_style_change", table: 0 }],
    },
    message: "Saved a lower-fidelity copy; the opened file report.docx was left untouched",
  };

  // --- 1. Retry and Save a copy preserve the exact failed body ------------
  const recoveryPage = h.makeDocsPage({
    responses: [
      {
        status: 413,
        body: { success: false, code: "office_payload_too_large", error: "Document too large" },
      },
      { status: 200, body: h.inPlaceResponse(1, 2) },
    ],
  });
  recoveryPage.sandbox.GBOfflineDraft.save = function () { return false; };
  const copies = [];
  recoveryPage.sandbox.gbDocsSaveBlob = function (blob, name) {
    copies.push({ blob: blob, name: name });
  };
  const failedBody = "<p>failed edit must survive recovery</p>";
  await h.schedule(recoveryPage, failedBody, "Report");
  const recoveryActions = h.buttonsOf(recoveryPage.saveStatus);
  const retryButton = recoveryActions.find(function (button) {
    return button.textContent === "Retry";
  });
  const copyButton = recoveryActions.find(function (button) {
    return button.textContent === "Save a copy";
  });
  check(
    recoveryPage.calls.length === 1 &&
      recoveryPage.saveStatus.getAttribute("data-failure") === "1" &&
      !!retryButton && !!copyButton &&
      recoveryActions.every(isReachableButton) &&
      recoveryPage.article.innerHTML === failedBody,
    "a lost local copy offers reachable Retry and Save a copy choices without auto-retrying"
  );
  if (copyButton) copyButton.click();
  const copiedText = copies.length ? await copies[0].blob.text() : "";
  check(
    copies.length === 1 && copies[0].name === "Report.docx" &&
      copies[0].blob.type === "application/vnd.openxmlformats-officedocument.wordprocessingml.document" &&
      copiedText.slice(0, 2) === "PK" &&
      copiedText.indexOf("failed edit must survive recovery") !== -1,
    "Save a copy writes the exact unsaved body as a DOCX package, not HTML or a server export"
  );
  if (retryButton) retryButton.click();
  await recoveryPage.sandbox.flushDocSave("doc-1");
  check(
    recoveryPage.calls.length === 2 &&
      h.parseBody(recoveryPage.calls[1]).content === failedBody &&
      h.parseBody(recoveryPage.calls[1]).allow_regenerate === undefined &&
      recoveryPage.saveStatus.textContent === "All changes saved" &&
      recoveryPage.article.innerHTML === failedBody,
    "Retry resends the same unsaved body and preserves it until success"
  );

  // --- 1b. Kept-draft refusals still offer explicit safe recovery choices --
  const keptConflictPage = h.makeDocsPage({
    responses: [{
      status: 409,
      body: {
        error: "The document changed since you loaded it",
        code: "doc_save_version_conflict",
        id: "doc-1",
        expected_version: 1,
        current_version: 2,
        current_content: "<p>remote body</p>",
      },
    }],
  });
  const keptConflictCopies = [];
  keptConflictPage.sandbox.gbDocsSaveBlob = function (blob, name) {
    keptConflictCopies.push({ blob: blob, name: name });
  };
  const keptConflictBody = "<p>conflict body stays recoverable</p>";
  await h.schedule(keptConflictPage, keptConflictBody, "Report");
  const keptConflictActions = h.buttonsOf(keptConflictPage.saveStatus);
  const keptConflictCopy = keptConflictActions.find(function (button) {
    return button.textContent === "Save a copy";
  });
  check(
    keptConflictPage.saveStatus.getAttribute("data-failure") === "1" &&
      keptConflictActions.length === 1 &&
      keptConflictActions.every(isReachableButton) &&
      !!keptConflictCopy &&
      !keptConflictActions.some(function (button) {
        return button.textContent === "Retry";
      }) &&
      !!keptConflictPage.sandbox.GBOfflineDraft.load("docs:doc-1"),
    "a conflicted kept draft offers Save a copy and never a blind Retry"
  );
  if (keptConflictCopy) keptConflictCopy.click();
  const keptConflictText = keptConflictCopies.length
    ? await keptConflictCopies[0].blob.text() : "";
  check(
    keptConflictCopies.length === 1 && keptConflictCopies[0].name === "Report.docx" &&
      keptConflictText.slice(0, 2) === "PK" &&
      keptConflictText.indexOf("conflict body stays recoverable") !== -1,
    "Save a copy exports the exact conflicted body as DOCX"
  );

  const keptLimitPage = h.makeDocsPage({
    responses: [
      {
        status: 413,
        body: { success: false, code: "office_payload_too_large", error: "Document too large" },
      },
      { status: 200, body: h.inPlaceResponse(1, 2) },
    ],
  });
  keptLimitPage.sandbox.gbDocsSaveBlob = function () {};
  const keptLimitBody = "<p>large draft kept and retryable</p>";
  await h.schedule(keptLimitPage, keptLimitBody, "Report");
  const keptLimitActions = h.buttonsOf(keptLimitPage.saveStatus);
  const keptRetry = keptLimitActions.find(function (button) {
    return button.textContent === "Retry";
  });
  const keptCopy = keptLimitActions.find(function (button) {
    return button.textContent === "Save a copy";
  });
  check(
    keptLimitPage.saveStatus.getAttribute("data-failure") === "1" &&
      keptLimitActions.length === 2 && keptLimitActions.every(isReachableButton) &&
      !!keptRetry && !!keptCopy &&
      keptLimitPage.saveStatus.textContent === "Save failed — draft kept locally" &&
      !!keptLimitPage.sandbox.GBOfflineDraft.load("docs:doc-1"),
    "a kept 413 draft offers reachable Retry and Save a copy choices"
  );
  if (keptRetry) keptRetry.click();
  await keptLimitPage.sandbox.flushDocSave("doc-1");
  check(
    keptLimitPage.calls.length === 2 &&
      h.parseBody(keptLimitPage.calls[1]).content === keptLimitBody &&
      h.parseBody(keptLimitPage.calls[1]).allow_regenerate === undefined &&
      keptLimitPage.saveStatus.textContent === "All changes saved" &&
      keptLimitPage.article.innerHTML === keptLimitBody,
    "Retry on a kept 413 draft resends the same body through the normal queue"
  );

  // --- 2. Explicit rebuilt copy preserves the body and the original --------
  const rebuildPage = h.makeDocsPage({
    responses: [
      { status: 200, body: modelOnlyResponse },
      { status: 200, body: regeneratedResponse },
    ],
  });
  const unsupportedBody = "<p>unsupported table edit</p>";
  await h.schedule(rebuildPage, unsupportedBody, "Report");
  check(
    rebuildPage.calls.length === 1 &&
      h.parseBody(rebuildPage.calls[0]).allow_regenerate === undefined &&
      rebuildPage.saveStatus.textContent === "Saved with a warning",
    "a model-only refusal never rebuilds automatically"
  );
  const rebuildButton = h.buttonsOf(rebuildPage.host).find(function (button) {
    return button.textContent === "Save a rebuilt copy";
  });
  check(isReachableButton(rebuildButton),
    "the rebuilt-copy choice is a reachable native button");
  if (rebuildButton) rebuildButton.click();
  await rebuildPage.sandbox.flushDocSave("doc-1");
  const rebuiltNotice = h.noticeInfo(rebuildPage);
  check(
    rebuildPage.calls.length === 2 &&
      h.parseBody(rebuildPage.calls[1]).content === unsupportedBody &&
      h.parseBody(rebuildPage.calls[1]).allow_regenerate === true &&
      h.parseBody(rebuildPage.calls[1]).overwrite === undefined &&
      rebuildPage.saveStatus.textContent === "Saved with a warning" &&
      rebuiltNotice.title === "Saved with a warning" &&
      rebuiltNotice.text.indexOf("Fidelity: regenerated") !== -1 &&
      rebuiltNotice.title !== "Saved",
    "explicit rebuild preserves the body and reports regenerated, not clean Saved"
  );

  // --- 3. Restored draft choice wraps and stays reachable at 360px --------
  const restorePage = h.makeDocsPage({
    responses: [{ status: 200, body: h.inPlaceResponse(1, 2) }],
  });
  await restorePage.sandbox.GBOfflineDraft.save("docs:doc-1", "<p>refused draft body</p>");
  restorePage.sandbox.checkDocDraftOnLoad();
  const restoreBanner = h.findNode(restorePage.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  const restoreButtons = h.buttonsOf(restoreBanner);
  const restoreButton = restoreButtons[0];
  const bannerStyle = restoreBanner ? restoreBanner.style.cssText || "" : "";
  const restoreStyle = restoreButton ? restoreButton.style.cssText || "" : "";
  check(
    !!restoreBanner && restoreBanner.style.display === "flex" &&
      bannerStyle.indexOf("max-width:calc(100vw - 24px)") !== -1 &&
      bannerStyle.indexOf("flex-wrap:wrap") !== -1 &&
      bannerStyle.indexOf("white-space:normal") !== -1 &&
      restoreButtons.length === 1 &&
      restoreButton.textContent === "Restore" &&
      isReachableButton(restoreButton) &&
      restoreStyle.indexOf("max-width:100%") !== -1 &&
      restoreStyle.indexOf("white-space:normal") !== -1,
    "the restored-draft choice wraps and stays a reachable native button at 360px"
  );
  if (restoreButton) restoreButton.click();
  await restorePage.sandbox.flushDocSave("doc-1");
  check(
    restorePage.calls.length === 1 &&
      h.parseBody(restorePage.calls[0]).content === "<p>refused draft body</p>" &&
      restorePage.saveStatus.textContent === "All changes saved",
    "Restore puts the refused draft back and saves it through the normal queue"
  );

  if (failures.length) {
    console.error("#4685 D07 recovery checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4685 D07 recovery checks passed: " + passed);
})().catch(function (error) {
  console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
