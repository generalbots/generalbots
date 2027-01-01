/* #4237 — Cloud workspace migration controller for Private Cloud.
 *
 * Pure projection/action helpers are exported for offline tests. The DOM
 * controller only runs on /migrations or /cloud/migrations; it never builds
 * HTML from unescaped server strings and never assumes a total when the job
 * does not report one (progress is rendered indeterminate instead).
 */
(function (root, factory) {
  "use strict";
  var cloudMigrationsApi = factory(root);
  if (typeof module === "object" && module.exports) {
    module.exports = cloudMigrationsApi;
  }
  if (root && typeof root === "object") root.GBCloudMigrations = cloudMigrationsApi;
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  var PHASES = [
    "draft", "approved", "rehearsing", "rehearsal_failed", "rehearsed",
    "ready_for_cutover", "cutover_live", "accepted", "rolled_back", "decommissioned"
  ];

  var PHASE_LABELS = {
    draft: ["cloud-migrations-phase-draft", "Draft"],
    approved: ["cloud-migrations-phase-approved", "Approved"],
    rehearsing: ["cloud-migrations-phase-rehearsing", "Rehearsing"],
    rehearsal_failed: ["cloud-migrations-phase-rehearsal-failed", "Rehearsal failed"],
    rehearsed: ["cloud-migrations-phase-rehearsed", "Rehearsed"],
    ready_for_cutover: ["cloud-migrations-phase-ready-for-cutover", "Ready for cutover"],
    cutover_live: ["cloud-migrations-phase-cutover-live", "Cutover live"],
    accepted: ["cloud-migrations-phase-accepted", "Accepted"],
    rolled_back: ["cloud-migrations-phase-rolled-back", "Rolled back"],
    decommissioned: ["cloud-migrations-phase-decommissioned", "Decommissioned"]
  };

  var ACTION_LABELS = {
    approve_customer_owner: ["cloud-migrations-action-approve-owner", "Approve as customer owner"],
    approve_seller_transfer: ["cloud-migrations-action-approve-seller", "Approve seller transfer"],
    approve_cutover: ["cloud-migrations-action-approve-cutover", "Approve cutover"],
    approve_rollback: ["cloud-migrations-action-approve-rollback", "Approve rollback"],
    approve_decommission: ["cloud-migrations-action-approve-decommission", "Approve source removal"],
    set_window: ["cloud-migrations-action-window", "Set migration window"],
    set_backup: ["cloud-migrations-action-backup", "Record encrypted backup"],
    rehearse: ["cloud-migrations-action-rehearse", "Rehearse restore"],
    copy_snapshot: ["cloud-migrations-action-copy-snapshot", "Copy snapshot"],
    copy_delta: ["cloud-migrations-action-copy-delta", "Copy delta"],
    verify: ["cloud-migrations-action-verify", "Verify final sync"],
    freeze: ["cloud-migrations-action-freeze", "Freeze source writes"],
    cutover: ["cloud-migrations-action-cutover", "Switch cutover"],
    pause: ["cloud-migrations-action-pause", "Pause"],
    resume: ["cloud-migrations-action-resume", "Resume"],
    record_write: ["cloud-migrations-action-write", "Record destination write"],
    rollback_before_writes: ["cloud-migrations-action-rollback-routing", "Rollback routing"],
    rollback_after_writes: ["cloud-migrations-action-rollback-data", "Rollback with comparison"],
    accept: ["cloud-migrations-action-accept", "Verify access and accept"],
    decommission: ["cloud-migrations-action-decommission", "Remove retained source"],
    revise_manifest: ["cloud-migrations-action-revise", "Refresh inventory plan"]
  };

  function translator(opts) {
    if (opts && typeof opts.t === "function") return opts.t;
    if (root && typeof root.gbT === "function") {
      return function (key, fallback, params) { return root.gbT(key, fallback, params); };
    }
    return function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    };
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function phaseLabel(phase, opts) {
    var spec = PHASE_LABELS[String(phase || "").toLowerCase()] || ["", String(phase || "")];
    return translator(opts)(spec[0], spec[1]);
  }

  function actionLabel(action, opts) {
    var spec = ACTION_LABELS[action] || ["", action];
    return translator(opts)(spec[0], spec[1]);
  }

  function numberOrNull(value) {
    if (value === null || value === undefined || value === "") return null;
    var number = Number(value);
    return Number.isFinite(number) && number >= 0 ? number : null;
  }

  function progressFor(job) {
    if (!job || typeof job !== "object") return { total: null, verified: 0, indeterminate: true };
    var total = null;
    var review = job.review || {};
    if (review.item_counts && typeof review.item_counts === "object") {
      var sum = 0;
      var seen = false;
      Object.keys(review.item_counts).forEach(function (key) {
        var value = numberOrNull(review.item_counts[key]);
        if (value !== null) { sum += value; seen = true; }
      });
      if (seen && sum > 0) total = sum;
    }
    if (total === null && job.manifest && Array.isArray(job.manifest.items)) {
      total = job.manifest.items.length;
    }
    if (total === null) {
      return { total: null, verified: numberOrNull(job.verification && job.verification.verified_items) || 0, indeterminate: true };
    }
    var verified = numberOrNull(job.verification && job.verification.verified_items);
    if (verified === null) verified = 0;
    verified = Math.max(0, Math.min(verified, total));
    return { total: total, verified: verified, indeterminate: false };
  }

  function availableActions(job) {
    if (!job || typeof job !== "object") return [];
    var phase = String(job.phase || "draft");
    if (phase === "decommissioned") return [];
    if (job.paused) return ["resume"];
    var review = job.review || {};
    var actions = [];
    function add(action) { if (actions.indexOf(action) < 0) actions.push(action); }
    if (phase === "draft" || phase === "approved") {
      add("approve_customer_owner");
      if (review.seller_transfer_required) add("approve_seller_transfer");
      add("set_window");
      add("set_backup");
      add("rehearse");
      add("revise_manifest");
      if (phase === "approved") add("approve_cutover");
    } else if (phase === "rehearsing" || phase === "rehearsal_failed") {
      add("set_backup");
      add("rehearse");
      add("revise_manifest");
    } else if (phase === "rehearsed") {
      add("copy_snapshot");
      add("copy_delta");
      add("verify");
      add("revise_manifest");
    } else if (phase === "ready_for_cutover") {
      add("verify");
      add("freeze");
      add("cutover");
    } else if (phase === "cutover_live") {
      add("record_write");
      if (Array.isArray(job.destination_writes) && job.destination_writes.length) {
        add("rollback_after_writes");
        add("approve_rollback");
      } else {
        add("rollback_before_writes");
      }
      add("accept");
    } else if (phase === "accepted") {
      add("record_write");
      if (Array.isArray(job.destination_writes) && job.destination_writes.length) {
        add("rollback_after_writes");
        add("approve_rollback");
      } else {
        add("rollback_before_writes");
      }
      add("approve_decommission");
      add("decommission");
    } else if (phase === "rolled_back") {
      add("revise_manifest");
    }
    if (["draft", "approved", "rehearsing", "rehearsal_failed", "rehearsed", "ready_for_cutover", "cutover_live", "accepted"].indexOf(phase) >= 0) {
      add("pause");
    }
    return actions;
  }

  function nowIso() { return new Date().toISOString(); }

  function defaultChecks(job) {
    var manifest = (job && job.manifest) || {};
    var items = Array.isArray(manifest.items) ? manifest.items : [];
    var contentHashes = {};
    items.forEach(function (item) {
      if (item && item.key) contentHashes[item.key] = item.digest || "";
    });
    return {
      critical_counts: Object.assign({}, manifest.counts || {}),
      content_hashes: contentHashes,
      access_checks_passed: false,
      permissions_verified: false,
      routes_checked: false,
      dns_ready: false,
      links_rewritten: false,
      integrations_rebound: false,
      worker_ownership_moved: false,
      synthetic_bot_ok: false,
      duplicate_jobs_disabled: false
    };
  }

  function defaultComparison(job) {
    var manifest = (job && job.manifest) || {};
    var items = Array.isArray(manifest.items) ? manifest.items : [];
    var records = {};
    items.forEach(function (item) {
      if (item && item.key) records[item.key] = item.digest || "";
    });
    var expected = Object.keys(records).length;
    var observation = "00000000-0000-4000-8000-000000000000";
    if (root && root.crypto && typeof root.crypto.randomUUID === "function") {
      try { observation = root.crypto.randomUUID(); } catch (_) { /* fixed template */ }
    }
    return {
      observation_id: observation,
      cutover_revision: (job && job.cutover_revision) || "",
      observed_at: nowIso(),
      source: { side: "source", complete: false, expected_records: expected, records: records, owner: "" },
      destination: { side: "destination", complete: false, expected_records: expected, records: records, owner: "" },
      conflicts: []
    };
  }

  function defaultPayload(action, job) {
    job = job || {};
    var revision = (job.review && job.review.plan_revision) || "";
    var cutoverRevision = job.cutover_revision || "";
    switch (action) {
      case "approve_customer_owner":
        return { action: "approve", approval_kind: "customer_owner", target_revision: revision, decision: "approved", note: "" };
      case "approve_seller_transfer":
        return { action: "approve", approval_kind: "seller_transfer", target_revision: revision, decision: "approved", note: "" };
      case "approve_cutover":
        return { action: "approve", approval_kind: "cutover", target_revision: revision, decision: "approved", note: "" };
      case "approve_rollback":
        return { action: "approve", approval_kind: "rollback", target_revision: cutoverRevision, decision: "approved", note: "" };
      case "approve_decommission":
        return { action: "approve", approval_kind: "decommission", target_revision: cutoverRevision, decision: "approved", note: "" };
      case "set_window":
        return {
          action: "window",
          window: job.window || {
            starts_at: nowIso(),
            ends_at: new Date(Date.now() + 2 * 60 * 60 * 1000).toISOString(),
            timezone: (job.options && job.options.cutover_timezone) || "UTC",
            operational_owner: (job.options && job.options.operational_owner) || ""
          }
        };
      case "set_backup":
        return {
          action: "backup",
          backup: job.backup || {
            id: (job.id || "00000000-0000-4000-8000-000000000000"),
            uri_ref: "",
            sha256: (job.manifest && job.manifest.sha256) || "",
            encrypted: true,
            key_ref: "",
            created_at: nowIso()
          }
        };
      case "rehearse":
        return { action: "rehearse", restored_manifest_sha: (job.manifest && job.manifest.sha256) || "" };
      case "copy_snapshot":
        return { action: "copy_snapshot", destination_hashes: {} };
      case "copy_delta":
        return { action: "copy_delta", destination_hashes: {} };
      case "verify":
        return { action: "verify", checks: defaultChecks(job) };
      case "freeze":
        return { action: "freeze" };
      case "cutover":
        return { action: "cutover", target_revision: revision };
      case "pause":
        return { action: "pause" };
      case "resume":
        return { action: "resume" };
      case "record_write":
        return { action: "record_write", write: { object_key: "", digest: "", bytes: 0, wrote_at: nowIso(), actor: "" } };
      case "rollback_before_writes":
        return { action: "rollback_before_writes", routing_probe_ok: false };
      case "rollback_after_writes":
        return { action: "rollback_after_writes", comparison: defaultComparison(job) };
      case "accept":
        return { action: "accept", access_verified: false };
      case "decommission":
        return { action: "decommission", authorized: false };
      case "revise_manifest":
        return { action: "revise_manifest", manifest: job.manifest || null };
      default:
        return { action: action };
    }
  }

  function splitList(value) {
    if (Array.isArray(value)) return value.map(function (item) { return String(item).trim(); }).filter(Boolean);
    return String(value == null ? "" : value).split(/[\n,]/).map(function (item) { return item.trim(); }).filter(Boolean);
  }

  function parseJsonArray(text, field, errors) {
    var raw = String(text == null ? "" : text).trim();
    if (!raw) return [];
    try {
      var value = JSON.parse(raw);
      if (!Array.isArray(value)) { errors.push(field + "_array"); return []; }
      return value;
    } catch (_) {
      errors.push(field + "_json");
      return [];
    }
  }

  function buildPlanBody(input) {
    var source = input || {};
    var errors = [];
    function required(name) {
      var value = String(source[name] == null ? "" : source[name]).trim();
      if (!value) errors.push(name + "_required");
      return value;
    }
    var destination = {
      org_id: required("destination_org_id"),
      branch_id: required("destination_branch_id"),
      workspace_id: required("destination_workspace_id"),
      provider: required("provider"),
      region: required("region"),
      owner_id: required("destination_owner_id"),
      ownership_verified: source.ownership_verified === true,
      approved_regions: splitList(source.approved_regions),
      capacity_bytes: numberOrNull(source.capacity_bytes),
      supported_features: splitList(source.supported_features),
      compatibility_version: required("compatibility_version"),
      required_compatibility: required("required_compatibility"),
      seller_id: required("destination_seller_id"),
      secret_store_ref: required("secret_store_ref")
    };
    var options = {
      operational_owner: required("operational_owner"),
      cutover_timezone: required("cutover_timezone"),
      estimated_downtime_secs: numberOrNull(source.estimated_downtime_secs) || 0,
      recovery_objective_secs: numberOrNull(source.recovery_objective_secs) || 0,
      renewed_permissions: splitList(source.renewed_permissions),
      credential_bindings: [{
        name: String(source.binding_name || "primary").trim() || "primary",
        source_secret_ref: required("source_secret_ref"),
        destination_secret_ref: required("destination_secret_ref"),
        approved: source.binding_approved === true
      }],
      retention_days: numberOrNull(source.retention_days) || 0
    };
    var window = null;
    if (String(source.window_starts_at || "").trim() || String(source.window_ends_at || "").trim()) {
      window = {
        starts_at: required("window_starts_at"),
        ends_at: required("window_ends_at"),
        timezone: String(source.window_timezone || source.cutover_timezone || "").trim() || required("cutover_timezone"),
        operational_owner: String(source.window_owner || source.operational_owner || "").trim() || required("operational_owner")
      };
    }
    var items = parseJsonArray(source.items_json, "items", errors);
    var exclusions = parseJsonArray(source.exclusions_json, "exclusions", errors);
    var unsupported = parseJsonArray(source.unsupported_json, "unsupported", errors);
    if (errors.length) return { ok: false, errors: errors };
    var body = {
      source_seller_id: required("source_seller_id"),
      destination: destination,
      customer_owner_id: required("customer_owner_id"),
      options: options,
      window: window,
      items: items,
      exclusions: exclusions,
      unsupported: unsupported
    };
    if (String(source.job_id || "").trim()) body.id = String(source.job_id).trim();
    if (errors.length) return { ok: false, errors: errors };
    return { ok: true, payload: body };
  }

  function renderList(items, render) {
    if (!items || !items.length) return "";
    return "<ul>" + items.map(function (item) { return "<li>" + render(item) + "</li>"; }).join("") + "</ul>";
  }

  function renderJobHtml(job, opts) {
    if (!job || typeof job !== "object") return "";
    var t = translator(opts);
    var progress = progressFor(job);
    var review = job.review || {};
    var preflight = review.preflight || { checks: [], ready: false };
    var checks = Array.isArray(preflight.checks) ? preflight.checks : [];
    var unsupported = Array.isArray(review.unsupported_dependencies) ? review.unsupported_dependencies : [];
    var exclusions = Array.isArray(review.exclusions) ? review.exclusions : [];
    var counts = review.item_counts && typeof review.item_counts === "object" ? review.item_counts : {};
    var progressMarkup = progress.indeterminate
      ? '<progress aria-labelledby="move-title"></progress>'
      : '<progress aria-labelledby="move-title" value="' + escapeHtml(progress.verified) + '" max="' + escapeHtml(progress.total) + '"></progress>';
    var progressText = progress.indeterminate
      ? t("cloud-migrations-indeterminate", "Total item count is not available yet.")
      : t("cloud-migrations-progress", "Verified {verified} of {total} items", { verified: progress.verified, total: progress.total });
    var countsHtml = renderList(Object.keys(counts).sort(), function (key) {
      return escapeHtml(key) + ": " + escapeHtml(counts[key]);
    });
    var preflightHtml = renderList(checks, function (check) {
      if (!check) return "";
      var state = check.state === "ready"
        ? t("cloud-migrations-ready", "Ready")
        : t("cloud-migrations-blocked", "Blocked");
      return "<strong>" + escapeHtml(check.id) + "</strong> — " + escapeHtml(state) +
        " — " + escapeHtml(check.evidence) + " (" + escapeHtml(check.owner) + ")";
    });
    var unsupportedHtml = renderList(unsupported, function (item) {
      return escapeHtml(item.category) + " · " + escapeHtml(item.key) + " — " + escapeHtml(item.reason) +
        " (" + escapeHtml(item.owner) + ")";
    });
    var exclusionsHtml = renderList(exclusions, function (item) {
      return escapeHtml(item.category) + " · " + escapeHtml(item.key) + " — " + escapeHtml(item.reason);
    });
    var approvals = Array.isArray(job.approvals) ? job.approvals : [];
    var approvalsHtml = renderList(approvals, function (approval) {
      return escapeHtml(approval.kind) + " — " + escapeHtml(approval.decision) + " — " + escapeHtml(approval.target_revision);
    });
    var checksSummary = preflight.ready
      ? t("cloud-migrations-ready", "Ready")
      : t("cloud-migrations-blocked", "Blocked");
    return '<div class="move-status-body" data-migration-job="' + escapeHtml(job.id) + '" data-migration-phase="' + escapeHtml(job.phase) + '">' +
      '<h2 id="move-title" data-i18n="cloud-migrations-check">Migration review</h2>' +
      '<p class="move-phase"><span data-i18n="cloud-migrations-phase">Phase</span>: <strong data-migration-phase-label>' + escapeHtml(phaseLabel(job.phase, opts)) + '</strong>' +
      (job.paused ? ' · <span data-migration-paused>' + escapeHtml(t("cloud-migrations-paused", "Paused")) + '</span>' : '') + '</p>' +
      progressMarkup +
      '<p role="status" aria-live="polite" data-migration-progress-text>' + escapeHtml(progressText) + '</p>' +
      '<dl class="move-facts">' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-operational-owner", "Operational owner")) + '</dt><dd>' + escapeHtml(review.operational_owner || "") + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-window-timezone", "Cutover time zone")) + '</dt><dd>' + escapeHtml(review.cutover_timezone || "") + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-downtime", "Estimated downtime (seconds)")) + '</dt><dd>' + escapeHtml(review.estimated_downtime_secs == null ? "" : review.estimated_downtime_secs) + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-copy-size", "Copy size (bytes)")) + '</dt><dd>' + escapeHtml(review.copy_size_bytes == null ? "" : review.copy_size_bytes) + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-recovery", "Recovery objective (seconds)")) + '</dt><dd>' + escapeHtml(review.recovery_objective ? (review.recovery_objective.rpo_secs + " / " + review.recovery_objective.rto_secs) : "") + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-last-reversible", "Last reversible point")) + '</dt><dd>' + escapeHtml(review.last_reversible_point || "") + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-retention", "Retention (days)")) + '</dt><dd>' + escapeHtml(review.retention_days == null ? "" : review.retention_days) + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-issuer", "Historical seller")) + '</dt><dd>' + escapeHtml(review.historical_seller_id || "") + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-seller-transfer", "Seller transfer required")) + '</dt><dd>' + escapeHtml(review.seller_transfer_required ? t("cloud-migrations-yes", "Yes") : t("cloud-migrations-no", "No")) + '</dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-plan-revision", "Plan revision")) + '</dt><dd><code>' + escapeHtml(review.plan_revision || "") + '</code></dd></div>' +
      '<div><dt>' + escapeHtml(t("cloud-migrations-active-writer", "Active writer")) + '</dt><dd>' + escapeHtml(job.active_writer || "") + '</dd></div>' +
      '</dl>' +
      '<h3>' + escapeHtml(t("cloud-migrations-preflight", "Preflight checks")) + ': ' + escapeHtml(checksSummary) + '</h3>' + preflightHtml +
      '<h3>' + escapeHtml(t("cloud-migrations-unsupported", "Unsupported items to resolve before approval")) + '</h3>' + (unsupportedHtml || '<p data-migration-empty>' + escapeHtml(t("cloud-migrations-none", "None")) + '</p>') +
      '<h3>' + escapeHtml(t("cloud-migrations-exclusions", "Exclusions")) + '</h3>' + (exclusionsHtml || '<p data-migration-empty>' + escapeHtml(t("cloud-migrations-none", "None")) + '</p>') +
      '<h3>' + escapeHtml(t("cloud-migrations-counts", "Item counts")) + '</h3>' + (countsHtml || '<p data-migration-empty>' + escapeHtml(t("cloud-migrations-indeterminate", "Total item count is not available yet.")) + '</p>') +
      '<h3>' + escapeHtml(t("cloud-migrations-approvals", "Approvals")) + '</h3>' + (approvalsHtml || '<p data-migration-empty>' + escapeHtml(t("cloud-migrations-none", "None")) + '</p>') +
      '</div>';
  }

  function csrfToken(doc) {
    try {
      var match = String((doc || root.document || {}).cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (_) { return ""; }
  }

  function authorizedFetch(url, init, win) {
    var w = win || root;
    var doc = w.document || root.document || {};
    var opts = Object.assign({ credentials: "same-origin" }, init || {});
    var headers = Object.assign({ Accept: "application/json" }, (init && init.headers) || {});
    try {
      var token = w.localStorage && w.localStorage.getItem("management_token");
      if (token && !headers.Authorization) headers.Authorization = "Bearer " + token;
    } catch (_) { /* cookie session */ }
    var method = String(opts.method || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD") {
      var csrf = csrfToken(doc);
      if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
      if (!headers["Content-Type"]) headers["Content-Type"] = "application/json";
    }
    opts.headers = headers;
    var fetcher = w.cloudFetch || w.fetch;
    return Promise.resolve(fetcher(url, opts));
  }

  function readJson(response) {
    return response.text().then(function (text) {
      var data = {};
      try { data = text ? JSON.parse(text) : {}; } catch (_) { data = { message: text }; }
      return { ok: response.ok, status: response.status, data: data };
    });
  }

  function initMigrationsPage(doc, win) {
    var d = doc || root.document;
    var w = win || root;
    if (!d || !d.querySelector || !d.querySelector("[data-cloud-migrations-page]")) return null;
    if (typeof d.getElementById === "function" && d.getElementById("migrations-main")) return null;
    var state = { orgId: "", workspaceId: "", jobs: [], job: null, action: null, busy: false, loading: false };
    var orgSelect = d.getElementById("migration-org");
    var workspaceSelect = d.getElementById("migration-workspace");
    var jobList = d.getElementById("migration-jobs");
    var jobView = d.getElementById("migration-job");
    var status = d.getElementById("migration-status");
    var actionPanel = d.getElementById("migration-action-panel");
    var actionTitle = d.getElementById("migration-action-title");
    var payloadInput = d.getElementById("migration-action-payload");
    var actionSubmit = d.getElementById("migration-action-submit");
    var planPanel = d.getElementById("migration-plan-panel");
    var planForm = d.getElementById("migration-plan-form");
    var auditButton = d.getElementById("migration-audit-export");
    var t = function (key, fallback, params) {
      if (w.gbT) return w.gbT(key, fallback, params);
      var text = fallback == null ? key : String(fallback);
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    };
    function setStatus(message, isError) {
      if (!status) return;
      status.textContent = message || "";
      if (status.classList) status.classList.toggle("is-error", !!isError);
    }
    function setBusy(value) {
      state.busy = !!value;
      if (actionSubmit) actionSubmit.disabled = state.busy;
      if (planForm) {
        var submit = planForm.querySelector('button[type="submit"]');
        if (submit) submit.disabled = state.busy;
      }
      if (jobView) jobView.setAttribute("aria-busy", state.busy ? "true" : "false");
    }
    function orgsPath(org) { return "/api/cloud/organizations/" + encodeURIComponent(org); }
    function migrationsPath(extra) {
      return orgsPath(state.orgId) + "/workspaces/" + encodeURIComponent(state.workspaceId) + "/migrations" + (extra || "");
    }
    function loadJson(url) {
      return authorizedFetch(url, { method: "GET", cache: "no-store" }, w).then(readJson);
    }
    function loadOrganizations() {
      return loadJson("/api/cloud/organizations").then(function (result) {
        if (!result.ok) throw new Error("organizations");
        var orgs = result.data && Array.isArray(result.data.organizations) ? result.data.organizations : [];
        orgSelect.textContent = "";
        orgs.forEach(function (org) {
          var option = d.createElement("option");
          option.value = String(org.id || "");
          option.textContent = String(org.name || org.id || "");
          orgSelect.appendChild(option);
        });
        var params = new URLSearchParams((w.location && w.location.search) || "");
        var requestedOrg = params.get("org") || "";
        var match = orgs.filter(function (org) { return String(org.id) === requestedOrg; })[0] || orgs[0];
        state.orgId = match ? String(match.id) : "";
        if (orgSelect.value !== state.orgId) orgSelect.value = state.orgId;
        return state.orgId ? loadWorkspaces(params.get("workspace") || "") : null;
      });
    }
    function loadWorkspaces(requested) {
      return loadJson(orgsPath(state.orgId) + "/workspaces").then(function (result) {
        if (!result.ok) throw new Error("workspaces");
        var rows = result.data && Array.isArray(result.data.workspaces) ? result.data.workspaces : [];
        workspaceSelect.textContent = "";
        rows.forEach(function (ws) {
          var option = d.createElement("option");
          option.value = String(ws.id || "");
          option.textContent = String(ws.name || ws.id || "");
          workspaceSelect.appendChild(option);
        });
        var match = rows.filter(function (ws) { return String(ws.id) === requested; })[0] || rows[0];
        state.workspaceId = match ? String(match.id) : "";
        if (workspaceSelect.value !== state.workspaceId) workspaceSelect.value = state.workspaceId;
        return state.workspaceId ? loadJobs() : null;
      });
    }
    function loadJobs() {
      state.loading = true;
      setStatus(t("cloud-migrations-loading", "Loading migrations…"), false);
      return loadJson(migrationsPath()).then(function (result) {
        if (!result.ok) throw new Error("migrations");
        state.jobs = result.data && Array.isArray(result.data.migrations) ? result.data.migrations : [];
        renderJobs();
        setStatus(state.jobs.length
          ? t("cloud-migrations-select-job", "Select a migration to review.")
          : t("cloud-migrations-empty", "No migrations for this workspace yet."), false);
        if (state.job && !state.jobs.some(function (row) { return row.id === state.job.id; })) {
          state.job = null;
          renderJob();
        }
      }).finally(function () { state.loading = false; });
    }
    function renderJobs() {
      jobList.textContent = "";
      state.jobs.forEach(function (row) {
        var item = d.createElement("li");
        var button = d.createElement("button");
        button.type = "button";
        button.className = "migration-job-button";
        button.setAttribute("data-migration-job-id", String(row.id || ""));
        button.setAttribute("aria-pressed", state.job && state.job.id === row.id ? "true" : "false");
        button.textContent = String(row.id || "") + " — " +
          phaseLabel(row.phase, { t: t }) +
          (row.paused ? " — " + t("cloud-migrations-paused", "Paused") : "");
        button.addEventListener("click", function () {
          state.job = null;
          loadJob(String(row.id || ""));
        });
        item.appendChild(button);
        jobList.appendChild(item);
      });
    }
    function loadJob(jobId) {
      if (!jobId) return Promise.resolve();
      setStatus(t("cloud-migrations-loading", "Loading migrations…"), false);
      return loadJson(migrationsPath("/" + encodeURIComponent(jobId))).then(function (result) {
        if (!result.ok) throw new Error("job");
        state.job = result.data && result.data.job ? result.data.job : null;
        renderJob();
        renderJobs();
        if (actionPanel) actionPanel.hidden = true;
        setStatus(state.job
          ? t("cloud-migrations-review-loaded", "Review loaded.")
          : t("cloud-migrations-error", "Could not load the migration."), false);
      });
    }
    function renderJob() {
      jobView.innerHTML = state.job ? renderJobHtml(state.job, { t: t }) : "";
      if (!state.job) return;
      var actions = d.createElement("div");
      actions.className = "move-actions";
      availableActions(state.job).forEach(function (action) {
        var button = d.createElement("button");
        button.type = "button";
        button.setAttribute("data-migration-action", action);
        button.textContent = actionLabel(action, { t: t });
        button.addEventListener("click", function () { openAction(action); });
        actions.appendChild(button);
      });
      jobView.appendChild(actions);
      if (auditButton) auditButton.disabled = false;
    }
    function openAction(action) {
      if (!actionPanel || !payloadInput || !state.job) return;
      state.action = action;
      actionPanel.hidden = false;
      if (actionTitle) actionTitle.textContent = actionLabel(action, { t: t });
      payloadInput.value = JSON.stringify(defaultPayload(action, state.job), null, 2);
      setStatus(t("cloud-migrations-action-ready", "Review the action payload before submitting."), false);
      try { payloadInput.focus(); } catch (_) { /* reference */ }
    }
    function submitAction(event) {
      if (event && event.preventDefault) event.preventDefault();
      if (!state.job || !state.action || state.busy) return;
      var payload;
      try {
        payload = JSON.parse(payloadInput.value || "{}");
      } catch (_) {
        setStatus(t("cloud-migrations-payload-invalid", "The action payload is not valid JSON."), true);
        return;
      }
      var jobId = state.job.id;
      setBusy(true);
      setStatus(t("cloud-migrations-action-submitting", "Submitting action…"), false);
      authorizedFetch(migrationsPath("/" + encodeURIComponent(jobId) + "/action"), {
        method: "POST",
        body: JSON.stringify(payload)
      }, w).then(readJson).then(function (result) {
        if (!result.ok) {
          var detail = result.data && (result.data.detail || result.data.code || result.data.error);
          throw new Error(detail || "request");
        }
        if (result.data && result.data.ok === false && result.data.refusal) {
          state.job = result.data.job || state.job;
          renderJob();
          setStatus(t("cloud-migrations-action-refused", "The action was refused.") + " " + (result.data.refusal.code || ""), true);
          return;
        }
        state.job = result.data && result.data.job ? result.data.job : state.job;
        renderJob();
        if (actionPanel) actionPanel.hidden = true;
        setStatus(t("cloud-migrations-action-done", "Migration updated."), false);
        return loadJob(jobId);
      }).catch(function (error) {
        setStatus(t("cloud-migrations-request-error", "Could not update the migration.") + (error && error.message ? " " + error.message : ""), true);
      }).finally(function () { setBusy(false); });
    }
    function submitPlan(event) {
      if (event && event.preventDefault) event.preventDefault();
      if (!state.orgId || !state.workspaceId || state.busy) return;
      var input = {};
      try {
        input = JSON.parse((planForm.querySelector('[name="plan_json"]') || {}).value || "{}");
      } catch (_) {
        input = null;
      }
      if (!input || typeof input !== "object" || Array.isArray(input)) {
        setStatus(t("cloud-migrations-plan-invalid", "Provide a valid plan JSON object.") , true);
        return;
      }
      setBusy(true);
      setStatus(t("cloud-migrations-plan-submitting", "Creating migration plan…"), false);
      authorizedFetch(migrationsPath(), { method: "POST", body: JSON.stringify(input) }, w)
        .then(readJson).then(function (result) {
          if (!result.ok) {
            var detail = result.data && (result.data.detail || result.data.code || result.data.error);
            throw new Error(detail || "request");
          }
          var created = result.data && result.data.job;
          setStatus(t("cloud-migrations-plan-created", "Migration plan created."), false);
          if (planPanel) planPanel.hidden = true;
          return loadJobs().then(function () {
            if (created && created.id) return loadJob(String(created.id));
          });
        }).catch(function (error) {
          setStatus(t("cloud-migrations-request-error", "Could not update the migration.") + (error && error.message ? " " + error.message : ""), true);
        }).finally(function () { setBusy(false); });
    }
    function exportAudit() {
      if (!state.job || !state.job.id) return;
      setStatus(t("cloud-migrations-loading", "Loading migrations…"), false);
      loadJson(migrationsPath("/" + encodeURIComponent(state.job.id) + "/audit")).then(function (result) {
        if (!result.ok) throw new Error("audit");
        var blob = new Blob([JSON.stringify(result.data, null, 2)], { type: "application/json" });
        var url = URL.createObjectURL(blob);
        var link = d.createElement("a");
        link.href = url;
        link.download = "migration-" + state.job.id + "-audit.json";
        d.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
        setStatus(t("cloud-migrations-audit-exported", "Audit export downloaded."), false);
      }).catch(function () {
        setStatus(t("cloud-migrations-request-error", "Could not update the migration."), true);
      });
    }
    function refresh() {
      if (state.orgId && state.workspaceId) return loadJobs().then(function () {
        if (state.job && state.job.id) return loadJob(state.job.id);
      });
      return loadOrganizations();
    }
    orgSelect.addEventListener("change", function () {
      state.orgId = orgSelect.value;
      state.workspaceId = "";
      state.job = null;
      renderJob();
      loadWorkspaces("");
    });
    workspaceSelect.addEventListener("change", function () {
      state.workspaceId = workspaceSelect.value;
      state.job = null;
      renderJob();
      loadJobs();
    });
    var refreshButton = d.getElementById("migration-refresh");
    if (refreshButton) refreshButton.addEventListener("click", refresh);
    var newPlanButton = d.getElementById("migration-new-plan");
    if (newPlanButton && planPanel) {
      newPlanButton.addEventListener("click", function () {
        planPanel.hidden = !planPanel.hidden;
        if (!planPanel.hidden) {
          var first = planPanel.querySelector("input, textarea");
          if (first) try { first.focus(); } catch (_) { /* noop */ }
        }
      });
    }
    if (planForm) planForm.addEventListener("submit", submitPlan);
    if (actionSubmit) actionSubmit.addEventListener("click", submitAction);
    if (auditButton) auditButton.addEventListener("click", exportAudit);
    var cancelAction = d.getElementById("migration-action-cancel");
    if (cancelAction && actionPanel) {
      cancelAction.addEventListener("click", function () {
        actionPanel.hidden = true;
        state.action = null;
        setStatus("", false);
      });
    }
    loadOrganizations().catch(function () {
      setStatus(t("cloud-migrations-error", "Could not load the migration."), true);
    });
    return state;
  }

  if (typeof document !== "undefined") {
    function startMigrations() {
      try { initMigrationsPage(document, root); } catch (_) { /* legacy controller */ }
      try { autoMount(); } catch (error) {
        if (root && root.gbLogError) root.gbLogError(error, "cloud-migrations");
        else if (root && root.console && root.console.error) root.console.error(error);
      }
    }
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", startMigrations, { once: true });
    } else {
      startMigrations();
    }
  }


  function t(key, fallback, params) {
    var value = fallback;
    try {
      value = root && typeof root.gbT === "function" ? root.gbT(key, fallback, params) : fallback;
    } catch (_) { value = fallback; }
    if (value == null) value = fallback;
    value = String(value);
    if (params) {
      Object.keys(params).forEach(function (name) {
        value = value.split("{" + name + "}").join(String(params[name]))
          .split("{$" + name + "}").join(String(params[name]));
      });
    }
    return value;
  }

  function readApiJson(path, options) {
    var opts = Object.assign({ method: "GET", cache: "no-store" }, options || {});
    var fn = root.cloudFetch || root.fetch;
    return fn.call(root, path, opts).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        if (!response.ok) {
          var error = new Error((body && (body.detail || body.error || body.message)) || "request_failed");
          error.status = response.status;
          error.body = body;
          throw error;
        }
        return body;
      });
    });
  }

  function isoFromLocal(value) {
    if (!value) return null;
    var date = new Date(value);
    return isNaN(date.getTime()) ? null : date.toISOString();
  }

  function buildPlanPayload(fields, source) {
    var data = fields || {};
    var workspace = source || {};
    var seller = String(data.source_seller_id || "").trim();
    var destSeller = String(data.destination_seller_id || "").trim() || seller;
    var destination = {
      org_id: String(data.destination_org_id || "").trim(),
      branch_id: String(data.destination_branch_id || "").trim(),
      workspace_id: String(data.destination_workspace_id || "").trim(),
      provider: String(data.provider || "").trim(),
      region: String(data.region || "").trim(),
      owner_id: String(data.owner_id || "").trim(),
      ownership_verified: data.ownership_verified === true || data.ownership_verified === "true",
      approved_regions: splitList(data.approved_regions),
      capacity_bytes: data.capacity_bytes ? Number(data.capacity_bytes) : null,
      supported_features: splitList(data.supported_features),
      compatibility_version: String(data.compatibility_version || "").trim(),
      required_compatibility: String(data.required_compatibility || "").trim(),
      seller_id: destSeller,
      secret_store_ref: String(data.secret_store_ref || "").trim()
    };
    var options = {
      operational_owner: String(data.operational_owner || "").trim(),
      cutover_timezone: String(data.cutover_timezone || "").trim(),
      estimated_downtime_secs: Number(data.estimated_downtime_secs || 0),
      recovery_objective_secs: Number(data.recovery_objective_secs || 0),
      renewed_permissions: splitList(data.renewed_permissions),
      credential_bindings: [{
        name: String(data.binding_name || "").trim(),
        source_secret_ref: String(data.binding_source_ref || "").trim(),
        destination_secret_ref: String(data.binding_destination_ref || "").trim(),
        approved: data.binding_approved === true || data.binding_approved === "true"
      }],
      retention_days: Number(data.retention_days || 0)
    };
    var startsAt = isoFromLocal(data.window_start);
    var endsAt = isoFromLocal(data.window_end);
    var window = startsAt && endsAt ? {
      starts_at: startsAt,
      ends_at: endsAt,
      timezone: options.cutover_timezone,
      operational_owner: options.operational_owner
    } : null;
    var payload = {
      source_seller_id: seller,
      destination: destination,
      options: options,
      window: window
    };
    if (data.customer_owner_id && String(data.customer_owner_id).trim()) {
      payload.customer_owner_id = String(data.customer_owner_id).trim();
    }
    if (workspace.id) {
      // Workspace is selected by the URL path; the server ignores caller
      // inventory, exclusions and unsupported lists entirely.
      payload.id = undefined;
    }
    return payload;
  }

  function renderPlanPreview(orgId, workspaceId, response) {
    var review = response.review || {};
    var job = response.job || {};
    var counts = review.item_counts || {};
    var checks = (review.preflight && review.preflight.checks) || [];
    var countHtml = Object.keys(counts).sort().map(function (key) {
      return "<li><span>" + escapeHtml(key) + "</span><strong>" + escapeHtml(counts[key]) + "</strong></li>";
    }).join("");
    var checkHtml = checks.map(function (check) {
      return "<li data-check-state=\"" + escapeHtml(check.state) + "\" data-check-id=\"" + escapeHtml(check.id) + "\">" +
        "<span>" + escapeHtml(check.id) + "</span><em>" + escapeHtml(check.state) + "</em>" +
        "<p>" + escapeHtml(check.evidence) + "</p></li>";
    }).join("");
    var exclusions = (review.exclusions || []).map(function (item) {
      return "<li>" + escapeHtml(item.category) + " · " + escapeHtml(item.key) + " — " + escapeHtml(item.reason) + "</li>";
    }).join("");
    var unsupported = (review.unsupported_dependencies || []).map(function (item) {
      return "<li>" + escapeHtml(item.category) + " · " + escapeHtml(item.key) + " — " + escapeHtml(item.reason) + "</li>";
    }).join("");
    var statusPath = "/cloud/partials/migrations/status/" + encodeURIComponent(orgId) + "/" +
      encodeURIComponent(workspaceId) + "/" + encodeURIComponent(job.id || "");
    return "<article class=\"pc-card\" data-plan-job=\"" + escapeHtml(job.id || "") + "\">" +
      "<h3 data-i18n=\"cloud-migrations-plan-created\">Plan created</h3>" +
      "<p>" + escapeHtml(t("cloud-migrations-plan-ready", "Preflight ready: {ready}", { ready: review.preflight && review.preflight.ready ? "yes" : "no" })) + "</p>" +
      "<dl><div><dt data-i18n=\"cloud-migrations-plan-revision\">Plan revision</dt><dd class=\"migration-digest\">" + escapeHtml(review.plan_revision || "") + "</dd></div>" +
      "<div><dt data-i18n=\"cloud-migrations-manifest\">Manifest digest</dt><dd class=\"migration-digest\">" + escapeHtml(review.manifest_sha256 || "") + "</dd></div>" +
      "<div><dt data-i18n=\"cloud-migrations-copy-size\">Copy size</dt><dd>" + escapeHtml(review.copy_size_bytes || 0) + " bytes</dd></div>" +
      "<div><dt data-i18n=\"cloud-migrations-downtime\">Estimated downtime</dt><dd>" + escapeHtml(review.estimated_downtime_secs || 0) + " s</dd></div></dl>" +
      "<h4 data-i18n=\"cloud-migrations-counts\">Inventory counts (server collected)</h4><ul class=\"migration-counts\">" + countHtml + "</ul>" +
      "<h4 data-i18n=\"cloud-migrations-preflight\">Preflight checks</h4><ul class=\"migration-checks\">" + checkHtml + "</ul>" +
      "<h4 data-i18n=\"cloud-migrations-exclusions\">Exclusions</h4><ul>" + (exclusions || "<li>—</li>") + "</ul>" +
      "<h4 data-i18n=\"cloud-migrations-unsupported\">Unsupported data</h4><ul>" + (unsupported || "<li>—</li>") + "</ul>" +
      "<button type=\"button\" hx-get=\"" + statusPath + "\" hx-target=\"#migration-status\" hx-swap=\"innerHTML\" data-i18n=\"cloud-migrations-open-status\">Open migration status</button>" +
      "</article>";
  }

  function loadStatus(orgId, workspaceId) {
    var statusNode = root.document.getElementById("migration-status");
    if (!statusNode) return;
    var path = "/cloud/partials/migrations/status/" + encodeURIComponent(orgId) + "/" +
      encodeURIComponent(workspaceId) + "/" + encodeURIComponent(currentJobId(orgId, workspaceId));
    if (currentJobId(orgId, workspaceId)) {
      if (root.htmx && typeof root.htmx.ajax === "function") root.htmx.ajax("GET", path, { target: "#migration-status", swap: "innerHTML" });
      else statusNode.setAttribute("hx-get", path);
    }
  }

  function currentJobId(orgId, workspaceId) {
    var preview = root.document.getElementById("migration-plan-preview");
    var card = preview && preview.querySelector("[data-plan-job]");
    var id = card ? card.getAttribute("data-plan-job") : "";
    if (id) return id;
    var status = root.document.getElementById("migration-status");
    return (status && status.getAttribute("data-job-id")) || "";
  }

  function loadJobs(orgId, workspaceId) {
    var host = root.document.getElementById("migration-jobs");
    if (!host) return;
    var path = "/cloud/partials/migrations/list/" + encodeURIComponent(orgId) + "/" + encodeURIComponent(workspaceId);
    host.setAttribute("hx-get", path);
    host.setAttribute("hx-trigger", "load");
    host.setAttribute("hx-target", "this");
    host.setAttribute("hx-swap", "innerHTML");
    if (root.htmx && typeof root.htmx.ajax === "function") root.htmx.ajax("GET", path, { target: "#migration-jobs", swap: "innerHTML" });
  }

  function bind(container) {
    var workspaceSelect = container.querySelector("#migration-workspace");
    var planForm = container.querySelector("#migration-plan-form");
    var reload = container.querySelector("#migration-reload");
    var state = { org: null, workspaces: [] };
    container.__migrationsState = state;
    function selectedWorkspace() {
      return workspaceSelect ? workspaceSelect.value : "";
    }
    function workspaceContextChanged() {
      if (!state.org || !selectedWorkspace()) return;
      var status = container.querySelector("#migration-status");
      if (status) {
        status.removeAttribute("hx-get");
        status.innerHTML = "<p class=\"migration-empty\" role=\"status\" data-i18n=\"cloud-migrations-select-job\">Select a migration job to inspect its stage status.</p>";
      }
      loadJobs(state.org, selectedWorkspace());
    }
    if (workspaceSelect) workspaceSelect.addEventListener("change", workspaceContextChanged);
    if (reload) reload.addEventListener("click", function () {
      if (!state.org || !selectedWorkspace()) return;
      loadJobs(state.org, selectedWorkspace());
      var preview = container.querySelector("#migration-plan-preview [data-plan-job]");
      if (preview) loadStatus(state.org, selectedWorkspace());
    });
    if (planForm) planForm.addEventListener("submit", function (event) {
      event.preventDefault();
      if (!state.org || !selectedWorkspace()) {
        setPageStatus("cloud-migrations-select", "Select a workspace first.", false);
        return;
      }
      var fields = {};
      Array.prototype.forEach.call(planForm.elements, function (field) {
        if (!field.name) return;
        if (field.type === "checkbox") fields[field.name] = field.checked;
        else fields[field.name] = field.value;
      });
      var payload = buildPlanPayload(fields, { id: selectedWorkspace() });
      var button = planForm.querySelector("button[type='submit']");
      if (button) button.disabled = true;
      setPageStatus("cloud-migrations-planning", "Reading server workspace inventory and creating the plan…", true);
      readApiJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/workspaces/" +
        encodeURIComponent(selectedWorkspace()) + "/migrations", {
        method: "POST",
        headers: { "Content-Type": "application/json", "Accept": "application/json" },
        body: JSON.stringify(payload)
      }).then(function (response) {
        var preview = container.querySelector("#migration-plan-preview");
        if (preview) {
          preview.innerHTML = renderPlanPreview(state.org, selectedWorkspace(), response);
          if (root.i18n && typeof root.i18n.translatePage === "function") root.i18n.translatePage(preview);
          if (typeof root.gbTranslate === "function") root.gbTranslate(preview);
        }
        setPageStatus("cloud-migrations-plan-saved", "Migration plan saved. Review preflight checks before approving.", true);
        loadJobs(state.org, selectedWorkspace());
        var jobId = response.job && response.job.id;
        if (jobId) {
          var statusPath = "/cloud/partials/migrations/status/" + encodeURIComponent(state.org) + "/" +
            encodeURIComponent(selectedWorkspace()) + "/" + encodeURIComponent(jobId);
          var status = container.querySelector("#migration-status");
          if (status) {
            status.setAttribute("data-job-id", jobId);
            if (root.htmx && typeof root.htmx.ajax === "function") root.htmx.ajax("GET", statusPath, { target: "#migration-status", swap: "innerHTML" });
            else status.setAttribute("hx-get", statusPath);
          }
        }
      }).catch(function (error) {
        setPageStatus("cloud-migrations-plan-failed", "Could not create the migration plan: " + (error.message || "request failed"), false);
      }).finally(function () {
        if (button) button.disabled = false;
      });
    });
  }

  function setPageStatus(key, message, ok) {
    var node = root.document.getElementById("migrations-page-status");
    if (!node) return;
    node.textContent = root && typeof root.gbT === "function" ? root.gbT(key, message) : message;
    node.setAttribute("data-state", ok ? "ok" : "error");
    node.setAttribute("data-i18n", key);
  }

  function mount(container) {
    if (!container || container.__migrationsController) return Promise.resolve(null);
    container.__migrationsController = true;
    bind(container);
    var state = container.__migrationsState;
    return readApiJson("/api/cloud/organizations").then(function (data) {
      var orgs = (data && (data.organizations || data)) || [];
      if (!Array.isArray(orgs) || !orgs.length) {
        setPageStatus("cloud-offers-select-org", "Please select or create an organization first.", false);
        return null;
      }
      var shell = root.GBCloudShell;
      var context = shell && typeof shell.getContext === "function" ? shell.getContext() : {};
      var wanted = context && context.workspace;
      var org = orgs.filter(function (entry) { return entry.id === wanted; })[0] || orgs[0];
      state.org = org.id;
      var orgSelect = container.querySelector("#migration-org");
      if (orgSelect) {
        orgSelect.innerHTML = orgs.map(function (entry) {
          return "<option value=\"" + escapeHtml(entry.id) + "\">" + escapeHtml(entry.name || entry.id) + "</option>";
        }).join("");
        orgSelect.value = org.id;
      }
      function applyWorkspaces(orgId, payload) {
        var workspaces = (payload && payload.workspaces) || [];
        state.workspaces = workspaces;
        var select = container.querySelector("#migration-workspace");
        if (select) {
          select.innerHTML = workspaces.length
            ? workspaces.map(function (workspace) {
                return "<option value=\"" + escapeHtml(workspace.id) + "\">" + escapeHtml(workspace.name || workspace.id) + "</option>";
              }).join("")
            : "<option value=\"\">" + escapeHtml(t("cloud-migrations-no-workspaces", "No workspace available")) + "</option>";
          if (workspaces.length) {
            var query = new URLSearchParams(root.location.search || "");
            var wantedWorkspace = query.get("workspace");
            if (wantedWorkspace && workspaces.some(function (workspace) { return workspace.id === wantedWorkspace; })) {
              select.value = wantedWorkspace;
            }
          }
        }
        if (workspaces.length) loadJobs(orgId, select.value);
        else setPageStatus("cloud-migrations-no-workspaces", "No workspace available in this organization.", false);
      }
      if (orgSelect && !orgSelect.__migrationOrgBound) {
        orgSelect.__migrationOrgBound = true;
        orgSelect.addEventListener("change", function () {
          var nextOrg = orgSelect.value;
          if (!nextOrg) return;
          state.org = nextOrg;
          readApiJson("/api/cloud/organizations/" + encodeURIComponent(nextOrg) + "/workspaces").then(function (payload) {
            applyWorkspaces(nextOrg, payload);
          }).catch(function () {
            setPageStatus("cloud-migrations-load-failed", "Could not load organizations or workspaces. Try again.", false);
          });
        });
      }
      return readApiJson("/api/cloud/organizations/" + encodeURIComponent(org.id) + "/workspaces").then(function (payload) {
        applyWorkspaces(org.id, payload);
        return state;
      });
    }).catch(function () {
      setPageStatus("cloud-migrations-load-failed", "Could not load organizations or workspaces. Try again.", false);
      return null;
    });
  }

  function autoMount() {
    if (!root || !root.document) return;
    var container = root.document.getElementById("migrations-main");
    if (container) mount(container);
  }


  return {
    PHASES: PHASES,
    phaseLabel: phaseLabel,
    actionLabel: actionLabel,
    progressFor: progressFor,
    availableActions: availableActions,
    defaultPayload: defaultPayload,
    buildPlanBody: buildPlanBody,
    renderJobHtml: renderJobHtml,
    escapeHtml: escapeHtml,
    initMigrationsPage: initMigrationsPage,
    buildPlanPayload: buildPlanPayload,
    renderPlanPreview: renderPlanPreview,
    mount: mount,
    autoMount: autoMount
  };
});
