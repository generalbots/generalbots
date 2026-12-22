"use strict";

(function () {
  var API = "/api/drive/sync";
  var jobs = [];
  var dialog = null;
  var poll = null;
  var revision = 0;
  var dialogOwner = null;
  var refreshId = 0;

  function owner() {
    return JSON.stringify([revision, window.GBSession?.credentialVersion?.(),
      window.__GB_SESSION__?.user_id, window.GBSessionIsolation?.currentScope?.()]);
  }

  /* #3671 — the sync poller belongs to the exact Drive window instance. */
  function driveSyncInstance() {
    var scope = el("drive-sync-btn");
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
      return window.GBAppLifecycle.instanceId(scope) || "drive";
    }
    return "drive";
  }

  function stopPolling() {
    if (poll) {
      clearInterval(poll);
      poll = null;
    }
  }

  function disposeSync() {
    revision++;
    refreshId++;
    jobs = [];
    dialogOwner = null;
    setState("idle");
    stopPolling();
    if (dialog && dialog.parentNode) dialog.parentNode.removeChild(dialog);
    dialog = null;
  }

  window.addEventListener("gb:session:cleared", disposeSync);
  window.addEventListener("gb:auth:logout", disposeSync);
  window.addEventListener("gb:session:ready", function () {
    if (dialog && dialogOwner !== owner()) disposeSync();
  });

  function esc(value) {
    var d = document.createElement("div");
    d.textContent = value == null ? "" : String(value);
    // Paths and identifiers also appear in quoted title and data attributes.
    return d.innerHTML.replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function el(id) {
    return document.getElementById(id);
  }

  function api(path, options) {
    options = options || {};
    var headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    options.headers = headers;
    options.mode = "same-origin";
    options.credentials = "same-origin";
    options.cache = "no-store";
    options.redirect = "error";
    var request = window.GBSession?.fetch
      ? window.GBSession.fetch(API + path, options) : fetch(API + path, options);
    return request.then(function (response) {
      return response
        .json()
        .catch(function () { return { success: false, error: "HTTP " + response.status }; })
        .then(function (body) {
          if (!response.ok || body.success === false) {
            throw new Error((body && body.error) || "HTTP " + response.status);
          }
          return body;
        });
    });
  }

  function build() {
    if (dialog) return dialog;
    dialog = document.createElement("div");
    dialog.id = "drive-sync-modal";
    dialog.className = "drive-sync-modal hidden";
    dialog.innerHTML =
      '<div class="drive-sync-overlay" data-close="1"></div>' +
      '<div class="drive-sync-dialog" role="dialog" aria-modal="true" aria-labelledby="drive-sync-title">' +
      '<header><h2 id="drive-sync-title">Local sync</h2>' +
      '<span class="drive-sync-state" id="drive-sync-state" role="status" aria-live="polite" aria-atomic="true">idle</span>' +
      '<button type="button" class="drive-sync-x" data-close="1" aria-label="Close" data-i18n-aria-label="action-close">&times;</button></header>' +
      '<div class="drive-sync-body">' +
      '<p class="drive-sync-hint">Mirror a local folder with a Drive folder using rsync. The server runs the schedule; every job can also run on demand.</p>' +
      '<div class="drive-sync-jobs" id="drive-sync-jobs"></div>' +
      '<form class="drive-sync-form" id="drive-sync-form">' +
      '<div class="drive-sync-grid">' +
      '<label>Name<input type="text" id="drive-sync-name" placeholder="Photos" required></label>' +
      '<label>Local folder<input type="text" id="drive-sync-local" placeholder="/home/me/Pictures" required></label>' +
      '<label>Drive folder<input type="text" id="drive-sync-drive" placeholder="/home/me/GeneralBots/Drive/Photos" required></label>' +
      '<label>Direction<select id="drive-sync-direction"><option value="push">Local to Drive</option><option value="pull">Drive to local</option><option value="two-way">Two-way</option></select></label>' +
      '<label>Every (minutes)<input type="number" id="drive-sync-interval" min="0" step="5" value="0"></label>' +
      '</div>' +
      '<div class="drive-sync-actions"><button type="submit" class="drive-sync-primary">Create job</button>' +
      '<span class="drive-sync-err" id="drive-sync-err" role="alert"></span></div>' +
      '</form>' +
      '</div></div>';
    document.body.appendChild(dialog);
    dialog.addEventListener("click", function (event) {
      if (event.target.getAttribute("data-close")) close();
    });
    el("drive-sync-form").addEventListener("submit", onCreate);
    return dialog;
  }

  function stateLabel(job) {
    if (!job.enabled) return "paused";
    if (job.last_status === "syncing") return "syncing";
    if (job.last_status === "error") return "error";
    if (job.last_status === "conflict") return "conflict";
    if (job.last_status === "ok") return "ok";
    return "idle";
  }

  function renderJobs() {
    var host = el("drive-sync-jobs");
    if (!host) return;
    if (!jobs.length) {
      host.innerHTML = '<p class="drive-sync-empty" data-i18n="drive-state-no-sync-jobs-yet-add-one-below-to-mirror-a-f"></p>';
      return;
    }
    host.innerHTML = jobs
      .map(function (job) {
        var state = stateLabel(job);
        var schedule = job.interval_minutes > 0 ? "every " + job.interval_minutes + " min" : "manual";
        var conflicts = (job.conflicts || [])
          .map(function (conflict) {
            return (
              '<li class="drive-sync-conflict"><span title="' + esc(conflict.detail) + '">' + esc(conflict.path) + "</span>" +
              '<button type="button" data-conflict="' + esc(job.id) + '" data-path="' + esc(conflict.path) + '" data-resolution="local">keep local</button>' +
              '<button type="button" data-conflict="' + esc(job.id) + '" data-path="' + esc(conflict.path) + '" data-resolution="remote">keep Drive</button>' +
              '<button type="button" data-conflict="' + esc(job.id) + '" data-path="' + esc(conflict.path) + '" data-resolution="both">keep both</button></li>'
            );
          })
          .join("");
        return (
          '<article class="drive-sync-job" data-id="' + esc(job.id) + '">' +
          '<div class="drive-sync-job-head"><strong>' + esc(job.name) + "</strong>" +
          '<span class="drive-sync-badge is-' + state + '">' + state + "</span>" +
          '<span class="drive-sync-schedule">' + esc(schedule) + "</span></div>" +
          '<div class="drive-sync-paths"><code>' + esc(job.local_path) + "</code> → <code>" + esc(job.drive_path) + "</code></div>" +
          '<div class="drive-sync-meta">' +
          (job.last_run ? "last run " + esc(gbFormatDateTime(new Date(job.last_run))) : "never ran") +
          (job.last_duration_ms != null ? " · " + esc(job.last_duration_ms) + " ms" : "") +
          (job.last_summary ? " · " + esc(job.last_summary) : "") +
          "</div>" +
          (job.last_error ? '<div class="drive-sync-error" role="alert">' + esc(job.last_error) + "</div>" : "") +
          (conflicts ? '<ul class="drive-sync-conflicts">' + conflicts + "</ul>" : "") +
          '<div class="drive-sync-job-actions">' +
          '<button type="button" data-run="' + esc(job.id) + '">Sync now</button>' +
          '<button type="button" data-toggle="' + esc(job.id) + '" data-enabled="' + (job.enabled ? "1" : "0") + '">' + (job.enabled ? "Pause" : "Resume") + "</button>" +
          '<button type="button" data-delete="' + esc(job.id) + '">Delete</button>' +
          "</div></article>"
        );
      })
      .join("");
    host.querySelectorAll("[data-run]").forEach(function (button) {
      button.addEventListener("click", function () { runJob(button.getAttribute("data-run")); });
    });
    host.querySelectorAll("[data-toggle]").forEach(function (button) {
      button.addEventListener("click", function () {
        toggleJob(button.getAttribute("data-toggle"), button.getAttribute("data-enabled") !== "1");
      });
    });
    host.querySelectorAll("[data-delete]").forEach(function (button) {
      button.addEventListener("click", function () { deleteJob(button.getAttribute("data-delete")); });
    });
    host.querySelectorAll("[data-conflict]").forEach(function (button) {
      button.addEventListener("click", function () {
        resolveConflict(
          button.getAttribute("data-conflict"),
          button.getAttribute("data-path"),
          button.getAttribute("data-resolution")
        );
      });
    });
  }

  function setError(message) {
    var box = el("drive-sync-err");
    if (box) box.textContent = message || "";
  }

  function setState(state) {
    var chip = el("drive-sync-status");
    if (chip) {
      chip.hidden = !state || state === "idle";
      chip.textContent = state === "conflict" ? "sync conflicts" : state === "error" ? "sync error" : state === "syncing" ? "syncing" : "";
      chip.className = "drive-sync-chip is-" + (state || "idle");
      chip.title = state === "conflict" ? "Some files changed on both sides — open Local sync" : "Local sync status";
    }
  }

  async function refresh() {
    var active = owner();
    if (dialog && dialogOwner !== active) { disposeSync(); return; }
    var request = ++refreshId;
    try {
      var body = await api("/jobs");
      if (active !== owner() || request !== refreshId) return;
      jobs = Array.isArray(body.jobs) ? body.jobs : [];
      renderJobs();
      var status = await api("/status");
      if (active !== owner() || request !== refreshId) return;
      setState(status.state);
      var label = el("drive-sync-state");
      if (label) label.textContent = status.state || "idle";
    } catch (error) {
      if (active !== owner() || request !== refreshId) return;
      setError(error.message);
      setState("error");
    }
  }

  async function change(path, payload, done) {
    var active = owner();
    if (!dialog || active !== dialogOwner) { disposeSync(); return; }
    setError("");
    refreshId++;
    try {
      await api(path, payload === null
        ? { method: "DELETE" }
        : { method: "POST", body: JSON.stringify(payload) });
      if (active !== owner()) return;
      if (done) done();
    } catch (error) {
      if (active !== owner()) return;
      setError(error.message);
    }
    return refresh();
  }

  function onCreate(event) {
    event.preventDefault();
    change("/jobs", {
      name: el("drive-sync-name").value.trim(),
      local_path: el("drive-sync-local").value.trim(),
      drive_path: el("drive-sync-drive").value.trim(),
      direction: el("drive-sync-direction").value,
      interval_minutes: parseInt(el("drive-sync-interval").value, 10) || 0,
      enabled: true
    }, function () { el("drive-sync-name").value = ""; });
  }

  function runJob(id) {
    setState("syncing");
    change("/jobs/" + encodeURIComponent(id) + "/run", {});
  }

  function toggleJob(id, enabled) {
    var job = jobs.find(function (item) { return item.id === id; });
    if (!job) return;
    change("/jobs/" + encodeURIComponent(id), {
      name: job.name,
      local_path: job.local_path,
      drive_path: job.drive_path,
      direction: job.direction,
      interval_minutes: job.interval_minutes,
      enabled: enabled
    });
  }

  function deleteJob(id) {
    change("/jobs/" + encodeURIComponent(id), null);
  }

  function resolveConflict(id, path, resolution) {
    change("/jobs/" + encodeURIComponent(id) + "/resolve", { path: path, resolution: resolution });
  }

  function open() {
    if (dialog && dialogOwner !== owner()) disposeSync();
    dialogOwner = owner();
    build();
    dialog.classList.remove("hidden");
    refresh();
    stopPolling();
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(driveSyncInstance(), disposeSync);
    }
    poll = setInterval(function () { if (dialog && !dialog.classList.contains("hidden")) refresh(); }, 4000);
  }

  function close() {
    if (dialog) dialog.classList.add("hidden");
    stopPolling();
  }

  function init() {
    var button = el("drive-sync-btn");
    if (button && button.getAttribute("data-wired") !== "1") {
      button.setAttribute("data-wired", "1");
      button.addEventListener("click", open);
    }
    if (!window.GBDriveSync) window.GBDriveSync = {};
    window.GBDriveSync.open = open;
    window.GBDriveSync.close = close;
    window.GBDriveSync.refresh = refresh;
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(driveSyncInstance(), disposeSync);
    }
    var panel = (location.search.match(/[?&]panel=([^&]+)/) || [])[1];
    if (panel === "sync") open();
    var active = owner();
    var initial = refreshId;
    api("/status").then(function (status) {
      if (active === owner() && initial === refreshId) setState(status.state);
    }).catch(function (err) {
      console.debug("[gb-drive] Sync status fetch failed:", err);
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
