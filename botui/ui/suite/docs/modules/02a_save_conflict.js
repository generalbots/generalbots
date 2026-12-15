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
    if (entry.baseVersion === null && article.dataset.serverVersion !== undefined) {
      entry.baseVersion = Number(article.dataset.serverVersion);
    }
    if (!entry.baseContent && article.dataset.serverBase === "1") {
      entry.baseContent = article.innerHTML;
    }
  }
}
// Returns `{saved, body, prepared}`. A 409 is a real conditional-write refusal:
// merge the refused body onto the current revision and retry, never replace it.
function docsSendSave(docId, entry, localBody, url) {
  var guard = docsConflictGuard();
  var body = localBody;
  function send(attempt, expectedVersion) {
    var payload = JSON.stringify({
      id: docId,
      content: body,
      title: entry.title,
      expected_version: expectedVersion
    });
    return docsWriteRequest(url, {
      method: "POST",
      keepalive: document.hidden && new Blob([payload]).size < 60000,
      headers: { "Content-Type": "application/json" },
      body: payload
    }).then(function (response) {
      if (response.status === 401 || response.status === 403) {
        var denial = new Error("denied");
        denial.denied = true;
        throw denial;
      }
      if (response.status === 409) {
        return response.json().catch(function () { return null; }).then(function (refusal) {
          if (!guard || attempt >= guard.MAX_RETRIES) {
            var conflict = new Error("conflict");
            conflict.conflict = refusal;
            conflict.body = body;
            throw conflict;
          }
          return guard.recover(docId, entry, localBody, refusal, docsLoadRemoteDoc)
            .then(function (recovered) {
              body = recovered.body;
              return send(attempt + 1, recovered.expectedVersion);
            });
        });
      }
      if (!response.ok) {
        var failure = new Error("http " + response.status);
        failure.status = response.status;
        throw failure;
      }
      return response.json();
    });
  }
  var prepare = guard
    ? guard.reconcile(docId, entry, localBody, docsLoadRemoteDoc)
    : Promise.resolve({ body: localBody, expectedVersion: entry.baseVersion });
  return prepare.then(function (prepared) {
    body = prepared && prepared.body !== undefined ? prepared.body : localBody;
    return send(0, prepared ? prepared.expectedVersion : entry.baseVersion)
      .then(function (saved) {
        return { saved: saved, body: body, prepared: prepared || {} };
      });
  });
}
