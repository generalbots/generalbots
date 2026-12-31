"use strict";

function sanitizeDocsDraftHtml(html) {
  if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
  return String(html === null || html === undefined ? "" : html)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function setSaveStatus(text, isError) {
  var el = document.getElementById("saveStatus");
  if (el) {
    el.textContent = text;
    el.style.color = isError ? SAVE_ERR_COLOR : SAVE_OK_COLOR;
    // #4127 — only a conflict warning wraps; every other status keeps the
    // compact single-line receipt of the status bar.
    el.removeAttribute("data-conflict");
    el.removeAttribute("data-failure");
  }
}

// #3732 — the failure module owns the retry/copy actions. A cached page or a
// Node harness that loaded only this file keeps the explicit error line instead
// of promising recovery it cannot offer.
function docsSaveFailureStatus(text, options) {
  if (typeof setSaveFailureStatus === "function") {
    setSaveFailureStatus(text, options);
    return;
  }
  setSaveStatus(text, true);
}

// #4127 — the green "Saved / written in place" receipt describes one write.
// It is not a history: once the document changes, or a write is refused
// because another editor moved first, that receipt is no longer the current
// result and must be removed instead of stacked above the conflict warning.
function docsSaveReceiptHost() {
  // #4137 — Docs, Sheet and Slides share one desktop document, so the receipt
  // must be resolved inside the Docs window instead of the first office window
  // in document order.
  if (window.GBOfficeSaveNotice && typeof window.GBOfficeSaveNotice.findHost === "function") {
    return window.GBOfficeSaveNotice.findHost({ app: "docs" });
  }
  var id = window.GBOfficeSaveNotice && window.GBOfficeSaveNotice.HOST_ID;
  return document.getElementById(id || "officeSaveStatus");
}

function docsClearSaveReceipt() {
  var host = docsSaveReceiptHost();
  if (!host) return;
  while (host.firstChild) host.removeChild(host.firstChild);
  // Drop the dedupe signature too, so the next outcome renders in full.
  host.removeAttribute("data-gb-office-signature");
  host.hidden = true;
}

// #4127 — a conflict replaces the success receipt and is rendered as a
// warning that wraps to the full width of the status bar (no ellipsis), so the
// explanation is readable at 1366x768 and 1024x768.
// #4685 — a conflict never offers a blind Retry; a safe Save a copy action is
// appended when the caller can preserve the unsaved body.
function setSaveConflictStatus(text, options) {
  var el = document.getElementById("saveStatus");
  if (!el) return;
  var o = options || {};
  el.textContent = text;
  el.style.color = SAVE_ERR_COLOR;
  el.setAttribute("data-conflict", "1");
  el.removeAttribute("data-failure");
  docsClearSaveReceipt();
  if (typeof o.copy === "function" && typeof docsSaveFailureAction === "function") {
    el.setAttribute("data-failure", "1");
    docsSaveFailureAction(el, docsT("docs-save-copy", "Save a copy"), o.copy);
  }
}

// Keep the queue across desktop window remounts. A delayed response from an
// earlier revision must never clear a newer draft or change another tab's status.
var docsWrites = window.docsWrites || (window.docsWrites = new Map());
function flushDocSave(id) {
  var entry = docsWrites.get(id);
  if (!entry) return Promise.resolve();
  clearTimeout(entry.timer);
  entry.timer = null;
  if (entry.running) return entry.running.then(function () { return flushDocSave(id); });
  var write = entry.next;
  if (!write) return Promise.resolve();
  entry.next = null;
  entry.running = Promise.resolve().then(write).finally(function () {
    entry.running = null;
    if (!entry.next && !entry.failed && !entry.sourceUnchanged) docsWrites.delete(id);
  });
  return entry.running;
}
function flushAllDocSaves() {
  docsWrites.forEach(function (_, id) { flushDocSave(id); });
}
if (!window.docsFlushBound && window.addEventListener) {
  window.docsFlushBound = true;
  window.addEventListener("pagehide", flushAllDocSaves);
  document.addEventListener("visibilitychange", function () {
    if (document.hidden) flushAllDocSaves();
  });
}
function docsWriteRequest(url, options) {
  var session = window.GBSession;
  return session && session.fetch ? session.fetch(url, options) : fetch(url, options);
}
function docDraftKey(id) { return "docs:" + (id || "unknown"); }
// #3769 — a recovery prompt belongs to exactly one stored draft. The initial
// mount, a deep link and the htmx swap that follows them may all report the
// same document, so the check is idempotent per draft record and a prompt the
// user already acted on never comes back for that record.
var docsDraftPrompts = window.docsDraftPrompts || (window.docsDraftPrompts = new Map());
var docsDraftRestoring = window.docsDraftRestoring || (window.docsDraftRestoring = new Map());
var docsDraftBannerOwned = false;
var docsDraftBannerDoc = "";

function docsDraftRecordSignature(docId, state, draft) {
  var stamp = draft && draft.t !== undefined ? String(draft.t) : "";
  return String(docId) + "|" + String(state) + "|" + stamp;
}

// Only hide the banner when this module raised it: the offline store is shared
// with other apps and their message must not be dismissed by a Docs save.
function docsHideDraftBanner() {
  if (!docsDraftBannerOwned || !window.GBOfflineDraft) return;
  docsDraftBannerOwned = false;
  docsDraftBannerDoc = "";
  if (typeof window.GBOfflineDraft.hideBanner === "function") {
    window.GBOfflineDraft.hideBanner();
  }
}

function docsShowDraftBanner(text, opts, docId) {
  if (!window.GBOfflineDraft) return;
  docsDraftBannerOwned = true;
  docsDraftBannerDoc = String(docId || "");
  window.GBOfflineDraft.showBanner(text, opts);
}
function resolveDocsSaveId(id) {
  var docId = id;
  if (!docId || docId === "current") {
    var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
    if (article && typeof docsEnsureArticleDocId === "function") {
      docId = docsEnsureArticleDocId(article);
    } else if (article && article.dataset) {
      docId = article.dataset.docId || "";
    }
  }
  if (!docId || docId === "current") return "";
  return String(docId);
}
function docsServerTitle(docId) {
  var view = document.getElementById("doc-view");
  if (!view || !view.dataset) return undefined;
  if (view.dataset.id && String(view.dataset.id) !== String(docId)) return undefined;
  return typeof view.dataset.title === "string" ? view.dataset.title : undefined;
}

// #3725 — the keystroke path must not stringify the whole article. Callers that
// already hold a body pass a string; the editor passes a provider that is read
// once at flush time, after the 1.5 s debounce (or on blur/close).
function docsArticleContent(article, docId) {
  return function () {
    if (!article) return null;
    if (article.isConnected === false) return null;
    var current = article.dataset ? article.dataset.docId : null;
    if (docId && current && String(current) !== String(docId)) return null;
    var html = article.innerHTML;
    // #4833 — a virtualized article's model already carries the page-setup
    // marker as a top-level block when the stored body has one. Prepending a
    // second marker made the captured body differ from `article.innerHTML`,
    // so the first (and every typed) save fell back to the whole document.
    if (article.__docsVirtualCtrl) return html;
    // #3897 — the page setup lives in the saved body, not only in the live
    // article, so a reload restores the paper instead of the defaults.
    return typeof window.docsPageLayoutContent === "function"
      ? window.docsPageLayoutContent(article, html)
      : html;
  };
}

function docsResolveContent(value) {
  if (typeof value !== "function") return value;
  try { return value(); } catch (error) { return null; }
}

// #3014 — a 409 recovery retries with the merged body, but the editor DOM
// still holds the pre-merge local draft. Fold the merged body back into the
// editor (only when no newer keystroke changed it) so the visible document
// converges without waiting for reload and a conflict wrapper stays explicit.
function docsSyncEditorAfterMerge(docId, localBody, mergedBody) {
  var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (!article || !article.dataset || String(article.dataset.docId || "") !== String(docId)) return false;
  if (typeof localBody !== "string" || typeof mergedBody !== "string") return false;
  var merge = window.DocsConflictMerge;
  function stripSetup(html) {
    if (merge && typeof merge.takePageSetup === "function") return merge.takePageSetup(html).body;
    return String(html == null ? "" : html).replace(
      /<div[^>]*\bdocs-page-setup\b[^>]*>\s*<\/div>/gi, ""
    );
  }
  var currentBody = stripSetup(String(article.innerHTML == null ? "" : article.innerHTML));
  if (currentBody !== stripSetup(localBody)) return false;
  var nextBody = stripSetup(mergedBody);
  if (nextBody === currentBody) return false;
  var resync = window.DocsCollabResync;
  if (resync && typeof resync.applyBody === "function") return resync.applyBody(article, nextBody);
  article.innerHTML = nextBody;
  return true;
}

// The conflict sender is a separate module so this queue stays focused. A
// cached page or a Node harness that only loads this file keeps the historical
// single-request behaviour instead of crashing on a missing global.
function docsLegacySave(docId, entry, localBody, url) {
  var payloadBody = { id: docId, content: localBody, title: entry.title };
  if (entry && entry.allowRegenerate === true) payloadBody.allow_regenerate = true;
  var payload = JSON.stringify(payloadBody);
  return docsWriteRequest(url, {
    method: "POST",
    keepalive: document.hidden && new Blob([payload]).size < 60000,
    headers: { "Content-Type": "application/json" },
    body: payload
  }).then(function (response) {
    if (response.status === 401 || response.status === 403) {
      return Promise.resolve()
        .then(function () { return typeof response.json === "function" ? response.json() : null; })
        .catch(function () { return null; })
        .then(function (refusal) {
          var code = refusal && refusal.code ? String(refusal.code) : "";
          var message = String((refusal && (refusal.error || refusal.message)) || "");
          var permissionCode = code === "docs_acl_denied" || code === "doc_save_read_only" ||
            /permission|access denied|read.?only/i.test(code + " " + message);
          if (response.status === 401 || permissionCode) {
            var denial = new Error("denied");
            denial.denied = true;
            denial.status = response.status;
            denial.body = localBody;
            throw denial;
          }
          var failure = new Error("http " + response.status);
          failure.status = response.status;
          failure.code = code;
          failure.body = localBody;
          throw failure;
        });
    }
    if (!response.ok) throw new Error("http " + response.status);
    return response.json();
  }).then(function (saved) {
    return { saved: saved, body: localBody, prepared: { expectedVersion: entry.baseVersion } };
  });
}

// #4210 — a table style/structure refusal may offer the explicit
// allow_regenerate opt-in as a clearly described rebuilt copy. The opened
// Drive file is never replaced unless the user chooses this action.
function docsSaveRebuildAction(saved, docId, body, entry) {
  if (!saved || saved.fidelity !== "model_only") return null;
  // Both refusal shapes leave the opened package untouched and retain the
  // editable model: a fidelity refusal from document save-back and a stored
  // package patch refusal (table style/structure edits, cold source, etc.).
  var reason = saved.fidelity_reason;
  if (reason !== "doc_save_fidelity_refused" && reason !== "docx_patch_refused") return null;
  if (!saved.untouched_source || !entry) return null;
  return {
    key: "office-save-rebuild-copy-action",
    fallback: "Save a rebuilt copy",
    detailKey: "office-save-rebuild-copy-detail",
    detail: "The opened Drive file will be rebuilt from the editor text; unsupported table formatting will not be preserved.",
    onClick: function () {
      if (!entry || typeof scheduleSave !== "function") return;
      entry.allowRegenerate = true;
      scheduleSave(docId, body, entry.title);
    }
  };
}

function scheduleSaveArticle(article, title) {
  if (!article) return;
  var id = article.dataset ? article.dataset.docId : null;
  // Resolve "current"/empty before binding the provider, so the flush compares
  // against the real document id (resolveDocsSaveId may mint it here).
  if (typeof resolveDocsSaveId === "function") id = resolveDocsSaveId(id);
  scheduleSave(id, docsArticleContent(article, id), title);
}

// A document switch replaces the article before the provider is read. Capture
// the pending body while the old DOM is still connected so the debounced write
// keeps the old document's edits.
function capturePendingSaves() {
  docsWrites.forEach(function (entry) {
    if (!entry || !entry.next || typeof entry.content !== "function") return;
    var captured = docsResolveContent(entry.content);
    if (captured !== null && captured !== undefined) entry.content = captured;
  });
}

function scheduleSave(id, content) {
  // The static/perf contract keeps this two-argument declaration; the rename
  // path passes the pending title as the third argument.
  var title = arguments.length > 2 ? arguments[2] : undefined;
  if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return;
  var docId = resolveDocsSaveId(id);
  if (!docId) {
    setSaveStatus("Save failed: missing document id", true);
    return;
  }
  var entry = docsWrites.get(docId) || {};
  docsWrites.set(docId, entry);
  if (title !== undefined) {
    if (entry.title === undefined) {
      var baseTitle = docsServerTitle(docId);
      if (baseTitle !== undefined) entry.baseTitle = baseTitle;
    }
    entry.title = title;
  }
  entry.failed = false;
  entry.content = content;
  clearTimeout(entry.timer);
  function active() {
    var article = typeof getActiveArticle === "function" && getActiveArticle();
    return !entry.next && (!article || article.dataset.docId === docId);
  }
  setSaveStatus("Saving...", false);
  // #4127 — a new edit invalidates the receipt of the previous write; the
  // status bar shows the state of this write only.
  docsClearSaveReceipt();
  entry.next = function () {
    var localBody = docsResolveContent(entry.content);
    // A provider whose article left the DOM has nothing current to send; never
    // fall back to a stale synchronous capture from the typing path.
    if (localBody === null || localBody === undefined) return Promise.resolve();
    var body = localBody;
    if (typeof docsSeedConflictEntry === "function") docsSeedConflictEntry(entry, docId);
    var guard = typeof docsConflictGuard === "function" ? docsConflictGuard() : null;
    var sendSave = typeof docsSendSave === "function" ? docsSendSave : docsLegacySave;
    return sendSave(
      docId,
      entry,
      localBody,
      entry.title === undefined ? "/api/docs/autosave" : "/api/docs/save"
    )
      .then(function (result) {
        var saved = result.saved;
        body = result.body;
        if (!saved || saved.success !== true || saved.id !== docId) throw new Error("Save refused");
        if (entry.allowRegenerate) entry.allowRegenerate = false;
        entry.failed = false;
        // #3710 — a conditional write refuses a stale base with a 409, which
        // docsSendSave merges and retries. A server that predates the
        // precondition still answers 200: the reply's previous_version is then
        // the only proof the edit landed on our base, so a mismatch is
        // reported, never painted green.
        var observed = guard
          ? guard.observe(docId, result.prepared.expectedVersion, saved)
          : { mismatch: false };
        if (guard) guard.accept(docId, entry, saved, body);
        else if (saved.new_version != null && isFinite(Number(saved.new_version))) {
          entry.baseVersion = Number(saved.new_version);
        }
        if (result.prepared && result.prepared.merged && !entry.next) {
          docsSyncEditorAfterMerge(docId, localBody, body);
        }
        var savedArticle = typeof getActiveArticle === "function" ? getActiveArticle() : null;
        if (savedArticle && savedArticle.dataset &&
            String(savedArticle.dataset.docId) === String(docId)) {
          if (guard && guard.state(docId).baseVersion !== null) {
            savedArticle.dataset.serverVersion = String(guard.state(docId).baseVersion);
          } else if (entry.baseVersion != null) {
            savedArticle.dataset.serverVersion = String(entry.baseVersion);
          }
          savedArticle.dataset.serverBase = "1";
        }
        if (entry.title !== undefined) {
          // #4122 — a confirmed rename updates every title surface together.
          if (typeof docsApplyDocumentTitle === "function") {
            if (active()) docsApplyDocumentTitle(entry.title, docId);
          } else {
            var savedView = document.getElementById("doc-view");
            if (savedView && savedView.dataset && active()) savedView.dataset.title = entry.title;
          }
        }
        if (observed.mismatch) {
          // Keep the local body until the user reviews the other revision; the
          // server copy already changed, so this draft is the recovery path.
          var conflictKept = false;
          if (window.GBOfflineDraft) {
            var conflictMeta = {};
            if (entry.title !== undefined) conflictMeta.title = entry.title;
            if (entry.baseTitle !== undefined) conflictMeta.baseTitle = entry.baseTitle;
            try {
              conflictKept = window.GBOfflineDraft.save(docDraftKey(docId), body, conflictMeta) === true;
            } catch (draftError) {
              console.debug("[gb-docs] Conflict draft write failed:", draftError);
              conflictKept = false;
            }
          }
          if (!conflictKept) {
            // #3769 — storage (quota) refused the recovery copy: neither the
            // draft nor its pending rename may be promised, and the loss stays
            // queued so closing or retrying never looks like a clean save.
            entry.failed = true;
            if (active()) {
              docsSaveFailureStatus(
                docsT("docs-save-draft-lost",
                  "Save failed — changes were not saved and no local copy could be kept"),
                {
                  retry: function () { scheduleSave(docId, body, entry.title); },
                  copy: function () { docsSaveRecoverableCopy(body, entry.title); }
                }
              );
            }
            return;
          }
          entry.sourceUnchanged = true;
          if (active()) {
            setSaveConflictStatus(
              docsT("docs-save-version-warning",
                "Another editor saved first — your draft is still kept")
            );
          }
          return;
        }
        var hasQueued = !!entry.next;
        if (!hasQueued) {
          if (window.GBOfflineDraft) window.GBOfflineDraft.clear(docDraftKey(docId));
          // #3769 — the draft is gone, so the sticky recovery prompt must go too;
          // a later document load for the same id should start from a clean state.
          docsHideDraftBanner();
          docsDraftPrompts.delete(docId);
        }
        // #3270 — the response names the file that was written and its
        // fidelity; a degraded save must never look like a green check.
        var degraded = saved.fidelity === "model_only" || saved.fidelity === "not_written";
        entry.sourceUnchanged = degraded;
        if (active() && window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show(saved, { app: "docs", dedupe: true });
          var rebuildAction = docsSaveRebuildAction(saved, docId, body, entry);
          if (rebuildAction && window.GBDocsRebuildOffer &&
              typeof window.GBDocsRebuildOffer.render === "function") {
            window.GBDocsRebuildOffer.render(saved, rebuildAction);
          }
        }
        if (window.GBOfficeOutcome) {
          degraded = degraded || window.GBOfficeOutcome.isDegraded(window.GBOfficeOutcome.normalize(saved));
        }
        // #4127 — the write just landed on the current revision, so any
        // earlier conflict is resolved: its later save is the current result.
        if (guard && typeof guard.settle === "function") guard.settle(docId);
        var mergeStatus = guard ? guard.status(docId) : "";
        var pendingConflict = !!(guard && typeof guard.pending === "function" &&
          guard.pending(docId).length);
        if (active()) {
          // A structural operation belongs to one source revision. Retire
          // only the marker acknowledged by this in-place save.
          if (!degraded && !pendingConflict && saved.fidelity === "in_place" &&
              savedArticle && savedArticle.dataset.docId === String(docId) &&
              typeof body === "string" && body.includes(" data-gb-edit=")) {
            const marker = savedArticle.querySelector("[data-gb-edit]");
            if (marker && body.includes('data-gb-edit="' + marker.dataset.gbEdit + '"')) {
              delete marker.dataset.gbEdit;
              savedArticle.querySelectorAll("[data-gb-body]").forEach(node => delete node.dataset.gbBody);
              delete savedArticle.dataset.bodyPreview;
            }
          }
          // #4685 — a merged save whose overlapping blocks still need review
          // is not a clean success; clear the receipt instead of painting Saved.
          if (pendingConflict) {
            setSaveConflictStatus(
              mergeStatus || docsT("docs-save-conflict",
                "Conflict — both versions kept; review the document")
            );
          } else {
            setSaveStatus(
              mergeStatus
                ? mergeStatus
                : (degraded
                  ? docsT("office-save-title-degraded", "Saved with a warning")
                  : docsT("docs-all-changes-saved", "All changes saved")),
              !!mergeStatus || degraded
            );
          }
        }
        if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("docs", "save");
        if (window.GBCollabActivity) {
          window.GBCollabActivity.record({
            resourceType: "docs",
            resourceId: String(docId),
            action: "edit",
            payload: {}
          }).catch(function (err) {
            console.debug("[gb-docs] Activity record failed:", err);
          });
        }
        if (window.GBCollabVersions) {
          window.GBCollabVersions.snapshot({
            resourceType: "docs",
            resourceId: String(docId),
            content: body
          }).catch(function (err) {
            console.debug("[gb-docs] Collab snapshot failed:", err);
          });
        }
        if (active() && typeof window.docsRefreshSidebar === "function") {
          window.docsRefreshSidebar();
        }
      })
      .catch(function (err) {
        if (entry.allowRegenerate) entry.allowRegenerate = false;
        if (entry.next) return;
        entry.failed = true;
        var failedBody = err && err.body !== undefined ? err.body : body;
        // #4282 — pin the exact failed body for Retry instead of re-reading a
        // mutable provider or a later editor/DOM state.
        entry.failedBody = failedBody;
        if (err && err.denied) {
          // #3732 — a denial is still a lost write. Say so and hand the editor
          // a copy it can keep, instead of only naming the permission error.
          if (active()) {
            docsSaveFailureStatus(
              docsT("docs-save-denied-not-saved",
                "You do not have permission to edit this document — your changes were not saved. Save a copy to keep them."),
              { copy: function () { docsSaveRecoverableCopy(failedBody, entry.title); } }
            );
          }
          return;
        }
        var kept = false;
        if (window.GBOfflineDraft) {
          var meta = {};
          if (entry.title !== undefined) meta.title = entry.title;
          if (entry.baseTitle !== undefined) meta.baseTitle = entry.baseTitle;
          try {
            kept = window.GBOfflineDraft.save(
              docDraftKey(docId),
              failedBody,
              meta
            ) === true;
          } catch (saveError) {
            console.debug("[gb-docs] Draft write failed:", saveError);
            kept = false;
          }
        }
        if (!active()) return;
        if (kept) {
          var guardNow = typeof docsConflictGuard === "function" ? docsConflictGuard() : null;
          var conflictStatus = err && err.conflict && guardNow ? guardNow.status(docId) : "";
          var draftCopy = function () { docsSaveRecoverableCopy(failedBody, entry.title); };
          if (conflictStatus) {
            setSaveConflictStatus(conflictStatus, { copy: draftCopy });
          } else {
            // #4685 — a kept draft still offers explicit recovery: Save a copy
            // always, and Retry only for a non-conflict failure (never a blind
            // retry against a changed revision).
            var draftRecovery = { copy: draftCopy };
            if (!(err && err.conflict)) {
              draftRecovery.retry = function () {
                scheduleSave(docId, entry.failedBody !== undefined ? entry.failedBody : failedBody, entry.title);
              };
            }
            docsSaveFailureStatus(
              docsT("docs-save-draft-kept", "Save failed — draft kept locally"),
              draftRecovery
            );
          }
          docsShowDraftBanner(
            // #3732 — a server 503 does not prove the browser is offline. Only
            // say "offline" when the browser actually reports it.
            (typeof window.GBOfflineDraft.isOnline === "function" &&
              window.GBOfflineDraft.isOnline() === false)
              ? docsT("docs-offline-draft-saved", "You're offline — changes are saved locally")
              : docsT("docs-local-copy-ready", "Save failed. A local draft is available."),
            null,
            docId
          );
          return;
        }
        docsSaveFailureStatus(
          window.GBOfflineDraft
            ? docsT("docs-save-draft-lost", "Save failed — changes were not saved and no local copy could be kept")
            : docsT("docs-save-failed", "Save failed — your changes were not saved"),
          {
            retry: function () {
              scheduleSave(docId, entry.failedBody !== undefined ? entry.failedBody : failedBody, entry.title);
            },
            copy: function () { docsSaveRecoverableCopy(failedBody, entry.title); }
          }
        );
      });
  };
  entry.timer = setTimeout(function () { flushDocSave(docId); }, SAVE_DEBOUNCE_MS);
}

function docsCloseName(article) {
  var host = article && article.closest ? article.closest("[data-gb-app]") : null;
  var input = host && host.querySelector ? host.querySelector("#docTitle") : document.getElementById("docTitle");
  var name = input && typeof input.value === "string" ? input.value.trim() : "";
  if (!name && article && article.dataset && article.dataset.title) {
    name = String(article.dataset.title).trim();
  }
  return name || docsT("docs-untitled", "Untitled Document");
}

// #3799 — closing is a task, not a generic confirmation. The dialog names the
// document, states whether the file or only a copy was written, and makes the
// destructive verb explicit; Cancel keeps the window open.
function docsConfirmClose(id, article, pending) {
  var name = docsCloseName(article);
  var degraded = !!(pending && pending.sourceUnchanged && !pending.failed);
  var status = degraded
    ? docsT("docs-close-degraded", "The Docs copy was saved, but the original file was not updated. Closing now discards the remaining changes.")
    : docsT("docs-close-unsaved", "Changes were not saved. Closing now discards them.");
  var title = docsT("docs-close-title", "Close document?");
  var confirmLabel = docsT("office-close-discard", "Close without saving");
  var cancelLabel = docsT("office-close-keep", "Keep editing");
  var description = name + " — " + status;
  if (window.GBOfficeTaskDialog && typeof window.GBOfficeTaskDialog.open === "function") {
    return window.GBOfficeTaskDialog.open({
      id: "docs-close-" + (id || "current"),
      title: title,
      description: description,
      confirmLabel: confirmLabel,
      cancelLabel: cancelLabel,
      destructive: true,
      restoreFocus: false
    }).then(function (result) { return !!(result && result.confirmed); });
  }
  // A cached page without the task shell still gets explicit labels.
  if (window.GBModal && typeof window.GBModal.confirm === "function") {
    return window.GBModal.confirm(description, {
      title: title,
      confirmLabel: confirmLabel,
      cancelLabel: cancelLabel,
      destructive: true
    }).then(function (confirmed) { return confirmed === true; });
  }
  return Promise.resolve(false);
}

function bindDocsClose(article) {
  var app = article.closest && article.closest("[data-gb-app]");
  if (!app) return;
  app.gbBeforeClose = async function () {
    var id = article.dataset.docId;
    await flushDocSave(id);
    if (!docsWrites.has(id)) return true;
    var pending = docsWrites.get(id);
    if (!await docsConfirmClose(id, article, pending)) return false;
    docsWrites.delete(id);
    return true;
  };
}

function applyDraftTitle(docId, title) {
  // #4122 — a restored rename lands on the same title surfaces as a save.
  if (typeof docsApplyDocumentTitle === "function") {
    docsApplyDocumentTitle(title, docId);
    return;
  }
  var input = document.getElementById("docTitle");
  if (input) input.value = title;
  var view = document.getElementById("doc-view");
  if (view && view.dataset && (!view.dataset.id || String(view.dataset.id) === String(docId))) {
    view.dataset.title = title;
  }
  var rows = document.querySelectorAll ? document.querySelectorAll("button[data-doc-id]") : [];
  for (var i = 0; i < rows.length; i += 1) {
    var row = rows[i];
    if (row && row.tagName !== "ARTICLE" && row.dataset &&
        String(row.dataset.docId) === String(docId)) {
      row.textContent = title;
    }
  }
}

function restoreDocDraft() {
  var article = getActiveArticle();
  if (!article) return;
  var docId = (typeof docsEnsureArticleDocId === "function")
    ? docsEnsureArticleDocId(article)
    : (article.dataset ? article.dataset.docId : "");
  if (!docId || docId === "current" || !window.GBOfflineDraft) return;
  var draft = window.GBOfflineDraft.load(docDraftKey(docId));
  if (!draft) return;
  if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return;
  // #3769 — a duplicate Restore (double click, or a second prompt for the same
  // record) must not schedule the recovered body twice.
  var signature = docsDraftRecordSignature(docId, "ok", draft);
  if (docsDraftRestoring.get(docId) === signature) return;
  docsDraftRestoring.set(docId, signature);
  // Taking the action settles the prompt: hide it before the save runs so a
  // failed write does not leave a stale Restore button next to its own notice.
  docsHideDraftBanner();
  // #3769 — the draft carries the rename and body together. A legacy body-only
  // draft has no title, so it restores the body without inventing a rename.
  var restoreTitle = typeof draft.title === "string";
  if (restoreTitle && typeof draft.baseTitle === "string" && draft.baseTitle) {
    var serverTitle = docsServerTitle(docId);
    if (serverTitle !== undefined && serverTitle !== draft.baseTitle) restoreTitle = false;
  }
  article.innerHTML = sanitizeDocsDraftHtml(draft.c);
  // Queue the title while the view still shows the title the draft started
  // from, so a later failure keeps the conflict baseline instead of treating
  // the recovered rename as the server title.
  if (restoreTitle) scheduleSave(docId, article.innerHTML, draft.title);
  else scheduleSave(docId, article.innerHTML);
  if (restoreTitle) applyDraftTitle(docId, draft.title);
  if (window.updatePageCount) window.updatePageCount();
  if (window.GBOfflineDraft.isOnline()) flushDocSave(docId);
}

function docDraftUnavailableMessage(state) {
  var fallbacks = {
    expired: "Your local draft expired and was removed.",
    legacy: "A local draft from an older version can't be restored safely.",
    corrupt: "A local draft could not be read and was removed.",
    newer: "A local draft was created by a newer version and can't be restored here."
  };
  if (!fallbacks[state]) return "";
  return docsT("offline-draft-" + state, fallbacks[state]);
}

function checkDocDraftOnLoad() {
  if (!window.GBOfflineDraft) return;
  var article = getActiveArticle();
  if (!article) return;
  var docId = (typeof docsEnsureArticleDocId === "function")
    ? docsEnsureArticleDocId(article)
    : (article.dataset ? article.dataset.docId : "");
  if (!docId || docId === "current") return;
  var loaded = typeof window.GBOfflineDraft.loadState === "function"
    ? window.GBOfflineDraft.loadState(docDraftKey(docId))
    : { state: window.GBOfflineDraft.has(docDraftKey(docId)) ? "ok" : "missing" };
  var draftState = loaded && loaded.state ? loaded.state : "missing";
  // Another identity's draft is never acknowledged. Expired/legacy/corrupt
  // records get a precise explanation instead of a silent disappearance.
  if (draftState === "missing" || draftState === "other-user" ||
      draftState === "unavailable") {
    docsHideDraftBanner();
    return;
  }
  if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return;
  // One prompt per stored record: the initial load and a following swap both
  // land here, and neither may offer a second Restore for the same draft. A
  // different document takes the banner over, so returning to this one prompts
  // again while its draft still exists.
  var signature = docsDraftRecordSignature(docId, draftState, loaded && loaded.draft);
  var sameRecord = docsDraftPrompts.get(docId) === signature;
  if (sameRecord && ((docsDraftBannerOwned && docsDraftBannerDoc === String(docId)) ||
      docsDraftRestoring.get(docId) === signature)) return;
  docsDraftPrompts.set(docId, signature);
  if (draftState !== "ok") {
    docsShowDraftBanner(docDraftUnavailableMessage(draftState), null, docId);
    return;
  }
  docsShowDraftBanner(
    docsT("offline-draft-previous-session", "You have unsaved changes from a previous session"),
    { sticky: true, actionLabel: docsT("offline-draft-restore", "Restore"), onAction: restoreDocDraft },
    docId
  );

}

// #3846 — the AI driver is an API, not an htmx fragment. It has to build the
// same request the editor form would: resolve the live document and selection
// at call time, send the instruction plus the selected text (or the current
// body when there is no selection), and attach the version scope. The caller's
// id is a legacy hint only — using it verbatim sent `current` or a document
// that had already been switched away, while an id-and-action-only body made
// the server skip generation entirely.
var docsAiInstructions = {
  summarize: "Summarize the selected passage concisely, preserving the key facts.",
  expand: "Expand the selected passage with additional relevant detail and examples, keeping its meaning.",
  improve: "Improve the selected passage: fix grammar, spelling, clarity and flow while preserving its meaning.",
  simplify: "Rewrite the selected passage more simply and concisely, using everyday words."
};

function docsAiText(value) {
  return String(value == null ? "" : value).replace(/\r\n?/g, "\n");
}

function docsAiActiveArticle() {
  var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (article) return article;
  return document.querySelector("article[contenteditable]") ||
    document.querySelector("article[data-doc-id]");
}

function docsAiEmptyMessage() {
  return typeof docsT === "function"
    ? docsT("docs-ai-empty", "This document is still empty. Add or select text first.")
    : "This document is still empty. Add or select text first.";
}

function docsAiDocumentId(article) {
  var id = article && article.dataset ? String(article.dataset.docId || "") : "";
  if (!id || id === "current") {
    var view = document.getElementById("doc-view");
    if (view && view.dataset && view.dataset.id && view.dataset.id !== "current") {
      id = String(view.dataset.id);
    }
  }
  if (!id || id === "current") {
    if (article && typeof docsEnsureArticleDocId === "function") {
      id = String(docsEnsureArticleDocId(article) || "");
    }
  }
  return id && id !== "current" ? id : "";
}

function docsAiSelection(article) {
  var selection = null;
  try {
    selection = window.getSelection ? window.getSelection() : null;
  } catch (error) {
    selection = null;
  }
  if (!selection || !selection.rangeCount) return null;
  var range = null;
  try {
    range = selection.getRangeAt(0);
  } catch (error) {
    return null;
  }
  if (!range) return null;
  var node = range.commonAncestorContainer;
  var inArticle = !!article && (article === node ||
    (typeof article.contains === "function" && article.contains(node)));
  if (!inArticle) return null;
  var text = docsAiText(range.toString ? range.toString() : "");
  if (!text.trim()) return null;
  var selectionScope = { text: text, characters: text.length };
  if (typeof getSelectionCharacterOffsets === "function") {
    try {
      var offsets = getSelectionCharacterOffsets(article);
      if (offsets && isFinite(offsets.start) && isFinite(offsets.end)) {
        selectionScope.start = Math.max(0, Number(offsets.start));
        selectionScope.end = Math.max(selectionScope.start, Number(offsets.end));
      }
    } catch (error) {
      selectionScope.start = undefined;
    }
  }
  return selectionScope;
}

function docsAiRequest(action, id, prompt) {
  var article = docsAiActiveArticle();
  var docId = docsAiDocumentId(article);
  if (!article || !docId) return Promise.resolve(docsAiEmptyMessage());
  var selection = docsAiSelection(article);
  var documentText = docsAiText(article.innerText || article.textContent || "");
  // Live text wins over any id/text captured by the caller: unsaved edits are
  // part of the request, and a switched document never sends the old body.
  var text = selection ? selection.text : documentText;
  if (!text.trim()) return Promise.resolve(docsAiEmptyMessage());
  var custom = docsAiText(prompt).trim();
  var instruction = custom || docsAiInstructions[action] || action;
  var revision = article.dataset
    ? String(article.dataset.revision || article.dataset.version || "")
    : "";
  var scope = selection ? "selection" : "document";
  var source = {
    document_id: docId,
    revision: revision,
    scope: scope,
    characters: text.length
  };
  if (selection) {
    source.selection = {
      start: selection.start,
      end: selection.end,
      characters: selection.characters
    };
  }
  var body = {
    // `id`, `doc_id` and `document_id` all resolve to the live document; the
    // argument is deliberately not forwarded.
    id: docId,
    doc_id: docId,
    document_id: docId,
    revision: revision,
    action: action,
    command: instruction,
    prompt: instruction,
    text: text,
    selected_text: text,
    scope: scope,
    source: source
  };
  if (selection && selection.start !== undefined) {
    body.selection = {
      start: selection.start,
      end: selection.end,
      characters: selection.characters
    };
  }
  // #3720 — a direct driver call must obey the same destination/consent notice
  // as the assistant form. Without a granted notice it sends nothing.
  var destinationGuard = window.DocsAiDestination
    && typeof window.DocsAiDestination.authorize === "function"
    ? window.DocsAiDestination.authorize(body)
    : null;
  if (destinationGuard && !destinationGuard.allowed) {
    return Promise.resolve(destinationGuard.message || "The selected text was not sent.");
  }
  return fetch("/api/docs/ai", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify(body)
  }).then(function (r) {
    if (r && r.ok === false) throw new Error("http " + r.status);
    return r.json();
  }).then(function (j) {
    if (!j) return "";
    if (j.result === "unavailable" && j.error) return j.error;
    return j.content || j.response || j.text || (j.result && j.result !== "success" ? j.result : "");
  }).catch(function () { return ""; });
}

