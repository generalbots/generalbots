"use strict";

// #3710 — the save remains whole-document on the wire, but the guard checks the
// version it is based on and merges independent blocks first. The queue above is
// unchanged: one flush, one body captured at flush time.
function docsConflictGuard() {
  var guard = window.DocsConflictGuard;
  return guard && guard.enabled !== false ? guard : null;
}
function docsLoadRemoteDoc(docId) {
  return docsWriteRequest("/api/docs/load?id=" + encodeURIComponent(docId), {
    method: "GET",
    credentials: "same-origin"
  }).then(function (response) {
    return response.ok ? response.json() : null;
  }).catch(function () { return null; });
}
function docsSeedConflictEntry(entry, docId) {
  var guard = docsConflictGuard();
  if (!guard) return;
  var state = guard.state(docId);
  if (entry.baseVersion === undefined || entry.baseVersion === null) {
    entry.baseVersion = state.baseVersion;
  }
  if (!entry.baseContent) entry.baseContent = state.baseContent;
  var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (article && article.dataset && String(article.dataset.docId) === String(docId)) {
    if (entry.baseVersion === null && article.dataset &&
        article.dataset.serverVersion !== undefined &&
        String(article.dataset.serverVersion).trim() !== "") {
      var serverVersion = Number(article.dataset.serverVersion);
      if (isFinite(serverVersion) && serverVersion >= 0) entry.baseVersion = serverVersion;
    }
    if (!entry.baseContent && article.dataset.serverBase === "1") {
      entry.baseContent = article.innerHTML;
    }
  }
}
// #4685 — a refused HTTP save is surfaced through the shared outcome notice
// even when the editor also keeps a local draft, so conflict and payload-limit
// refusals carry the same reason/recovery wording as agent and local paths.
function docsShowRefusalOutcome(body, status) {
  if (!window.GBOfficeSaveNotice || typeof window.GBOfficeSaveNotice.show !== "function") return;
  if (!body || typeof body !== "object") return;
  var refusal = {};
  Object.keys(body).forEach(function (key) { refusal[key] = body[key]; });
  refusal.success = false;
  if (!refusal.message && !refusal.error) refusal.message = "HTTP " + status;
  window.GBOfficeSaveNotice.show(refusal, { app: "docs", dedupe: true });
}
// #4828 — a virtualized editor already holds every top-level block in its
// model and can send only the diff (#4833). Use that path when the active
// article matches the body captured for this flush; a stale/merged body or a
// page-setup wrapper falls back to the whole-body save below.
// #4833 — a typing save passes the page-setup wrapper through the content
// provider while the virtual model already serializes the same blocks without
// it. Accept a default page-setup wrapper only for an unwrapped virtual body;
// a changed page layout (or a wrapped article whose captured body is stale)
// still falls back to the whole-body save so the settings are persisted.
function docsVirtualBodyMatches(active, localBody) {
  if (typeof localBody !== "string") return false;
  var canonical = active.innerHTML;
  if (canonical === localBody) return true;
  if (canonical.indexOf("docs-page-setup") >= 0) return false;
  if (typeof window.docsPageLayoutContent !== "function") return false;
  var wrapped = null;
  try { wrapped = window.docsPageLayoutContent(active, canonical); } catch (error) { wrapped = null; }
  if (wrapped !== localBody) return false;
  if (typeof readPageSettings !== "function" || typeof DOCS_PAGE_DEFAULT !== "object") return true;
  var settings = readPageSettings(active);
  var defaults = DOCS_PAGE_DEFAULT;
  return !!settings && settings.size === defaults.size &&
    settings.orientation === defaults.orientation &&
    settings.marginPx === defaults.marginPx;
}

function docsVirtualPatchPlan(docId, entry, localBody, expectedVersion) {
  var active = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (!active || !active.__docsVirtualCtrl) return null;
  if (!active.dataset || String(active.dataset.docId || "") !== String(docId)) return null;
  var editor = window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.Editor;
  if (!editor || typeof editor.blockSave !== "function") return null;
  if (!docsVirtualBodyMatches(active, localBody)) return null;
  var guard = docsConflictGuard();
  if (guard && typeof guard.pending === "function" && guard.pending(docId).length) return null;
  var opts = { id: docId, expectedVersion: expectedVersion };
  if (entry && typeof entry.title === "string") opts.title = entry.title;
  if (entry && typeof entry.actor === "string") opts.actor = entry.actor;
  if (entry && entry.allowRegenerate === true) opts.allowRegenerate = true;
  var summary = editor.blockSave(active, opts);
  if (!summary || !summary.changed || !summary.payload) return null;
  return { article: active, editor: editor, payload: summary.payload, summary: summary };
}

