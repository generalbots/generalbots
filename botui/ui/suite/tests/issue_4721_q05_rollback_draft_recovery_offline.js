#!/usr/bin/env node
"use strict";

/*
 * #4721 (Q05) — real-HTTP rollback refusal + old-client browser-local draft
 * recovery exercise.
 *
 * Runs against the scheduled CI process harness (`q05_rollback_stage`), which
 * boots only the real `botdocs` router over loopback with on-disk Drive state
 * and PostgreSQL lookups. This test is NOT a deployed staging or browser UAT:
 *
 * 1. The new-client story-patch route is called over HTTP while
 *    GB_OFFICE_RELEASE_ROLLBACK=1; it must answer 409
 *    office_release_rollback_active and never fall back silently.
 * 2. The original DOCX export still succeeds with fidelity=preserved before
 *    any old-client write, and the stored package bytes stay unchanged.
 * 3. The rejected edit is kept in the shipped browser-local `GBOfflineDraft`
 *    store (and the shared refusal notice does not claim "Saved").
 * 4. A fresh old-client Docs page restores that local draft and saves it
 *    through the legacy `/api/docs/save` route; the draft clears, the edited
 *    HTML body is loaded again, and the stored DOCX package stays byte-identical
 *    because the old-client edit is honestly labelled model_only (no rebuild).
 *
 * Environment:
 *   Q05_HARNESS_URL     e.g. http://127.0.0.1:18085
 *   Q05_OWNER           test identity injected by the harness
 *   Q05_DOC_ID          document id created by the harness import phase
 *   Q05_PACKAGE_FILE    optional: on-disk package path for byte-identity check
 *   Q05_PACKAGE_SHA256  optional: expected package sha256
 *   Q05_RESULT_DIR      optional: directory for node-result.json evidence
 *
 * Run via CI; standalone requires a running harness:
 *   node botui/ui/suite/tests/issue_4721_q05_rollback_draft_recovery_offline.js
 */

const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf } = require("./issue_4685_save_dom_harness");

const BASE = process.env.Q05_HARNESS_URL || "";
const OWNER = process.env.Q05_OWNER || "";
const DOC_ID = process.env.Q05_DOC_ID || "";
const PACKAGE_FILE = process.env.Q05_PACKAGE_FILE || "";
const PACKAGE_SHA256 = process.env.Q05_PACKAGE_SHA256 || "";
const RESULT_DIR = process.env.Q05_RESULT_DIR || "";

if (!BASE || !OWNER || !DOC_ID) {
  console.error("set Q05_HARNESS_URL, Q05_OWNER and Q05_DOC_ID to run the rollback exercise");
  process.exit(2);
}

const SUITE = path.resolve(__dirname, "..");
const FILES = {
  draft: path.join(SUITE, "js", "offline-draft.js"),
  outcome: path.join(SUITE, "js", "office-save-outcome.js"),
  notice: path.join(SUITE, "js", "office-save-notice.js"),
  save: path.join(SUITE, "docs", "modules", "02_save.js"),
  conflict: path.join(SUITE, "docs", "modules", "02a_save_conflict.js"),
};

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(abs) {
  return fs.readFileSync(abs, "utf8");
}

