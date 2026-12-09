"use strict";
(function (window) {
  // #3209 — one place for the Docs co-editing API. The editor's model, review
  // state and permissions matrix are now server-side; every module goes through
  // this helper so auth, error codes and URLs cannot drift apart.
  var NS = (window.DocsCollab = window.DocsCollab || {});

  function tr(key, fallback, params) {
    var text = fallback || key;
    if (typeof window.docsT === "function") text = window.docsT(key, fallback, params);
    else if (window.gbT) text = window.gbT(key, fallback, params);
    return text;
  }
  NS.tr = tr;

  function accessToken() {
    var token = "";
    try {
      if (typeof window.getGBAccessToken === "function") {
        token = window.getGBAccessToken() || "";
      }
      if (!token && window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        token = window.GBSecurity.getToken() || "";
      }
      if (!token && window.localStorage) {
        token = window.localStorage.getItem("gb-access-token") ||
          window.localStorage.getItem("gb_token") || "";
      }
    } catch (error) {
      token = "";
    }
    return token;
  }

  function headers() {
    var result = { "Content-Type": "application/json" };
    var token = accessToken();
    if (token) result.Authorization = "Bearer " + token;
    return result;
  }

  function request(method, url, body) {
    var options = {
      method: method,
      headers: headers(),
      credentials: "same-origin"
    };
    if (body !== undefined) options.body = JSON.stringify(body);
    return fetch(url, options).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        if (response.ok) return data;
        var failure = new Error("docs collab " + response.status);
        failure.status = response.status;
        failure.code = data && data.code ? data.code : "";
        failure.currentVersion = data && typeof data.current_version === "number"
          ? data.current_version : null;
        throw failure;
      });
    });
  }

  function base(docId) {
    return "/api/docs/" + encodeURIComponent(docId) + "/";
  }
  NS.base = base;

  NS.getState = function (docId) { return request("GET", base(docId) + "collab"); };
  NS.getModel = function (docId) { return request("GET", base(docId) + "model"); };
  NS.putModel = function (docId, baseVersion, model) {
    return request("PUT", base(docId) + "model", {
      base_version: typeof baseVersion === "number" ? baseVersion : 0,
      model: model
    });
  };
  NS.getReview = function (docId) { return request("GET", base(docId) + "review"); };
  NS.postReview = function (docId, from, to, baseVersion, comment) {
    return request("POST", base(docId) + "review", {
      from: from,
      to: to,
      base_version: typeof baseVersion === "number" ? baseVersion : 0,
      comment: comment == null ? "" : String(comment)
    });
  };
  // #3210 — a decision queued while offline is replayed here. No `from` and no
  // `base_version`: the server rebases the queued intent onto the status the
  // document is in now, and answers `applied:false` with a stable `code` when
  // that status cannot reach it. Sending a stale `from` here would be either
  // refused as a 409 (offline work lost) or forced through as a blind write.
  NS.replayReview = function (docId, to, comment) {
    return request("POST", base(docId) + "review/replay", {
      to: to,
      comment: comment == null ? "" : String(comment)
    });
  };
  NS.getPermissions = function (docId) { return request("GET", base(docId) + "permissions"); };
  NS.putPermissions = function (docId, baseVersion, matrix) {
    return request("PUT", base(docId) + "permissions", {
      base_version: typeof baseVersion === "number" ? baseVersion : 0,
      matrix: matrix
    });
  };

  // Status region keys shared by the model and review modules.
  NS.synced = function () { return tr("docs-collab-synced", "Synced with the server"); };
  NS.syncFailed = function () { return tr("docs-collab-sync-failed", "Could not sync with the server"); };
})(typeof window !== "undefined" ? window : globalThis);