function docsBlockDeltaClient() {
  var api = window.GBDocsBlockDeltaClient;
  if (!api || typeof api.createWorker !== "function") return null;
  if (!window.__docsBlockDeltaClient) {
    var options = {};
    var wasm = window.GB_DOCS_BLOCK_DELTA_WASM_URL;
    if (!wasm && typeof document !== "undefined" && document.querySelector) {
      var meta = document.querySelector('meta[name="gb-docs-block-delta-wasm-url"]');
      if (meta && meta.content) wasm = meta.content;
    }
    if (wasm) options.wasmUrl = wasm;
    window.__docsBlockDeltaClient = api.createWorker(options);
  }
  return window.__docsBlockDeltaClient;
}

function docsBlockDeltaOutcomeMatches(outcome, local) {
  if (!outcome || outcome.ok !== true || !local || local.ok !== true) return false;
  if (!Array.isArray(outcome.delta) || !Array.isArray(local.delta) ||
      outcome.actor !== local.actor || outcome.base_version !== local.base_version) {
    return false;
  }
  if (!Array.isArray(outcome.covered) || !Array.isArray(outcome.rejected) ||
      outcome.covered.length !== local.covered.length ||
      outcome.rejected.length !== local.rejected.length ||
      outcome.delta.length !== local.delta.length) {
    return false;
  }
  for (var i = 0; i < outcome.covered.length; i += 1) {
    if (Number(outcome.covered[i]) !== Number(local.covered[i])) return false;
  }
  for (var d = 0; d < outcome.delta.length; d += 1) {
    var got = outcome.delta[d];
    var want = local.delta[d];
    if (!got || !want || got.block_id !== want.block_id || got.actor !== want.actor ||
        Number(got.base_version) !== Number(want.base_version) ||
        Number(got.seq) !== Number(want.seq) || got.html !== want.html) {
      return false;
    }
    var gotCovered = got.covered_sequences || [];
    var wantCovered = want.covered_sequences || [];
    if (gotCovered.length !== wantCovered.length) return false;
    for (var c = 0; c < gotCovered.length; c += 1) {
      if (Number(gotCovered[c]) !== Number(wantCovered[c])) return false;
    }
  }
  return true;
}

function docsNormalizePatchPlan(plan, entry, expectedVersion) {
  var summary = plan && plan.summary;
  var entries = summary && summary.pendingEntries;
  var planner = window.GBDocsBlockDeltaPlan;
  if (!entries || !entries.length || !planner || typeof planner.normalizeBlockDelta !== "function") {
    return Promise.resolve(plan);
  }
  var request = {
    actor: entry && entry.actor ? String(entry.actor) : (summary.actor || "local"),
    base_version: expectedVersion,
    entries: entries
  };
  var local = planner.normalizeBlockDelta(request);
  if (!local || !local.ok || (local.rejected && local.rejected.length)) {
    return Promise.resolve(null);
  }
  var client = docsBlockDeltaClient();
  if (!client || typeof client.normalize !== "function") return Promise.resolve(plan);
  return new Promise(function (resolve) {
    var settled = false;
    function finish(record) {
      if (settled) return;
      settled = true;
      resolve(docsBlockDeltaOutcomeMatches(record && record.outcome, local) ? plan : null);
    }
    var record = null;
    try {
      record = client.normalize(request, Number(expectedVersion) || 0, finish);
    } catch (error) {
      record = null;
    }
    if (record && record.done) finish(record);
    else if (!record || typeof setTimeout !== "function") finish({ outcome: local });
    else setTimeout(function () {
      // #4833 — the local planner already validated this exact payload. A slow
      // cold worker/WASM start must not downgrade a compact edit into a
      // whole-document save or add seconds before the request; send the
      // locally validated patch and ignore any late worker answer.
      finish({ outcome: local });
    }, 250);
  });
}

