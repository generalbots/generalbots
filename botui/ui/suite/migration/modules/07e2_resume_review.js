"use strict";

(function (M) {
  var generation = 0;
  var reviewed = null;
  var activeScope = null;

  function panel() {
    return document.querySelector("[data-resume-review]");
  }

  function scope() {
    return JSON.stringify([
      M.state.jobId, M.state.source, M.state.inventory.snapshotId,
      M.state.mapping.version, M.state.mapping.dirty
    ]);
  }

  function count(value) {
    return Number.isSafeInteger(value) && value >= 0 ? M.fmtInt(value) : "—";
  }

  function time(value) {
    var parsed = value ? new Date(value) : null;
    return parsed && Number.isFinite(parsed.getTime()) ? parsed.toLocaleString() : "—";
  }

  function paintRows(host, projection) {
    var rows = M.el("ul", "gb-mig-cutover-list");
    var aliases = { file: "files", contact: "contacts", knowledge_base: "knowledge" };
    projection.surfaces.forEach(function (surface) {
      var row = M.el("li", "gb-mig-cutover-list-item");
      row.appendChild(M.el("strong", "", M.surfaceLabel(aliases[surface.surface] || surface.surface)));
      row.appendChild(M.el("p", "", M.t("migration-exec-review-checkpoint",
        "Last checkpoint: {at}", { at: time(surface.checkpoint_at) })));
      row.appendChild(M.el("p", "", M.t("migration-exec-review-counts",
        "Confirmed {confirmed} · Unresolved {unresolved} · Untouched {untouched} · Skipped {skipped} · Unknown {unknown}", {
          confirmed: count(surface.confirmed),
          unresolved: count(surface.unresolved),
          untouched: count(surface.untouched),
          skipped: count(surface.skipped),
          unknown: count(surface.unknown)
        })));
      if (Number.isSafeInteger(surface.queued_retries) && surface.queued_retries > 0) {
        row.appendChild(M.el("p", "", M.t("migration-exec-review-staged-retries",
          "Queued retries: {count}", { count: count(surface.queued_retries) })));
      }
      rows.appendChild(row);
    });
    host.appendChild(rows);
    host.appendChild(M.el("p", "gb-mig-note", M.t("migration-exec-review-new",
      "New work outside the paused plan: {count}", { count: count(projection.newly_discovered) })));
  }

  function open() {
    var host = panel();
    if (!host || M.execControls.isBusy("resume")) return;
    var status = host.querySelector("[data-resume-status]");
    var summary = host.querySelector("[data-resume-summary]");
    var button = host.querySelector("[data-exec-action=resume-confirm]");
    var id = ++generation;
    var requestedScope = scope();
    activeScope = requestedScope;
    reviewed = null;
    button.disabled = true;
    summary.replaceChildren();
    var wasHidden = host.hidden;
    host.hidden = false;
    if (wasHidden) host.querySelector("h2").focus();
    status.textContent = M.t("migration-exec-review-loading", "Reading the saved checkpoints…");
    return M.execApi.resumePreview().then(function (projection) {
      if (generation !== id) return;
      if (requestedScope !== scope()) {
        status.textContent = M.t("migration-exec-review-stale", "The job or plan changed. Refresh the review.");
        return;
      }
      if (!projection || !Array.isArray(projection.surfaces)) {
        throw new Error("invalid resume preview");
      }
      paintRows(summary, projection);
      if (projection.dry_run_stale === true) {
        status.textContent = M.t("migration-exec-review-dry-run-stale",
          "The saved mapping or inventory has changed since the last dry run.");
        return;
      }
      if (M.execUtil.jobState() === "paused" && projection.can_continue === true &&
          typeof projection.revision === "string" && projection.revision.trim() &&
          typeof projection.plan_revision === "string" && projection.plan_revision.trim()) {
        reviewed = { scope: requestedScope, checkpoint_revision: projection.revision, plan_revision: projection.plan_revision };
        button.disabled = false;
        status.textContent = projection.surfaces.some(function (surface) { return surface.queued_retries > 0; })
          ? M.t("migration-exec-review-retries-ready", "Resume includes the queued retries and untouched work.")
          : M.t("migration-exec-review-ready", "Resume continues untouched work. Use Retry failed separately for unresolved items.");
      } else {
        status.textContent = projection.plan_changed
          ? M.t("migration-exec-review-stale", "The job or plan changed. Refresh the review.")
          : M.t("migration-exec-review-unverified", "The paused plan could not be verified. Unknown counts are shown as dashes. Review the mapping and inventory before continuing.");
      }
    }).catch(function () {
      if (generation !== id) return;
      if (requestedScope !== scope()) {
        status.textContent = M.t("migration-exec-review-stale", "The job or plan changed. Refresh the review.");
        return;
      }
      status.textContent = M.t("migration-exec-review-unavailable", "The saved checkpoints could not be read. Refresh to try again.");
    });
  }

  function close(restoreFocus) {
    generation += 1;
    activeScope = null;
    reviewed = null;
    var host = panel();
    if (host) {
      host.hidden = true;
      host.querySelector("[data-resume-summary]").replaceChildren();
    }
    if (restoreFocus !== false) {
      var trigger = document.querySelector("[data-exec-action=resume]");
      if (trigger && !trigger.disabled) trigger.focus();
    }
  }

  function confirm() {
    if (!reviewed || M.execControls.isBusy("resume")) return;
    if (reviewed.scope !== scope() || M.execUtil.jobState() !== "paused") return open();
    var versions = { checkpoint_revision: reviewed.checkpoint_revision, plan_revision: reviewed.plan_revision };
    reviewed = null;
    var host = panel();
    host.querySelector("[data-exec-action=resume-confirm]").disabled = true;
    return M.execControls.resume(versions).then(function (result) {
      if (result) close();
      else if (!host.hidden) open();
    });
  }

  function reconcile() {
    if (activeScope !== null && activeScope !== scope()) close(false);
  }

  M.resumeReview = { open: open, close: close, confirm: confirm, reconcile: reconcile };
})(window.GBMigration = window.GBMigration || {});