var DocumentAIDriver = {
  summarize: function (id, prompt) {
    return docsAiRequest("summarize", id, prompt);
  },
  expand: function (id, prompt) {
    return docsAiRequest("expand", id, prompt);
  },
  improve: function (id, prompt) {
    return docsAiRequest("improve", id, prompt);
  },
  simplify: function (id, prompt) {
    return docsAiRequest("simplify", id, prompt);
  }
};

document.addEventListener("htmx:configRequest", function (event) {
  var parameters = (event.detail && event.detail.parameters) || {};
  var elt = event.detail && event.detail.elt;
  var path = (elt && elt.getAttribute && elt.getAttribute("hx-post")) || "";
  if (path.indexOf("/suite/docs/fragments/") === 0) {
    var scope = elt && elt.closest ? (elt.closest("[id^=window-body-docs]") || document) : document;
    var article = scope.querySelector("#doc-content");
    if (article) parameters.content = article.innerHTML;
  }
  var keys = ["id", "doc_id", "document_id"];
  var needsRewrite = keys.some(function (key) { return parameters[key] === "current"; });
  if (!needsRewrite) return;
  var view = document.querySelector("#doc-view[data-id]");
  var article = document.querySelector("article[data-doc-id]");
  var docId = (view && view.getAttribute("data-id")) ||
    (article && article.dataset ? article.dataset.docId : "") || "";
  if (!docId || docId === "current") {
    if (article && typeof docsEnsureArticleDocId === "function") {
      docId = docsEnsureArticleDocId(article);
    }
  }
  if (!docId || docId === "current") return;
  keys.forEach(function (key) {
    if (parameters[key] === "current") parameters[key] = docId;
  });
});
