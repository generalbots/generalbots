"use strict";
(function (window) {
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  var CSS_ID = "gb-collab-versions-css";
  var panel = null;
  var listEl = null;
  var state = { resourceType: null, resourceId: null, title: "Version history", onRestore: null };

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      "#gb-versions-panel{position:fixed;top:0;right:0;bottom:0;width:360px;max-width:92vw;",
      "background:var(--id-surface-solid);border-left:1px solid var(--id-line);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:var(--id-shadow-float);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:var(--id-font-sans);}",
      "#gb-versions-panel.gbv-open{transform:translateX(0);}",
      "#gb-versions-panel .gbv-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-line);background:var(--id-fill);}",
      "#gb-versions-panel .gbv-title{flex:1;color:var(--id-ink);font-size:14px;font-weight:600;",
      "overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}",
      "#gb-versions-panel .gbv-close{background:none;border:none;color:var(--id-muted);font-size:20px;",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-versions-panel .gbv-close:hover{color:var(--id-ink);}",
      "#gb-versions-panel .gbv-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:8px;}",
      "#gb-versions-panel .gbv-empty,#gb-versions-panel .gbv-loading,#gb-versions-panel .gbv-error{",
      "color:var(--id-muted);font-size:13px;text-align:center;padding:24px 8px;}",
      "#gb-versions-panel .gbv-error{color:var(--id-danger-text);}",
      "#gb-versions-panel .gbv-item{background:var(--id-fill);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);padding:10px 12px;}",
      "#gb-versions-panel .gbv-item.gbv-current{border-color:var(--id-accent);}",
      "#gb-versions-panel .gbv-name{color:var(--id-ink);font-weight:600;font-size:13px;margin-bottom:2px;}",
      "#gb-versions-panel .gbv-meta{color:var(--id-muted);font-size:11.5px;line-height:1.5;}",
      "#gb-versions-panel .gbv-who{color:var(--id-text);}",
      "#gb-versions-panel .gbv-hash{color:var(--id-muted);font-size:10px;font-family:var(--id-font-mono);display:block;margin-top:2px;}",
      "#gb-versions-panel .gbv-actions{display:flex;gap:6px;margin-top:8px;}",
      "#gb-versions-panel .gbv-btn{background:var(--id-fill);border:1px solid var(--id-line);color:var(--id-text);border-radius:var(--id-radius-sm);",
      "padding:4px 10px;font-size:12px;cursor:pointer;}",
      "#gb-versions-panel .gbv-btn:hover{background:var(--id-hover-bg);}",
      "#gb-versions-panel .gbv-btn.gbv-primary{background:var(--id-accent);border-color:var(--id-accent);color:var(--id-on-accent);}",
      "#gb-versions-panel .gbv-btn.gbv-primary:hover{background:var(--id-accent-hover);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  // #3055 — standalone Slides and desktop both need the double-submit token
  // on version snapshots/restores (POST /api/collab/versions); the shared
  // session may lack the interceptor when the page is opened directly.
  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var fromSecurity = window.GBSecurity.getCsrfToken();
        if (fromSecurity) return fromSecurity;
      }
    } catch (_) { /* fall back to the readable cookie */ }
    var best = null, bestIssued = -1, parts;
    try { parts = String(document.cookie || "").split(";"); } catch (_) { return ""; }
    for (var i = 0; i < parts.length; i++) {
      var item = parts[i].trim();
      if (item.indexOf("csrf_token=") !== 0) continue;
      var value = item.substring("csrf_token=".length);
      var issued = parseInt(value.split(".")[1], 10);
      if (!isFinite(issued)) issued = 0;
      if (issued >= bestIssued) { bestIssued = issued; best = value; }
    }
    if (!best) return "";
    try { return decodeURIComponent(best); } catch (_) { return best; }
  }

  function authHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    var token = csrfToken();
    if (token && !Object.keys(headers).some(function (key) {
      return key.toLowerCase() === "x-csrf-token";
    })) headers["X-CSRF-Token"] = token;
    return headers;
  }

  function api(endpoint, options) {
    var opts = Object.assign({}, options || {});
    opts.headers = authHeaders(opts.headers);
    opts.credentials = "same-origin";
    opts.mode = "same-origin";
    var request = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch(endpoint, opts)
      : fetch(endpoint, opts);
    return request
      .then(function (res) {
        return res.json().catch(function () { return { error: res.statusText }; })
          .then(function (body) {
            if (!res.ok) throw new Error(body.error ||
              T("versions-request-failed", "Request failed (" + res.status + ")", { status: res.status }));
            return body;
          });
      });
  }

  function timeFmt(iso) {
    try { return gbFormatDateTime(new Date(iso)); } catch (_) { return iso; }
  }

  function sizeFmt(bytes) {
    if (bytes < 1024) return bytes + " B";
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
    return (bytes / (1024 * 1024)).toFixed(1) + " MB";
  }

  function build() {
    ensureCss();
    if (panel && panel.parentNode) return panel;
    panel = document.createElement("div");
    panel.id = "gb-versions-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", T("versions-title", "Version history"));
    panel.innerHTML =
      '<div class="gbv-header">' +
      '<span class="gbv-title">' + esc(state.title) + '</span>' +
      '<button class="gbv-close" title="' + esc(T("action-close", "Close")) + '">×</button>' +
      '</div>' +
      '<div class="gbv-list"></div>';
    document.body.appendChild(panel);
    listEl = panel.querySelector(".gbv-list");
    panel.querySelector(".gbv-close").addEventListener("click", close);
    return panel;
  }

  function load() {
    listEl.innerHTML = '<div class="gbv-loading">' + esc(T("versions-loading", "Loading…")) + '</div>';
    api("/api/collab/versions?resource_type=" + encodeURIComponent(state.resourceType) +
        "&resource_id=" + encodeURIComponent(state.resourceId) + "&limit=100")
      .then(function (items) {
        if (!items.length) {
          listEl.innerHTML = '<div class="gbv-empty">' +
            esc(T("versions-empty", "No versions yet — the first save creates one.")) + '</div>';
          return;
        }
        var html = items.map(function (v, i) {
          var isCurrent = i === 0;
          var n = items.length - i;
          var label = v.name ? esc(v.name) : esc(T("versions-version-n", "Version " + n, { n: n }));
          var currentTag = isCurrent ? '<span style="color:var(--id-accent-text);font-size:11px;font-weight:600;"> ' +
            esc(T("versions-current-tag", "(current)")) + '</span>' : "";
          return '<div class="gbv-item' + (isCurrent ? " gbv-current" : "") + '">' +
            '<div class="gbv-name">' + label + currentTag + '</div>' +
            '<div class="gbv-meta"><span class="gbv-who">' + esc(v.actor_name || v.actor_id) + '</span> · ' +
            esc(timeFmt(v.created_at)) + ' · ' + sizeFmt(v.size) + '</div>' +
            '<span class="gbv-hash">#' + esc(v.content_hash.slice(0, 12)) + '</span>' +
            '<div class="gbv-actions">' +
            '<button class="gbv-btn" data-act="name" data-id="' + esc(v.id) + '">' +
              esc(T("versions-name", "Name…")) + '</button>' +
            (isCurrent ? "" : '<button class="gbv-btn gbv-primary" data-act="restore" data-id="' +
              esc(v.id) + '">' + esc(T("action-restore", "Restore")) + '</button>') +
            '</div>' +
            '</div>';
        }).join("");
        listEl.innerHTML = html;
        listEl.querySelectorAll("[data-act]").forEach(function (btn) {
          btn.addEventListener("click", function () {
            var act = btn.getAttribute("data-act");
            var id = btn.getAttribute("data-id");
            if (act === "restore") doRestore(id);
            else if (act === "name") doName(id, btn);
          });
        });
      })
      .catch(function (e) {
        listEl.innerHTML = '<div class="gbv-error">' + esc(e.message) + '</div>';
      });
  }

  function sanitizeRestoredContent(content) {
    var value = String(content === null || content === undefined ? "" : content);
    if (!/^\s*</.test(value)) return content;
    if (typeof window.docsSanitizeHtml === "function") return window.docsSanitizeHtml(value);
    if (window.DocsSanitize && typeof window.DocsSanitize.sanitize === "function") {
      return window.DocsSanitize.sanitize(value);
    }
    return value;
  }

  async function doRestore(id) {
    var restore = function () {
      api("/api/collab/versions/" + encodeURIComponent(id) + "/restore", { method: "POST" })
        .then(function (detail) {
          if (typeof state.onRestore === "function") state.onRestore(sanitizeRestoredContent(detail.content));
          load();
        })
        .catch(function (e) {
          notifyError(T("versions-restore-failed", "Restore failed: " + e.message, { error: e.message }));
        });
    };
    if (window.WindowManager && window.WindowManager.confirmFloating) {
      window.WindowManager.confirmFloating(
        T("versions-restore-dialog-title", "Restore version"),
        T("versions-restore-confirm",
          "Restore this version? A new current version will be created — nothing is lost."),
        restore,
        null,
        T("action-restore", "Restore")
      );
    } else if (await (window.GBModal || { confirm: confirm }).confirm(T("versions-restore-confirm",
      "Restore this version? A new current version will be created — nothing is lost."))) {
      restore();
    }
  }

  function notifyError(msg) {
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(T("versions-title", "Version history"), msg, "error");
    } else {
      console.error(msg);
    }
  }

  async function doName(id, btn) {
    var done = function (name) {
      if (name === null || name === undefined) return;
      name = String(name).trim();
      if (!name) return;
      api("/api/collab/versions/" + encodeURIComponent(id) + "/name", {
        method: "POST",
        body: JSON.stringify({ name: name })
      })
        .then(function () { load(); })
        .catch(function (e) {
          notifyError(T("versions-rename-failed", "Rename failed: " + e.message, { error: e.message }));
        });
    };
    if (window.WindowManager && window.WindowManager.promptFloating) {
      window.WindowManager.promptFloating(
        T("versions-name-dialog-title", "Name version"),
        T("versions-name-prompt", 'Name this version (e.g. "v2 — approved"):'),
        "",
        done
      );
    } else {
      done(await (window.GBModal || { prompt: prompt }).prompt(
        T("versions-name-prompt", 'Name this version (e.g. "v2 — approved"):'), ""));
    }
  }

  function open(opts) {
    state.resourceType = opts.resourceType;
    state.resourceId = opts.resourceId;
    state.title = opts.title || T("versions-title", "Version history");
    state.onRestore = opts.onRestore || null;
    var p = build();
    p.querySelector(".gbv-title").textContent = state.title;
    p.classList.add("gbv-open");
    load();
  }

  function close() {
    if (panel) panel.classList.remove("gbv-open");
  }

  function snapshot(opts) {
    return api("/api/collab/versions", {
      method: "POST",
      body: JSON.stringify({
        resource_type: opts.resourceType,
        resource_id: opts.resourceId,
        content: opts.content,
        name: opts.name || ""
      })
    });
  }

  window.GBCollabVersions = { open: open, close: close, snapshot: snapshot };
})(window);
