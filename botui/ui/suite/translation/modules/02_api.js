"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;

  var BASE = "/api/translation";

  function authHeaders() {
    if (window.GBShared && window.GBShared.auth && window.GBShared.auth.headers) {
      return window.GBShared.auth.headers(null, {});
    }
    var token = null;
    if (window.GBAppKit && typeof window.GBAppKit.getAuthToken === "function") {
      token = window.GBAppKit.getAuthToken();
    }
    if (!token) {
      token =
        localStorage.getItem("gb-access-token") ||
        sessionStorage.getItem("gb-access-token") ||
        "";
    }
    return token ? { Authorization: "Bearer " + token } : {};
  }

  function headers(extra) {
    var out = { Accept: "application/json" };
    var auth = authHeaders();
    Object.keys(auth).forEach(function (key) {
      out[key] = auth[key];
    });
    Object.keys(extra || {}).forEach(function (key) {
      out[key] = extra[key];
    });
    return out;
  }

  function parse(text) {
    if (!text) return {};
    try {
      return JSON.parse(text);
    } catch (err) {
      return { error: text };
    }
  }

  // One request, one failure shape: a resolved payload or a rejected error
  // carrying the workspace's machine-readable `code` plus its message.
  function request(path, method, body) {
    var init = { method: method || "GET", headers: headers() };
    if (body !== undefined) {
      init.headers = headers({ "Content-Type": "application/json" });
      init.body = JSON.stringify(body);
    }
    return fetch(BASE + path, init).then(function (response) {
      return response.text().then(function (text) {
        var payload = parse(text);
        if (response.ok) return payload;
        var error = new Error(payload.error || payload.message || "");
        error.code = payload.code || "";
        error.status = response.status;
        error.reason = payload.reason || "";
        throw error;
      });
    });
  }

  function withQuery(path, params) {
    var names = Object.keys(params || {});
    if (!names.length) return path;
    var query = names
      .map(function (name) {
        return encodeURIComponent(name) + "=" + encodeURIComponent(params[name]);
      })
      .join("&");
    return path + "?" + query;
  }

  function path(id) {
    return "/jobs/" + encodeURIComponent(id);
  }

  A.api = {
    strategies: function () {
      return request("/strategies");
    },
    detect: function (text) {
      return request("/detect", "POST", { text: text });
    },
    listDrafts: function (limit) {
      return request(withQuery("/jobs", { limit: limit || 50 }));
    },
    createDraft: function (body) {
      return request("/jobs", "POST", body);
    },
    getDraft: function (id) {
      return request(path(id));
    },
    translate: function (id, body) {
      return request(path(id) + "/translate", "POST", body || {});
    },
    status: function (id) {
      return request(path(id) + "/status");
    },
    cancel: function (id) {
      return request(path(id) + "/cancel", "POST", {});
    },
    result: function (id) {
      return request(path(id) + "/result");
    },
    approve: function (id, note) {
      return request(path(id) + "/approve", "POST", { note: note || "" });
    },
    versions: function (id) {
      return request(path(id) + "/versions");
    },
    version: function (id, version) {
      return request(path(id) + "/versions/" + encodeURIComponent(version));
    },
    restore: function (id, version) {
      return request(path(id) + "/versions/" + encodeURIComponent(version) + "/restore", "POST", {});
    },
    editSegment: function (segmentId, target) {
      return request("/segments/" + encodeURIComponent(segmentId), "PATCH", { target: target });
    },
    glossaries: function () {
      return request("/glossaries");
    },
    createGlossary: function (body) {
      return request("/glossaries", "POST", body);
    },
    budget: function () {
      return request("/budget");
    },
    // The stream is authenticated, so it is read with fetch (EventSource cannot
    // carry the Authorization header). Returns the raw Response for the caller
    // to parse frame by frame.
    stream: function (id, signal) {
      return fetch(BASE + path(id) + "/stream", {
        method: "GET",
        headers: headers({ Accept: "text/event-stream" }),
        signal: signal
      });
    },
    authHeaders: authHeaders
  };
})();
