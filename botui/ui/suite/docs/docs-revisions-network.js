"use strict";
/* #4830 — small fetch/Worker factories shared by the Docs revision controller. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory(root);
  else root.GBDocsRevisionsNetwork = factory(root);
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  function defaultFetchJson(method, url, body) {
    var init = {
      method: method || "GET",
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    };
    if (body !== undefined && body !== null) {
      init.headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(body);
    }
    var fetchFn = root && typeof root.fetch === "function" ? root.fetch : null;
    if (!fetchFn) return Promise.reject(new Error("fetch-unavailable"));
    return fetchFn(url, init).then(function (response) {
      return response.json().catch(function () { return null; }).then(function (payload) {
        if (!response.ok) {
          var error = new Error(payload && payload.code ? payload.code : "request-failed");
          error.status = response.status;
          error.payload = payload;
          throw error;
        }
        return payload;
      });
    });
  }

  function defaultWorkerFactory() {
    if (!root || typeof root.Worker !== "function") return null;
    try { return new root.Worker("/suite/docs/docs-revisions-worker.js"); } catch (_) { return null; }
  }

  return { defaultFetchJson: defaultFetchJson, defaultWorkerFactory: defaultWorkerFactory };
});