function makeStorage() {
  const data = Object.create(null);
  return {
    get length() { return Object.keys(data).length; },
    key: function (index) { return Object.keys(data)[index] || null; },
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}

function findNode(root, predicate) {
  if (!root) return null;
  if (predicate(root)) return root;
  const children = root.children || [];
  for (let i = 0; i < children.length; i += 1) {
    const found = findNode(children[i], predicate);
    if (found) return found;
  }
  return null;
}

function sha256File(file) {
  if (!file) return "";
  return crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function realFetch(url, options) {
  const opts = Object.assign({}, options || {});
  const headers = new Headers(opts.headers || {});
  headers.set("x-q05-owner", OWNER);
  opts.headers = headers;
  const target = /^https?:\/\//.test(url) ? url : BASE + url;
  return fetch(target, opts);
}

function parseBody(call) {
  try {
    return JSON.parse(call.options && call.options.body ? call.options.body : "{}");
  } catch (_) {
    return {};
  }
}

function makePage(storage, initialBody, fetchImpl, calls) {
  const saveStatus = new Element("span");
  saveStatus.id = "saveStatus";
  const saveHost = new Element("div");
  saveHost.id = "officeSaveStatus";
  saveHost.hidden = true;
  const docTitle = new Element("input");
  docTitle.id = "docTitle";
  docTitle.value = "Report";
  const article = new Element("article");
  article.id = "doc-content";
  article.dataset = { docId: DOC_ID, title: "Report" };
  article.innerHTML = initialBody;
  article.setAttribute("contenteditable", "true");
  const head = new Element("head");
  const body = new Element("body");
  body.appendChild(saveHost);
  const document = {
    head: head,
    body: body,
    hidden: false,
    activeElement: null,
    getElementById: function (id) {
      if (id === "saveStatus") return saveStatus;
      if (id === "docTitle") return docTitle;
      if (id === "officeSaveStatus") return saveHost;
      return null;
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return new Element(tag); },
    addEventListener: function () {},
    removeEventListener: function () {},
  };
  const sandbox = {
    console: console,
    Promise: Promise,
    Date: Date,
    Math: Math,
    JSON: JSON,
    Map: Map,
    Blob: Blob,
    Headers: Headers,
    document: document,
    localStorage: storage,
    navigator: { onLine: true },
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    addEventListener: function () {},
    removeEventListener: function () {},
    SAVE_ERR_COLOR: "#b91c1c",
    SAVE_OK_COLOR: "#15803d",
    SAVE_DEBOUNCE_MS: 1500,
    docsT: function (key, fallback, params) {
      let text = fallback || key;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
    gbT: function (key, fallback, params) {
      let text = fallback || key;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    },
    docsSanitizeDocHtml: function (html) { return String(html == null ? "" : html); },
    getActiveArticle: function () { return article; },
    docsEnsureArticleDocId: function (target) {
      return target && target.dataset ? target.dataset.docId || "" : "";
    },
    docsIsReadOnly: function () { return false; },
    docsServerTitle: function () { return undefined; },
    docsApplyDocumentTitle: function () {},
    updatePageCount: function () {},
    fetch: function (url, options) {
      const call = { url: url, options: options || {} };
      calls.push(call);
      return fetchImpl(call);
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  [FILES.draft, FILES.outcome, FILES.notice, FILES.conflict, FILES.save].forEach(function (file) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  });
  return {
    sandbox: sandbox,
    document: document,
    article: article,
    saveStatus: saveStatus,
    saveHost: saveHost,
  };
}

(async function run() {
  const packageHashBefore = PACKAGE_FILE ? sha256File(PACKAGE_FILE) : "";
  if (PACKAGE_SHA256) {
    check(packageHashBefore === PACKAGE_SHA256, "stored DOCX package starts at the pre-rollback hash");
  }

  const loadBeforeResp = await realFetch("/api/docs/load?id=" + encodeURIComponent(DOC_ID));
  check(loadBeforeResp.status === 200, "old-client /api/docs/load works under rollback");
  const serverDoc = await loadBeforeResp.json();
  const initialBody = serverDoc.content || "";
  check(
    typeof initialBody === "string" && initialBody.indexOf("Enabled writer baseline") !== -1,
    "stored document carries the enabled-writer baseline before rollback"
  );

  const refusedText = "Rollback refused edit kept in browser draft";
  const refusedBody = initialBody + "<p>" + refusedText + "</p>";
  const storyRequest = {
    id: DOC_ID,
    part: "word/document.xml",
    para_id: "BODY_B",
    text: refusedText,
  };
  const refusalResp = await realFetch("/api/docs/docx/story-patch", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(storyRequest),
  });
  check(refusalResp.status === 409, "rollback story-patch answers HTTP 409");
  const refusalBody = await refusalResp.json();
  check(
    refusalBody.code === "office_release_rollback_active",
    "rollback refusal carries code office_release_rollback_active"
  );
  check(
    refusalBody.fallback_allowed === false,
    "rollback refusal has no silent fallback"
  );
  check(
    refusalBody.legacy_route_available === true &&
      refusalBody.legacy_route === "/api/docs/save",
    "rollback refusal advertises the legacy /api/docs/save route"
  );
  check(
    typeof refusalBody.error === "string" &&
      refusalBody.error.toLowerCase().indexOf("rollback") !== -1,
    "rollback refusal explains that the new Rust writer is stopped"
  );
  if (PACKAGE_FILE) {
    check(
      sha256File(PACKAGE_FILE) === packageHashBefore,
      "refused story patch leaves the stored DOCX package byte-identical"
    );
  }

  // Original download still works from the preserved package before any
  // old-client write. Classification stamping may alter the download copy, so
  // the fidelity header plus ZIP magic are the contract here; the stored
  // package hash above is the byte-identity proof.
  const exportBeforeResp = await realFetch("/api/docs/export/docx?id=" + encodeURIComponent(DOC_ID));
  check(exportBeforeResp.status === 200, "original DOCX export still works under rollback");
  check(
    (exportBeforeResp.headers.get("content-type") || "").indexOf(
      "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    ) === 0,
    "original DOCX export returns the Word content type"
  );
  check(
    exportBeforeResp.headers.get("x-gb-docx-fidelity") === "preserved",
    "original DOCX export reports preserved fidelity before old-client edits"
  );
  const exportedBefore = Buffer.from(await exportBeforeResp.arrayBuffer());
  check(
    exportedBefore.length > 4 &&
      exportedBefore[0] === 0x50 && exportedBefore[1] === 0x4b,
    "original DOCX export returns a ZIP package"
  );
  if (PACKAGE_FILE) {
    check(
      sha256File(PACKAGE_FILE) === packageHashBefore,
      "export leaves the stored DOCX package untouched"
    );
  }

  // The refused new-client edit is kept in the same browser-local draft store
  // used by Docs; the shared notice must not claim success.
  const storage = makeStorage();
  storage.setItem("gb-local-identity", OWNER + "/q05-workspace");
  const page1 = makePage(
    storage,
    initialBody,
    function (call) { return realFetch(call.url, call.options); },
    []
  );
  const draftKey = "docs:" + DOC_ID;
  const storedDraft = page1.sandbox.GBOfflineDraft.save(draftKey, refusedBody, {
    title: serverDoc.title || "Report",
  });
  check(storedDraft === true, "refused edit is stored in GBOfflineDraft");
  const rawDraft = storage.getItem("gb-offline-draft:" + draftKey);
  check(
    !!rawDraft && rawDraft.indexOf(refusedText) !== -1,
    "browser-local draft uses the gb-offline-draft:docs:<id> key"
  );
  page1.sandbox.GBOfficeSaveNotice.show(
    Object.assign({}, refusalBody, { success: false }),
    { app: "docs" }
  );
  const refusalNoticeText = textOf(page1.saveHost);
  check(
    !page1.saveHost.hidden &&
      refusalNoticeText.indexOf("rollback") !== -1 &&
      refusalNoticeText.toLowerCase().indexOf("all changes saved") === -1,
    "shared save notice surfaces the rollback refusal without claiming success"
  );

  // Reopen a fresh old-client Docs page with the same localStorage. It offers
  // Restore, sends the recovered body to the real legacy /api/docs/save route,
  // and clears the local draft only after the save succeeds.
  const page2Calls = [];
  const page2 = makePage(
    storage,
    initialBody,
    function (call) { return realFetch(call.url, call.options); },
    page2Calls
  );
  page2.sandbox.checkDocDraftOnLoad();
  const restoreBanner = findNode(page2.document.body, function (node) {
    return node.id === "gb-offline-banner";
  });
  const restoreButtons = buttonsOf(restoreBanner);
  check(
    !!restoreBanner &&
      restoreBanner.style.display === "flex" &&
      restoreButtons.length === 1 &&
      restoreButtons[0].textContent === "Restore",
    "reopening the old client offers Restore for the rollback-refused draft"
  );
  if (restoreButtons.length) restoreButtons[0].click();
  await page2.sandbox.flushDocSave(DOC_ID);
  await page2.sandbox.flushDocSave(DOC_ID);

  const saveCalls = page2Calls.filter(function (call) {
    return /\/api\/docs\/(save|autosave)(\?|$)/.test(call.url);
  });
  const savedPayload = saveCalls.length ? parseBody(saveCalls[saveCalls.length - 1]) : {};
  check(saveCalls.length >= 1, "restored draft is sent through the legacy Docs save route");
  check(
    savedPayload.id === DOC_ID &&
      savedPayload.content === refusedBody &&
      savedPayload.allow_regenerate === undefined,
    "old-client save carries the restored body without automatic rebuild opt-in"
  );
  check(
    page2.saveStatus.textContent === "Saved with a warning",
    "old-client save is labelled as a degraded model_only save, not clean Saved"
  );
  check(
    page2.article.innerHTML === refusedBody &&
      page2.article.getAttribute("contenteditable") === "true" &&
      !page2.sandbox.docsIsReadOnly(),
    "restored draft remains editable in the old client"
  );
  check(
    page2.sandbox.GBOfflineDraft.load(draftKey) === null &&
      storage.getItem("gb-offline-draft:" + draftKey) === null,
    "browser-local draft is cleared only after the legacy save succeeds"
  );

  const loadAfterResp = await realFetch("/api/docs/load?id=" + encodeURIComponent(DOC_ID));
  check(loadAfterResp.status === 200, "old-client load after restore answers 200");
  const serverDocAfter = await loadAfterResp.json();
  check(
    serverDocAfter.content === refusedBody,
    "stored HTML body holds the restored old-client draft"
  );
  check(
    Number(serverDocAfter.version) > Number(serverDoc.version),
    "old-client save advances the stored document revision"
  );

  if (PACKAGE_FILE) {
    check(
      sha256File(PACKAGE_FILE) === packageHashBefore,
      "old-client model_only save leaves the stored DOCX package byte-identical"
    );
  }

  if (RESULT_DIR) {
    fs.mkdirSync(RESULT_DIR, { recursive: true });
    fs.writeFileSync(
      path.join(RESULT_DIR, "node-result.json"),
      JSON.stringify(
        {
          status: failures.length ? "FAIL" : "PASS",
          doc_id: DOC_ID,
          refusal_status: refusalResp.status,
          refusal_code: refusalBody.code,
          refusal_fallback_allowed: refusalBody.fallback_allowed,
          refusal_legacy_route: refusalBody.legacy_route,
          restored_body: refusedBody,
          package_sha256_before: packageHashBefore,
          package_sha256_after: PACKAGE_FILE ? sha256File(PACKAGE_FILE) : "",
          passed: passed,
          failures: failures,
        },
        null,
        2
      ) + "\n"
    );
  }

  if (failures.length) {
    console.error(
      "#4721 Q05 rollback draft recovery failed: " + failures.length +
        " (passed " + passed + ")"
    );
    process.exit(1);
  }
  console.log("#4721 Q05 rollback draft recovery passed: " + passed);
})().catch(function (error) {
  console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