// #4833 — a whole-body fallback (page setup change, conflict merge or a
// refused worker parity check) still moves the server revision and may add a
// page-setup block. Rebase the virtual model when the body still matches what
// the editor shows, so the next small edit stays a block patch aligned with
// the stored blocks instead of diffing against a stale baseline.
function docsSyncVirtualAfterWholeSave(docId, body, saved, expectedVersion) {
  if (!saved || saved.id !== docId || saved.success === false) return;
  var active = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  if (!active || !active.__docsVirtualCtrl || typeof body !== "string") return;
  var previous = saved.previous_version == null ? null : Number(saved.previous_version);
  var expected = Number(expectedVersion);
  if (previous !== null && isFinite(previous) && isFinite(expected) && previous !== expected) return;
  var editor = window.DocsLarge && window.DocsLarge.Virtual && window.DocsLarge.Virtual.Editor;
  var current = active.innerHTML;
  if (body === current) {
    if (editor && typeof editor.syncWholeSave === "function") {
      editor.syncWholeSave(active, saved, expectedVersion);
    }
    return;
  }
  var bodyWithoutSetup = body.replace(
    /<div[^>]*\bclass=["'][^"']*\bdocs-page-setup\b[^"']*["'][^>]*>\s*<\/div>/gi,
    ""
  );
  if (bodyWithoutSetup !== current) return;
  var virtual = window.DocsLarge && window.DocsLarge.Virtual;
  var rawVersion = saved.new_version != null ? saved.new_version : saved.version;
  var nextVersion = rawVersion == null ? null : Number(rawVersion);
  if (virtual && typeof virtual.applyRemote === "function" &&
      nextVersion !== null && isFinite(nextVersion)) {
    virtual.applyRemote(active, body, nextVersion);
  }
}

// Returns `{saved, body, prepared}`. A 409 is a real conditional-write refusal:
// merge the refused body onto the current revision and retry, never replace it.
function docsSendSave(docId, entry, localBody, url) {
  var guard = docsConflictGuard();
  var body = localBody;
  var mergedRecovery = false;
  var lastExpectedVersion = entry ? entry.baseVersion : undefined;
  function send(attempt, expectedVersion, allowPatch) {
    lastExpectedVersion = expectedVersion;
    var initialPlan = null;
    if (allowPatch) {
      try {
        initialPlan = docsVirtualPatchPlan(docId, entry, body, expectedVersion);
      } catch (error) {
        initialPlan = null;
      }
    }
    var ready = initialPlan
      ? docsNormalizePatchPlan(initialPlan, entry, expectedVersion)
      : Promise.resolve(null);
    return ready.then(function (patchPlan) {
      var payloadBody;
      if (patchPlan) {
        payloadBody = patchPlan.payload;
        if (entry && entry.allowRegenerate === true) payloadBody.allow_regenerate = true;
      } else {
        payloadBody = {
          id: docId,
          content: body,
          title: entry.title,
          expected_version: expectedVersion
        };
        if (entry && entry.allowRegenerate === true) payloadBody.allow_regenerate = true;
      }
      var payload = JSON.stringify(payloadBody);
      return docsWriteRequest(url, {
        method: "POST",
        keepalive: document.hidden && new Blob([payload]).size < 60000,
        headers: { "Content-Type": "application/json" },
        body: payload
      }).then(function (response) {
        if (response.status === 401 || response.status === 403) {
          return Promise.resolve()
            .then(function () {
              return typeof response.json === "function" ? response.json() : null;
            })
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
                denial.body = body;
                throw denial;
              }
              // #4282 — a generic 403 (CSRF/session/storage outage) is not an
              // edit-permission denial: keep the failed body recoverable.
              docsShowRefusalOutcome(refusal, response.status);
              var failure = new Error("http " + response.status);
              failure.status = response.status;
              failure.code = code;
              failure.body = body;
              throw failure;
            });
        }
        if (response.status === 409) {
          return response.json().catch(function () { return null; }).then(function (refusal) {
            if (!guard || attempt >= guard.MAX_RETRIES) {
              docsShowRefusalOutcome(refusal, 409);
              var conflict = new Error("conflict");
              conflict.conflict = refusal;
              conflict.body = body;
              throw conflict;
            }
            return guard.recover(docId, entry, localBody, refusal, docsLoadRemoteDoc)
              .then(function (recovered) {
                body = recovered.body;
                if (recovered && recovered.merged) mergedRecovery = true;
                return send(attempt + 1, recovered.expectedVersion, false);
              });
          });
        }
        if (!response.ok) {
          return Promise.resolve()
            .then(function () {
              return typeof response.json === "function" ? response.json() : null;
            })
            .catch(function () { return null; })
            .then(function (refusal) {
              docsShowRefusalOutcome(refusal, response.status);
              var failure = new Error("http " + response.status);
              failure.status = response.status;
              throw failure;
            });
        }
        return response.json().then(function (saved) {
          if (patchPlan && saved && saved.id === docId && saved.success !== false &&
              typeof patchPlan.editor.markBlockSaved === "function") {
            var previous = saved.previous_version == null ? null : Number(saved.previous_version);
            var expected = Number(expectedVersion);
            if (previous === null || !isFinite(previous) || previous === expected) {
              patchPlan.editor.markBlockSaved(
                patchPlan.article, saved, expectedVersion, patchPlan.summary
              );
            }
          } else if (!patchPlan) {
            docsSyncVirtualAfterWholeSave(docId, body, saved, expectedVersion);
          }
          return saved;
        });
      });
    });
  }
  var prepare = guard
    ? guard.reconcile(docId, entry, localBody, docsLoadRemoteDoc)
    : Promise.resolve({ body: localBody, expectedVersion: entry.baseVersion });
  return prepare.then(function (prepared) {
    body = prepared && prepared.body !== undefined ? prepared.body : localBody;
    var allowPatch = !(prepared && prepared.merged === true) && body === localBody;
    return send(0, prepared ? prepared.expectedVersion : entry.baseVersion, allowPatch)
      .then(function (saved) {
        // #4685 — a 409 recovery retries on the revision the refusal returned.
        // Hand that final revision to the guard observer, not the pre-retry
        // base, or a successful merge looks like an overwritten save.
        var finalPrepared = prepared || {};
        finalPrepared.expectedVersion = lastExpectedVersion;
        if (mergedRecovery) finalPrepared.merged = true;
        return { saved: saved, body: body, prepared: finalPrepared };
      });
  });
}

