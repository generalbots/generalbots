"use strict";

// Server transport for the workbook enterprise policy (#3197).
//
// This is the only controls module allowed to touch the network: the policy
// object is read and written through `/api/sheet/policy`, and the audit trail
// through `/api/sheet/policy/audit`. Every call answers `{ ok, body }` or
// `{ ok: false, status, code, error }` so the tabs can render the refusal code
// the server sent instead of inventing a message.

(function () {
  var POLICY_PATH = "/api/sheet/policy";
  var AUDIT_PATH = "/api/sheet/policy/audit";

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

  window.SheetControlsApi = {
    policyPath: POLICY_PATH,
    auditPath: AUDIT_PATH,
    loadPolicy: loadPolicy,
    savePolicy: savePolicy,
    appendAudit: appendAudit,
  };
})();
