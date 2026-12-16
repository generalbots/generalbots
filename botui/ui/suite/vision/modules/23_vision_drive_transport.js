/* #4003 — Vision → Drive: the suite Drive adapter for the save dialog.
 *
 * One place for the four suite endpoints the reviewed-result write needs:
 * listing (destination picker and collision check), write, read-back and the
 * version list. The write response acknowledges a path but no opaque id, so
 * the returned identity is bucket + path and the bytes are always read back
 * before the UI says "Open saved file".
 */
(function (global) {
  "use strict";

  function csrfHeaders() {
    var headers = { "Content-Type": "application/json" };
    try {
      var match = global.document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    } catch (error) { void error; }
    return headers;
  }

  function request(url, options) {
    var opts = options || {};
    return global.fetch(url, Object.assign({}, opts, {
      credentials: "same-origin",
      headers: Object.assign(csrfHeaders(), opts.headers || {})
    }));
  }

  function jsonOrThrow(response) {
    if (!response.ok) {
      var error = new Error("HTTP " + response.status);
      error.status = response.status;
      throw error;
    }
    return response.json();
  }

  global.GBVisionDriveTransport = {
    list: function (folder) {
      return request("/api/files/list?scope=user&path=" + encodeURIComponent(folder || ""))
        .then(jsonOrThrow)
        .then(function (data) {
          return Array.isArray(data) ? data : (data.items || []);
        });
    },
    write: function (snapshot) {
      return request("/api/files/write", {
        method: "POST",
        body: JSON.stringify({
          path: snapshot.path,
          content: snapshot.contentBase64,
          scope: "user"
        })
      }).then(jsonOrThrow).then(function (data) {
        return {
          id: snapshot.bucket ? snapshot.bucket + "/" + snapshot.path : snapshot.path,
          bucket: snapshot.bucket || "",
          path: (data && data.path) || snapshot.path,
          checksum: snapshot.checksum
        };
      });
    },
    read: function (target) {
      return request("/api/files/read", {
        method: "POST",
        body: JSON.stringify({ path: target.path, scope: "user" })
      }).then(jsonOrThrow).then(function (data) {
        return data && typeof data.content === "string" ? data.content : "";
      });
    },
    versions: function (target) {
      return request("/api/files/versions/list", {
        method: "POST",
        body: JSON.stringify({ path: target.path, scope: "user" })
      }).then(jsonOrThrow).then(function (data) {
        return (data && data.versions) || [];
      });
    }
  };
})(typeof window !== "undefined" ? window : globalThis);