// #3732 — a refused write is a real loss. The status must name the outcome and
// offer every path that can still keep the edit: retry the server write, or
// save the current body as a separate file the user owns. The copy path exists
// because local storage itself can be full or blocked, so retry alone may never
// recover.
function docsSaveCopyName(title) {
  var name = String(title || "").trim();
  return name || "document";
}

function docsSaveCopyTitle(title) {
  if (typeof title === "string" && title.trim()) return title.trim();
  var article = typeof getActiveArticle === "function" ? getActiveArticle() : null;
  var current = article && article.dataset ? article.dataset.title : "";
  if (!current) {
    var input = document.getElementById("docTitle");
    if (input && typeof input.value === "string") current = input.value;
  }
  return docsSaveCopyName(current);
}

function docsSaveCopyReady() {
  return typeof window.gbDocsSaveBlob === "function" &&
    !!(window.ExportImportDocs &&
      typeof window.ExportImportDocs.exportDOCXFromHtml === "function");
}

function docsSaveCopyDocx(title, content) {
  if (!docsSaveCopyReady()) return null;
  return window.ExportImportDocs.exportDOCXFromHtml(title, content, {
    skipDownload: true
  });
}

// The copy is exactly the body the editor holds, never a server export that may
// already be older than the revision the write failed to save. It is a real
// DOCX package, the default format for new and saved Docs documents.
function docsSaveRecoverableCopy(content, title) {
  if (typeof content !== "string" || !content) return false;
  var name = docsSaveCopyTitle(title);
  var blob = docsSaveCopyDocx(name, content);
  if (!blob) return false;
  var slug = name.replace(/[^\w\-]+/g, "_").replace(/_+/g, "_").replace(/^_|_$/g, "") || "document";
  window.gbDocsSaveBlob(blob, slug + ".docx");
  return true;
}

function docsSaveFailureAction(el, label, handler) {
  if (typeof handler !== "function") return;
  var button = document.createElement("button");
  button.type = "button";
  button.className = "save-status-retry";
  button.textContent = label;
  button.addEventListener("click", function () { handler(); });
  el.appendChild(button);
}

/**
 * options.retry — send the pending revision again.
 * options.copy  — hand the user a file with the body storage could not keep.
 */
function setSaveFailureStatus(text, options) {
  var el = document.getElementById("saveStatus");
  if (!el) return;
  var o = options || {};
  el.textContent = text;
  el.style.color = SAVE_ERR_COLOR;
  el.removeAttribute("data-conflict");
  // #4685 — the retry/copy buttons must wrap inside the 360px status bar
  // instead of being clipped by the single-line receipt style.
  el.setAttribute("data-failure", "1");
  docsSaveFailureAction(el, docsT("docs-save-retry", "Retry"), o.retry);
  // A copy button without the DOCX builder would be a dead end; the copy
  // action only exists when the client export helper is loaded.
  if (typeof docsSaveCopyReady === "function" ? docsSaveCopyReady()
    : typeof window.gbDocsSaveBlob === "function") {
    docsSaveFailureAction(el, docsT("docs-save-copy", "Save a copy"), o.copy);
  }
}
