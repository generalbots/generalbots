"use strict";
(function () {
  var A = window.GBApprovals;

  function authHeaders() {
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      return security.buildAuthHeaders({});
    }
    if (window.GBShared && window.GBShared.auth && window.GBShared.auth.headers) {
      return window.GBShared.auth.headers(null, { management: true });
    }
    return {};
  }

  function request(path, method, body) {
    var headers = { "Content-Type": "application/json" };
    var auth = authHeaders();
    Object.keys(auth).forEach(function (key) { headers[key] = auth[key]; });
    return fetch(path, {
      method: method || "GET",
      credentials: "same-origin",
      headers: headers,
      body: body === undefined ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var payload = {};
        try { payload = text ? JSON.parse(text) : {}; } catch (err) { payload = { error: text }; }
        if (!response.ok) {
          var message = payload.error || payload.message || ("HTTP " + response.status);
          var failure = new Error(String(message));
          // #3363 — the decision surface must tell a denied actor (401/403)
          // apart from a transient failure.
          failure.status = response.status;
          return Promise.reject(failure);
        }
        return payload;
      });
    });
  }

  function createApproval(input) { return request("/api/approvals", "POST", input); }
  function listApprovals() { return request("/api/approvals", "GET"); }
  function getApproval(id) { return request("/api/approvals/" + encodeURIComponent(id), "GET"); }
  function getRevision(id) { return request("/api/approvals/" + encodeURIComponent(id) + "/revision", "GET"); }
  function getDocument(id) { return request("/api/docs/" + encodeURIComponent(id), "GET"); }
  function routeApproval(id, input) { return request("/api/approvals/" + id + "/route", "POST", input); }
  function delegate(id, input) { return request("/api/approvals/" + id + "/delegate", "POST", input); }
  function decide(id, input) { return request("/api/approvals/" + id + "/decide", "POST", input); }
  function sign(id, input) { return request("/api/approvals/" + id + "/sign", "POST", input); }
  function updateContent(id, input) { return request("/api/approvals/" + id + "/update-content", "POST", input); }
  function checkSla(id, input) { return request("/api/approvals/" + id + "/check-sla", "POST", input); }
  function slaSweep(input) { return request("/api/approvals/sla-sweep", "POST", input); }
  function publish(id) { return request("/api/approvals/" + id + "/publish", "POST", {}); }
  function verify(id) { return request("/api/approvals/" + id + "/verify", "GET"); }
  function getReview(id) { return request("/api/approvals/" + id + "/review", "GET"); }
  function saveReviewNote(id, input) {
    return request("/api/approvals/" + id + "/review/note", "PUT", input);
  }
  function clearReviewNote(id) {
    return request("/api/approvals/" + id + "/review/note", "DELETE", {});
  }
  function acknowledgeReview(id, input) {
    return request("/api/approvals/" + id + "/review/acknowledge", "POST", input);
  }
  function seedFixture() {
    return request("/api/approvals/fixture", "POST", {});
  }

  A.api = {
    createApproval: createApproval,
    listApprovals: listApprovals,
    getApproval: getApproval,
    getRevision: getRevision,
    getDocument: getDocument,
    routeApproval: routeApproval,
    delegate: delegate,
    decide: decide,
    sign: sign,
    updateContent: updateContent,
    checkSla: checkSla,
    slaSweep: slaSweep,
    publish: publish,
    verify: verify,
    getReview: getReview,
    saveReviewNote: saveReviewNote,
    clearReviewNote: clearReviewNote,
    acknowledgeReview: acknowledgeReview,
    seedFixture: seedFixture
  };
})();
