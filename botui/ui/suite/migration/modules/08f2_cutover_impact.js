"use strict";

/* Migration cutover — read-only impact assessment for the rollback review
 * (#4117).
 *
 * The engine compares the cutover snapshot with the dated ledgers on both
 * sides and returns aggregate counts; opaque record keys and digests never
 * reach the browser (botserver/src/main_module/migration/xrm/rollback_ledger.rs).
 * This module only classifies that report for review:
 *
 *   routing          what a rollback restores (routing and SSO)
 *   destination_only data that stays at the destination and is not reverted
 *   conflicts        records changed on both sides, reconciled by hand
 *   source_only      records changed only at the source
 *   unchanged        records with the same version on both sides
 *   unknown          scope that could not be verified
 *
 * It is a pure projection of the document: previewing, refreshing or closing
 * the panel never writes routing or data, and no destination edit is ever
 * reverted automatically. The only state kept is the in-memory report
 * identity (impactJobId/impactStale) owned by 08b and 08g2.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;

  var FRESH_MS = 5 * 60000;

  /* Group order is the reading order of the review: routing first, then the
   * data that survives a rollback, then the work that needs a person. */
  var GROUPS = [
    { id: "destination_only", label: "migration-rollback-impact-destination",
      fallback: "Changed only at the destination", tone: "warn",
      detail: "migration-rollback-impact-destination-detail",
      detailFallback: "These edits stay at the destination. A rollback does not revert them; review them with the owner before deciding.",
      unresolved: true },
    { id: "conflicts", label: "migration-rollback-impact-conflicts",
      fallback: "Changed on both sides. Review required", tone: "blocked",
      detail: "migration-rollback-impact-conflicts-detail",
      detailFallback: "Reconcile each record by hand and choose which version to keep. Nothing is merged automatically.",
      unresolved: true },
    { id: "source_only", label: "migration-rollback-impact-source",
      fallback: "Changed only at the source", tone: "stale",
      detail: "", detailFallback: "", unresolved: false },
    { id: "unchanged", label: "migration-rollback-impact-unchanged",
      fallback: "Unchanged", tone: "ready",
      detail: "", detailFallback: "", unresolved: false }
  ];

  var REVIEW_STATES = ["open", "in_progress", "resolved"];

  function int(value) {
    return typeof value === "number" && isFinite(value) &&
      Math.floor(value) === value && value >= 0 ? value : null;
  }

  function text(value, fallback) {
    return typeof value === "string" && value.trim() ? value : fallback;
  }

  function reviewState(name) {
    return REVIEW_STATES.indexOf(name) === -1 ? "open" : name;
  }

  function reviewLabel(name) {
    var key = M.key("rollback", "impact", "review", name.replace(/_/g, "-"));
    if (name === "resolved") return M.t(key, "Reviewed");
    if (name === "in_progress") return M.t(key, "In review");
    return M.t(key, "Open");
  }

  /* `assess` is pure so the offline regression can drive every branch with a
   * plain object. `options.now` fixes the five-minute freshness clock. */
  function assess(impact, options) {
    options = options || {};
    impact = impact && typeof impact === "object" ? impact : {};
    var now = typeof options.now === "number" && isFinite(options.now) ? options.now : Date.now();
    var counts = impact.counts && typeof impact.counts === "object" ? impact.counts : null;
    var complete = impact.coverage === "complete" && counts !== null &&
      ["destination_only", "source_only", "conflicts", "unchanged"].every(function (id) {
        return int(counts[id]) !== null;
      });
    var review = impact.review && typeof impact.review === "object" ? impact.review : {};
    var byGroup = review.groups && typeof review.groups === "object" ? review.groups : {};
    var surfaces = Array.isArray(impact.surfaces) ? impact.surfaces.filter(function (name) {
      return typeof name === "string" && name;
    }) : [];

    function entry(id) {
      return byGroup[id] && typeof byGroup[id] === "object" ? byGroup[id] : {};
    }

    function ownerOf(id) {
      return text(entry(id).owner, text(review.owner, ""));
    }

    function reviewOf(id) {
      return reviewState(entry(id).state || entry(id).review || review.state);
    }

    var assessed = Date.parse(impact.assessed_at || "");
    var age = now - assessed;
    var fresh = isFinite(assessed) && age >= 0 && age <= FRESH_MS;
    var obsolete = Boolean(options.stale) ||
      (Boolean(impact.cutover_revision) && Boolean(options.currentRevision) &&
        String(impact.cutover_revision) !== String(options.currentRevision));

    var groups = [];
    var total = 0;
    if (complete) {
      GROUPS.forEach(function (group) {
        var count = int(counts[group.id]);
        if (count === null) return;
        var unresolved = group.unresolved && count > 0;
        groups.push({
          id: group.id,
          count: count,
          tone: group.tone,
          label: group.label,
          fallback: group.fallback,
          detail: group.detail,
          detailFallback: group.detailFallback,
          unresolved: unresolved,
          owner: unresolved ? ownerOf(group.id) : "",
          review: unresolved ? reviewOf(group.id) : ""
        });
        total += count;
      });
    }

    return {
      status: complete ? "complete"
        : (impact.coverage === "partial" || impact.coverage === "complete" || counts
          ? "partial" : "unknown"),
      complete: complete,
      obsolete: obsolete,
      fresh: fresh,
      assessedAt: text(impact.assessed_at, ""),
      cutoverAt: text(impact.cutover_at, ""),
      surfaces: surfaces,
      total: complete ? total : null,
      groups: groups,
      unknownOwner: complete ? "" : ownerOf("unknown"),
      unknownReview: complete ? "" : reviewOf("unknown")
    };
  }

  function note(className, message, attribute, tone) {
    var node = M.el("p", className, message);
    if (attribute) node.setAttribute(attribute, tone || "info");
    return node;
  }

  function groupRow(group, valueText, detail) {
    var node = M.el("div", "gb-mig-cutover-check gb-mig-impact-group");
    node.setAttribute("data-impact-group", group.id);
    if (group.count !== null && group.count !== undefined) {
      node.setAttribute("data-impact-count", String(group.count));
    }
    if (group.unresolved) node.setAttribute("data-impact-unresolved", "true");
    node.appendChild(M.el("span", "gb-mig-cutover-gate-title",
      M.t(group.label, group.fallback)));
    var pill = C.statusPill(group.tone);
    pill.textContent = valueText;
    node.appendChild(pill);
    if (detail) {
      node.appendChild(M.el("p", "gb-mig-impact-detail", detail));
    }
    if (group.unresolved) {
      var owner = group.owner
        ? group.owner
        : M.t("migration-rollback-impact-owner-default", "Migration administrator");
      var line = M.el("p", "gb-mig-impact-owner", M.t(
        "migration-rollback-impact-owner-review", "Owner: {owner} · {review}", {
          owner: owner,
          review: reviewLabel(group.review)
        }));
      line.setAttribute("data-impact-owner", group.owner || "default");
      line.setAttribute("data-impact-review", group.review || "open");
      node.appendChild(line);
    }
    return node;
  }

  function surfaceNames(surfaces) {
    return surfaces.map(function (surface) {
      return M.surfaceLabel ? M.surfaceLabel(surface) : surface;
    }).join(", ");
  }

  function coverageLabel(status) {
    if (status === "complete") {
      return M.t("migration-rollback-impact-coverage-complete", "complete");
    }
    if (status === "partial") {
      return M.t("migration-rollback-impact-coverage-partial", "partial");
    }
    return M.t("migration-rollback-impact-coverage-unknown", "unknown");
  }

  function scopeLine(model) {
    if (model.total === null) {
      return M.t("migration-rollback-impact-scope-unverified",
        "Scope: {surfaces} surfaces · record count not reported · coverage {coverage}.", {
          surfaces: M.fmtInt(model.surfaces.length),
          coverage: coverageLabel(model.status)
        });
    }
    return M.t("migration-rollback-impact-scope",
      "Scope: {surfaces} surfaces · {records} records · coverage {coverage}.", {
        surfaces: M.fmtInt(model.surfaces.length),
        records: M.fmtInt(model.total),
        coverage: coverageLabel(model.status)
      });
  }

  function currentRevision() {
    var payload = typeof C.payload === "function" ? C.payload() : {};
    var rollback = payload.rollback && typeof payload.rollback === "object" ? payload.rollback : {};
    return rollback.revision || payload.cutover_revision || "";
  }

  function deadlinePassed() {
    var deadline = Date.parse(C.section("rollback").deadline || "");
    return isFinite(deadline) && deadline <= Date.now();
  }

  function render() {
    var host = document.querySelector("[data-cutover-rollback-impact]");
    if (!host) return false;
    C.clearNode(host);
    var impact = C.section("rollback_impact");
    if (M.state.cutover.impactJobId !== M.state.jobId || !impact.assessed_at) {
      host.setAttribute("data-impact-state", "unavailable");
      host.appendChild(C.emptyState(M.t("migration-rollback-impact-unavailable",
        "No post-cutover assessment is available for this job.")));
      return false;
    }

    var model = assess(impact, {
      stale: Boolean(M.state.cutover.impactStale),
      currentRevision: currentRevision()
    });
    host.setAttribute("data-impact-state", model.obsolete ? "obsolete" : model.status);
    host.setAttribute("data-impact-fresh", model.fresh ? "true" : "false");

    host.appendChild(note("gb-mig-note",
      M.t("migration-rollback-impact-readonly",
        "Read-only assessment. Previewing, refreshing or closing this panel never changes routing or data."),
      "data-impact-readonly", "info"));

    host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-assessed",
      "Cutover: {cutover} · Read-only report generated: {assessed}.", {
        cutover: C.fmtWhen(model.cutoverAt),
        assessed: C.fmtWhen(model.assessedAt)
      }), "data-impact-assessed", "info"));
    host.appendChild(note("gb-mig-note", scopeLine(model), "data-impact-scope", "info"));

    if (model.obsolete) {
      host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-obsolete",
        "This assessment is obsolete: the cutover revision changed. Refresh before using it."),
        "data-impact-obsolete", "warn"));
    } else if (!model.fresh) {
      host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-freshness",
        "This report is older than five minutes. Refresh before confirming a recovery plan."),
        "data-impact-stale", "warn"));
    }
    if (deadlinePassed()) {
      host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-expired",
        "The recorded recovery deadline has passed."), "data-impact-expired", "warn"));
    }
    if (!model.complete) {
      host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-partial",
        "Coverage is incomplete. Record changes cannot be verified, so zero risk is not implied: the migration administrator must review both systems before choosing a recovery plan."),
        "data-impact-partial", "warn"));
    }

    var routing = {
      id: "routing",
      count: model.surfaces.length,
      tone: model.surfaces.length ? "ready" : "pending",
      unresolved: false
    };
    host.appendChild(groupRow(routing,
      M.t("migration-rollback-impact-routing-pill", "Restored by rollback"),
      model.surfaces.length
        ? M.t("migration-rollback-impact-routing-detail",
          "{count} routed surfaces: {surfaces}.", {
            count: M.fmtInt(model.surfaces.length),
            surfaces: surfaceNames(model.surfaces)
          })
        : M.t("migration-rollback-impact-routing-none", "No switched surface is recorded for this job.")));

    if (model.complete) {
      model.groups.forEach(function (group) {
        host.appendChild(groupRow(group, M.fmtInt(group.count),
          group.detail ? M.t(group.detail, group.detailFallback) : ""));
      });
    } else {
      host.appendChild(groupRow({
        id: "unknown",
        count: null,
        tone: "pending",
        label: "migration-rollback-impact-unknown-group",
        fallback: "Scope not verified",
        unresolved: true,
        owner: model.unknownOwner,
        review: model.unknownReview
      }, M.t("migration-rollback-impact-not-verified", "Not verified"),
      M.t("migration-rollback-impact-unknown-detail",
        "One or both ledgers are missing, incomplete or untrusted. Records may still have changed on either side.")));
    }

    host.appendChild(note("gb-mig-note", M.t("migration-rollback-impact-no-reversal",
      "Destination edits are never reversed automatically. A rollback restores routing and SSO only; the data review stays with its owner."),
      "data-impact-no-reversal", "info"));
    return true;
  }

  M.cutoverImpact = { assess: assess, render: render, FRESH_MS: FRESH_MS };
})(window.GBMigration = window.GBMigration || {});
