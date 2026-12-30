"use strict";
/* Preview window actions: save, share and open-in-tab (#4767). */
(function (window, document) {
  var N = document.__gb_mod_preview_window;
  if (!N) return;
  var state = N.state;
  var byId = N.byId;
  var status = N.status;
  function authHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    try {
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        return window.GBSecurity.buildAuthHeaders(headers) || headers;
      }
      if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
      }
    } catch (e) { /* same-origin cookie fallback */ }
    return headers;
  }
  var fetchPreviewFile = N.fetchPreviewFile;
  var fileUrl = N.fileUrl;
  var mimeOf = N.mimeOf;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(/\{\s*\$?(\w+)\s*\}/g, function (match, key) {
        return key === name ? String(params[name]) : match;
      });
    });
    return text;
  }

  function currentName() {
    return String(state.path || "").split("/").pop() || "file";
  }

  function bytesToBase64(bytes) {
    var binary = "";
    var chunk = 0x8000;
    for (var i = 0; i < bytes.length; i += chunk) {
      binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  function saveToDrive() {
    if (!state.conversation || !state.path) return;
    var source = {
      conversation: state.conversation,
      path: state.path,
      name: currentName(),
      generation: state.generation,
    };
    status(t("preview-saving", "Saving to Drive…"), "busy");
    var headers = authHeaders ? authHeaders() : {};
    fetchPreviewFile(source.conversation, source.path)
      .then(function (bytes) {
        var writeHeaders = authHeaders({ "Content-Type": "application/json" });
        return fetch("/api/files/buckets", { headers: headers, credentials: "same-origin" })
          .then(function (r) { return r.ok ? r.json() : []; })
          .catch(function () { return []; })
          .then(function (list) {
            var items = Array.isArray(list) ? list : (list && list.buckets) || [];
            var names = items.map(function (b) { return b && (b.name || b.bucket || b); })
              .filter(function (n) { return typeof n === "string" && n; });
            var bucket = names.filter(function (n) { return /\.gbai$/.test(n); })[0] || names[0];
            var body = { path: source.name, content: bytesToBase64(bytes), scope: "user" };
            if (bucket) body.bucket = bucket;
            return fetch("/api/files/write", {
              method: "POST", headers: writeHeaders, credentials: "same-origin",
              body: JSON.stringify(body)
            });
          });
      })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        if (source.generation === state.generation && source.path === state.path) {
          status(t("preview-saved", "Saved to Drive") + ": " + source.name, "ok");
        } else if (window.GBToasts) {
          window.GBToasts.show(t("preview-saved", "Saved to Drive"), source.name, "success");
        }
      })
      .catch(function (err) {
        var message = t("preview-save-failed", "Save failed: {error}", { error: err.message });
        if (source.generation === state.generation && source.path === state.path) {
          status(message, "error");
        } else if (window.GBToasts && typeof window.GBToasts.show === "function") {
          window.GBToasts.show(message, source.name, "error");
        }
      });
  }

  function shareFile() {
    if (!state.conversation || !state.path) return;
    status(t("preview-creating-link", "Creating share link…"), "busy");
    var headers = authHeaders({ "Content-Type": "application/json" });
    var path = String(state.path || "");
    var file = path.indexOf("output/") === 0 ? path : "output/" + path.replace(/^\/+/, "");
    fetch("/api/agent/drive/share", {
      method: "POST", headers: headers, credentials: "same-origin",
      body: JSON.stringify({ conversation_id: state.conversation, file: file })
    })
      .then(function (res) {
        if (!res.ok) throw new Error("HTTP " + res.status);
        return res.json();
      })
      .then(function (data) {
        var url = (data && data.url) || "";
        if (!url) throw new Error(t("preview-no-link", "no link"));
        var absolute = url.indexOf("http") === 0 ? url : window.location.origin + url;
        var copy = window.gbCopyText ? window.gbCopyText(absolute) : Promise.reject(new Error("copy"));
        return Promise.resolve(copy).then(function () {
          status(t("preview-link-copied", "Share link copied"), "ok");
        }).catch(function () {
          status(t("preview-link-manual", "Link ready — copy it manually"), "ok");
          if (window.GBToasts) window.GBToasts.show(t("preview-link-ready", "Link ready"), absolute, "warning");
        });
      })
      .catch(function (err) {
        status(t("preview-share-failed", "Share failed: {error}", { error: err.message }), "error");
      });
  }

  function openInTab() {
    if (!state.conversation || !state.path) return;
    var link = document.createElement("a");
    link.href = fileUrl(state.conversation, state.path);
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.style.display = "none";
    document.body.appendChild(link);
    link.click();
    link.remove();
  }

  N.bytesToBase64 = bytesToBase64;
  N.saveToDrive = saveToDrive;
  N.shareFile = shareFile;
  N.openInTab = openInTab;
})(window, document);
