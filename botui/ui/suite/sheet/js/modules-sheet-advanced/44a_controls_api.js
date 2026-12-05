"use strict";

// Server transport for the workbook enterprise controls (#3197, #3198).
//
// This is the only controls module allowed to touch the network: the policy
// object is read and written through `/api/sheet/policy`, the audit trail
// through `/api/sheet/policy/audit`, the signed snapshot through
// `/api/sheet/policy/snapshot[/verify]` and a `vault://` credential reference
// through `/api/sheet/credential/resolve`. Every call answers `{ ok, body }` or
// `{ ok: false, status, code, error }` so the tabs render the refusal code the
// server sent instead of inventing a message.

(function () {
  var POLICY_PATH = "/api/sheet/policy";
  var AUDIT_PATH = "/api/sheet/policy/audit";
  var SNAPSHOT_PATH = "/api/sheet/policy/snapshot";
  var SNAPSHOT_VERIFY_PATH = "/api/sheet/policy/snapshot/verify";
  var CREDENTIAL_PATH = "/api/sheet/credential/resolve";

  function send(url, options) {
    if (typeof fetch !== "function") return Promise.resolve({ ok: false, offline: true });
    return fetch(url, options).then(function (response) {
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (response.ok) return { ok: true, status: response.status, body: body };
        return {
          ok: false,
          status: response.status,
          code: body && body.code ? String(body.code) : "",
          error: body && body.error ? String(body.error) : "",
        };
      });
    }).catch(function () {
      return { ok: false, offline: true };
    });
  }

  function loadPolicy(sheetId) {
    var id = encodeURIComponent(sheetId || "current");
    return send(POLICY_PATH + "?sheet_id=" + id, {
      method: "GET",
      headers: { "Accept": "application/json" },
    });
  }

  function savePolicy(sheetId, policy) {
    return send(POLICY_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sheet_id: sheetId || "current", policy: policy }),
    });
  }

  function appendAudit(sheetId, kind, detail) {
    return send(AUDIT_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        sheet_id: sheetId || "current",
        kind: String(kind || "event"),
        detail: String(detail || ""),
      }),
    });
  }

  function createSnapshot(sheetId) {
    return send(SNAPSHOT_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sheet_id: sheetId || "current" }),
    });
  }

  function verifySnapshot(sheetId) {
    return send(SNAPSHOT_VERIFY_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sheet_id: sheetId || "current" }),
    });
  }

  // The reference travels, the secret does not: the answer is a redacted
  // summary (field names only) or a typed refusal code.
  function resolveCredential(reference) {
    return send(CREDENTIAL_PATH, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ reference: String(reference || "") }),
    });
  }

  window.SheetControlsApi = {
    policyPath: POLICY_PATH,
    auditPath: AUDIT_PATH,
    snapshotPath: SNAPSHOT_PATH,
    snapshotVerifyPath: SNAPSHOT_VERIFY_PATH,
    credentialPath: CREDENTIAL_PATH,
    loadPolicy: loadPolicy,
    savePolicy: savePolicy,
    appendAudit: appendAudit,
    createSnapshot: createSnapshot,
    verifySnapshot: verifySnapshot,
    resolveCredential: resolveCredential,
  };
})();
