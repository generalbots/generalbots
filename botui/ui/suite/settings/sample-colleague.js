/* Sample workday colleague sign-in and workspace (#4244).
 * Uses only the isolated gbs_ run-bound token; the password is never stored.
 */
"use strict";
(function (window, document) {
  var API = "/api/settings/sample";
  var TOKEN_KEY = "gb-sample-colleague-token";
  var TOKEN_RUN_KEY = "gb-sample-colleague-run";
  var state = { token: null, runId: null, run: null, records: [], drive: null, source: null, role: "" };

  function byId(id) { return document.getElementById(id); }
  function t(key, fallback) {
    if (typeof window.gbT === "function") {
      try { return window.gbT(key, fallback); } catch (_) { return fallback; }
    }
    return fallback;
  }
  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch];
    });
  }
  function setError(message) {
    var node = byId("workspace-error") || byId("sign-in-error");
    if (node) { node.textContent = message || ""; node.classList.toggle("hidden", !message); }
  }
  function setStatus(id, message) {
    var node = byId(id);
    if (node) node.textContent = message || "";
  }
  function headers() {
    var out = { "Accept": "application/json", "X-Locale": currentLocale() };
    if (state.token) out.Authorization = "Bearer " + state.token;
    return out;
  }
  function currentLocale() {
    try { if (window.i18n && typeof window.i18n.getLocale === "function") return window.i18n.getLocale(); } catch (_) {}
    try { if (window.localStorage) return window.localStorage.getItem("gb-locale") || "en"; } catch (_) {}
    return "en";
  }
  function request(method, url, body) {
    var options = { method: method, credentials: "same-origin", cache: "no-store", headers: headers() };
    if (body !== undefined) {
      options.headers["Content-Type"] = "application/json";
      options.body = JSON.stringify(body);
    }
    return Promise.resolve(window.fetch(url, options)).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        if (text) { try { data = JSON.parse(text); } catch (_) { data = { detail: text }; } }
        return { ok: response.ok, status: response.status, body: data };
      });
    });
  }
  function randomKey() {
    try { if (window.crypto && typeof window.crypto.randomUUID === "function") return window.crypto.randomUUID(); } catch (_) {}
    return "k" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
  }
  function runBase() { return API + "/runs/" + encodeURIComponent(state.runId); }

  function renderDrive() {
    var host = byId("workspace-drive");
    if (!host) return;
    var drive = state.drive || {};
    if (drive.enabled === false) {
      var disabledHtml = '<h2>' + esc(t("sample-app-drive", "Drive")) + '</h2><p class="muted">' + esc(t("sample-colleague-collaboration-disabled", "Collaboration is not enabled in this run.")) + '</p>';
      host.innerHTML = disabledHtml;
      return;
    }
    var files = Array.isArray(drive.files) ? drive.files : [];
    var html = '<h2>Drive working copies</h2><div class="row">' + (drive.folders || []).map(function (folder) {
      return '<span class="badge">' + esc(folder) + '</span>';
    }).join("") + '</div>';
    files.forEach(function (file) {
      var isWorkbook = /\.xlsx$/i.test(file.filename || file.path || "");
      html += '<div class="item"><div class="row"><strong>' + esc(file.path) + '</strong><span class="muted">v' + esc(file.version) + ' · ' + esc(file.size) + ' bytes</span>' +
        '<button type="button" data-download="' + esc(file.path) + '">Download</button></div>';
      if (isWorkbook) {
        html += '<div class="row"><label>Checked cell<input data-cell-file="' + esc(file.path) + '" value="E8" size="5" /></label>' +
          '<label>New value<input data-cell-value="' + esc(file.path) + '" type="number" min="0" step="1" value="13" /></label>' +
          '<button type="button" data-cell-update="' + esc(file.path) + '">Save cell</button></div>';
      }
      html += '</div>';
    });
    host.innerHTML = html;
  }

  function recordActionButtons(record) {
    var payload = record.payload || {};
    var status = String(payload.status || "");
    var role = state.role;
    var actions = [];
    if (record.app_id === "approvals" || record.record_type === "approvals.request") {
      if (status === "pending" && role === "review") {
        actions.push('<button type="button" data-transition="approve" data-key="' + esc(record.key) + '">Approve</button>');
        actions.push('<button type="button" data-transition="return" data-key="' + esc(record.key) + '">Return for correction</button>');
      }
      if (status === "returned" && role === "learner") {
        actions.push('<button type="button" data-transition="resubmit" data-key="' + esc(record.key) + '">Resubmit</button>');
      }
    }
    if (record.app_id === "tasks" && status !== "done" && status !== "completed") {
      actions.push('<button type="button" data-transition="complete" data-key="' + esc(record.key) + '">Complete</button>');
    }
    if (record.app_id === "mail" || record.app_id === "chat") {
      actions.push('<button type="button" data-transition="reply" data-key="' + esc(record.key) + '">Reply</button>');
    }
    return actions.join("");
  }

  function renderRecords() {
    var host = byId("workspace-records");
    if (!host) return;
    var records = Array.isArray(state.records) ? state.records : [];
    var priority = records.filter(function (record) {
      return ["mail", "tasks", "approvals", "sheet", "calendar", "analytics"].indexOf(record.app_id) !== -1;
    });
    var shown = priority.length ? priority : records.slice(0, 30);
    var html = '<h2>Workday records (' + esc(records.length) + ')</h2>';
    shown.forEach(function (record) {
      var payload = record.payload || {};
      var title = payload.title || payload.subject || record.key;
      var body = payload.body || payload.description || payload.summary || "";
      var status = payload.status || payload.folder || "";
      var history = Array.isArray(payload.history) ? payload.history : [];
      html += '<div class="item" data-record-key="' + esc(record.key) + '"><div class="row"><span class="badge">' + esc(record.app_id) + '</span><strong>' + esc(title) + '</strong>' +
        (status ? '<span class="badge">' + esc(status) + '</span>' : '') + '<span class="muted">' + esc(record.key) + '</span></div>' +
        (body ? '<p>' + esc(String(body).slice(0, 700)) + '</p>' : '') +
        (history.length ? '<pre>' + esc(JSON.stringify(history, null, 2)) + '</pre>' : '') +
        (record.app_id === "sheet" && payload.totals ? '<p class="muted">Checked ' + esc(payload.totals.checked) + ' / ' + esc(payload.totals.planned) + ' · pending ' + esc(payload.totals.pending) + '</p>' : '') +
        '<div class="row">' + recordActionButtons(record) + '</div></div>';
    });
    host.innerHTML = html;
  }

  function renderWorkspace() {
    var run = state.run;
    if (!run) return;
    byId("sign-in-card").classList.add("hidden");
    byId("workspace-card").classList.remove("hidden");
    byId("workspace-title").textContent = (run.company || run.template || "Sample workday");
    byId("workspace-role").textContent = state.role;
    byId("workspace-summary").textContent = [
      run.case_id || "", run.locale_label || run.locale || "",
      "revision " + (run.revision || 0), "status " + (run.status || "")
    ].filter(Boolean).join(" · ");
    renderDrive();
    renderRecords();
  }

  function refresh() {
    if (!state.token || !state.runId) return Promise.resolve();
    return request("GET", runBase() + "/status").then(function (result) {
      if (!result.ok) {
        if (result.status === 401 || result.status === 403) signOut();
        else setError("Could not load the training workspace.");
        return;
      }
      state.run = result.body.run || result.body;
      state.role = result.body.role || (result.body.run && result.body.run.role) || state.role;
      return Promise.all([
        request("GET", runBase() + "/drive"),
        request("GET", runBase() + "/records")
      ]).then(function (responses) {
        if (responses[0] && responses[0].ok) state.drive = responses[0].body;
        if (responses[1] && responses[1].ok) {
          state.records = responses[1].body.records || [];
          if (responses[1].body.role) state.role = responses[1].body.role;
        }
        setError("");
        renderWorkspace();
        startEvents();
      });
    }).catch(function () { setError("Could not reach the training workspace."); });
  }

  function startEvents() {
    if (state.source) { try { state.source.close(); } catch (_) {} state.source = null; }
    if (!state.token || !state.runId || typeof window.EventSource !== "function") return;
    var url = runBase() + "/events?access_token=" + encodeURIComponent(state.token);
    try {
      state.source = new window.EventSource(url);
      var handler = function () { refresh(); };
      state.source.addEventListener("sample", handler);
      state.source.onmessage = handler;
    } catch (_) {}
  }

  function signIn() {
    var email = (byId("sign-in-email").value || "").trim();
    var password = byId("sign-in-password").value || "";
    var requestedRun = (byId("run-id").value || "").trim();
    if (!email || !password) {
      setError("Enter the training email and password.");
      return;
    }
    setStatus("sign-in-status", "Signing in…");
    byId("sign-in-password").value = "";
    request("POST", API + "/sign-in", { email: email, password: password }).then(function (result) {
      if (!result.ok || !result.body.token) {
        setError(result.body && result.body.error === "credential_expired"
          ? "This credential expired or was revoked. Ask the run owner for a fresh one."
          : "Invalid training email or password.");
        setStatus("sign-in-status", "");
        return;
      }
      if (requestedRun && result.body.run_id && requestedRun !== result.body.run_id) {
        setError("This credential belongs to a different training run.");
        setStatus("sign-in-status", "");
        return;
      }
      state.token = result.body.token;
      state.runId = result.body.run_id;
      state.role = result.body.role || "";
      try { window.sessionStorage.setItem(TOKEN_KEY, state.token); window.sessionStorage.setItem(TOKEN_RUN_KEY, state.runId); } catch (_) {}
      setError("");
      setStatus("sign-in-status", "");
      refresh();
    }).catch(function () { setError("Could not reach the training sign-in service."); });
  }

  function signOut() {
    if (state.source) { try { state.source.close(); } catch (_) {} state.source = null; }
    state.token = null; state.runId = null; state.run = null; state.records = []; state.drive = null;
    try { window.sessionStorage.removeItem(TOKEN_KEY); window.sessionStorage.removeItem(TOKEN_RUN_KEY); } catch (_) {}
    byId("workspace-card").classList.add("hidden");
    byId("sign-in-card").classList.remove("hidden");
    setStatus("sign-in-status", "Signed out.");
  }

  function transition(key, action) {
    var comment = "";
    if (action === "return" || action === "reply") {
      try { comment = window.prompt(action === "return" ? "Reason for returning" : "Reply message", "") || ""; } catch (_) { comment = ""; }
    }
    request("POST", runBase() + "/records/" + encodeURIComponent(key) + "/transition", { action: action, comment: comment })
      .then(function (result) {
        if (!result.ok) {
          setError(result.body && result.body.message ? result.body.message : "That action could not be completed.");
          return;
        }
        setError("");
        setStatus("workspace-status", result.body.duplicate ? "Already recorded." : "Saved.");
        refresh();
      });
  }

  function updateCell(path, cell, value) {
    request("POST", runBase() + "/drive/update", { path: path, cell: cell, value: Number(value) })
      .then(function (result) {
        if (!result.ok) {
          setError(result.body && result.body.message ? result.body.message : "The workbook update failed.");
          return;
        }
        setError("");
        setStatus("workspace-status", "Workbook saved.");
        refresh();
      });
  }

  function download(path) {
    request("GET", runBase() + "/drive/content?path=" + encodeURIComponent(path)).then(function (result) {
      if (!result.ok || !result.body.content_base64) return;
      var binary = window.atob(result.body.content_base64);
      var bytes = new Uint8Array(binary.length);
      for (var i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      var blob = new Blob([bytes], { type: result.body.mime_type || "application/octet-stream" });
      var href = URL.createObjectURL(blob);
      var anchor = document.createElement("a");
      anchor.href = href;
      anchor.download = result.body.filename || "sample-file";
      document.body.appendChild(anchor);
      anchor.click();
      document.body.removeChild(anchor);
      setTimeout(function () { URL.revokeObjectURL(href); }, 1500);
    });
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("#sign-in-btn")) { signIn(); return; }
    if (target.closest("#sign-out-btn")) { signOut(); return; }
    var transitionBtn = target.closest("[data-transition]");
    if (transitionBtn) { transition(transitionBtn.getAttribute("data-key"), transitionBtn.getAttribute("data-transition")); return; }
    var downloadBtn = target.closest("[data-download]");
    if (downloadBtn) { download(downloadBtn.getAttribute("data-download")); return; }
    var cellBtn = target.closest("[data-cell-update]");
    if (cellBtn) {
      var path = cellBtn.getAttribute("data-cell-update");
      var cellInput = document.querySelector('[data-cell-file="' + path.replace(/"/g, '\\"') + '"]');
      var valueInput = document.querySelector('[data-cell-value="' + path.replace(/"/g, '\\"') + '"]');
      updateCell(path, cellInput ? cellInput.value : "E8", valueInput ? valueInput.value : "13");
    }
  });

  function boot() {
    var params = new URLSearchParams(window.location.search || "");
    var run = params.get("run") || "";
    if (run) byId("run-id").value = run;
    try {
      state.token = window.sessionStorage.getItem(TOKEN_KEY) || null;
      state.runId = window.sessionStorage.getItem(TOKEN_RUN_KEY) || null;
    } catch (_) {}
    if (state.token && state.runId && (!run || run === state.runId)) {
      refresh();
    }
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window, document);
