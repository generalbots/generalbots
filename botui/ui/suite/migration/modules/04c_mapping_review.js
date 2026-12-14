"use strict";

/* #3545 — Plan review next to the source.
 *
 * One card joins the inventory snapshot and the destination map so the operator
 * sees what is moving and what it maps to before running a dry run. The change
 * summary is computed from 04_mapping.js `changes()`; nothing here writes to the
 * server or the target. The contextual chat handoff carries only the selected
 * step and the validation category — never a row, path, address or log line. */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function each(selector) {
    return Array.prototype.slice.call(document.querySelectorAll(selector));
  }

  function setText(selector, text, tone) {
    each(selector).forEach(function (node) {
      node.textContent = text;
      if (tone) node.setAttribute("data-tone", tone);
      else node.removeAttribute("data-tone");
    });
  }

  function validation() {
    if (state.engine && state.engine.checked && state.engine.available === false) {
      return {
        key: "unavailable",
        label: t("migration-plan-validation-unavailable", "Engine unavailable"),
        tone: "blocked"
      };
    }
    var status = state.dryRun ? state.dryRun.status : "none";
    if (status === "ready") {
      return { key: "ready", label: t("migration-plan-validation-ready", "Dry run: Go"), tone: "ready" };
    }
    if (status === "blocked") {
      return { key: "blocked", label: t("migration-plan-validation-blocked", "Dry run: No-go"), tone: "blocked" };
    }
    if (status === "stale") {
      return { key: "stale", label: t("migration-plan-validation-stale", "Dry run: out of date"), tone: "stale" };
    }
    if (status === "running") {
      return { key: "running", label: t("migration-plan-validation-running", "Dry run: validating"), tone: "pending" };
    }
    return { key: "none", label: t("migration-plan-validation-none", "Not validated"), tone: "pending" };
  }

  function sourceText() {
    var inventory = state.inventory || {};
    if (!inventory.snapshotId && !inventory.totals && !(inventory.items || []).length) {
      return t("migration-plan-source-empty", "No inventory snapshot loaded.");
    }
    var totals = inventory.totals || {};
    var count = M.pick(totals, ["items", "rows", "item_count", "count"], null);
    if (count === null) count = (inventory.items || []).length;
    var surfaces = (inventory.surfaces || []).length;
    return t("migration-plan-source-value",
      "Snapshot {snapshot} · {count} items across {surfaces} surfaces", {
        snapshot: inventory.snapshotId || "—",
        count: M.fmtInt(count || 0),
        surfaces: M.fmtInt(surfaces)
      });
  }

  function mappingText() {
    var rows = M.mapping && typeof M.mapping.rows === "function" ? M.mapping.rows() : [];
    var unresolved = rows.filter(function (row) {
      return M.mapping && typeof M.mapping.isUnmatched === "function" && M.mapping.isUnmatched(row);
    }).length;
    var version = state.mapping.version;
    var versionText = version === null || version === undefined
      ? t("migration-map-version-none", "Map not saved yet")
      : t("migration-map-version", "Map version {version}", { version: version });
    return t("migration-plan-mapping-value", "{version} · {mapped} mapped · {unresolved} unresolved", {
      version: versionText,
      mapped: M.fmtInt(rows.length - unresolved),
      unresolved: M.fmtInt(unresolved)
    });
  }

  function revisionText() {
    var version = state.mapping.version;
    return version === null || version === undefined
      ? t("migration-map-version-none", "Map not saved yet")
      : t("migration-map-version", "Map version {version}", { version: version });
  }

  function scopeText() {
    var scope = state.mapping.scope || {};
    if (!state.jobId && !scope.target) {
      return t("migration-plan-scope-none", "No job scope is selected.");
    }
    return t("migration-plan-scope-value", "Job {job} · target {target}", {
      job: state.jobId || scope.jobId || "—",
      target: scope.target || t("migration-plan-scope-unknown", "not reported")
    });
  }

  function changeText(changes) {
    var summary = changes || (M.mapping && typeof M.mapping.changes === "function"
      ? M.mapping.changes()
      : { added: [], changed: [], cleared: [], skipped: [], unresolved: [], total: 0 });
    if (!summary.total) {
      return t("migration-plan-no-changes", "No mapping change since the last save.");
    }
    return t("migration-plan-changes-summary",
      "{added} new · {changed} changed · {cleared} cleared · {skipped} skipped", {
        added: M.fmtInt(summary.added.length),
        changed: M.fmtInt(summary.changed.length),
        cleared: M.fmtInt(summary.cleared.length),
        skipped: M.fmtInt(summary.skipped.length)
      });
  }

  function render() {
    var check = validation();
    var changes = M.mapping && typeof M.mapping.changes === "function"
      ? M.mapping.changes()
      : { added: [], changed: [], cleared: [], skipped: [], unresolved: [], total: 0 };
    var unresolved = changes.unresolved.length;

    setText("[data-plan-source]", sourceText());
    setText("[data-plan-mapping]", mappingText());
    setText("[data-plan-revision]", revisionText());
    setText("[data-plan-scope]", scopeText());
    setText("[data-plan-changes]", changeText(changes), changes.total ? "warn" : "ok");
    setText("[data-dryrun-changes]", changeText(changes), changes.total ? "warn" : "ok");
    setText("[data-plan-unresolved]", unresolved
      ? t("migration-plan-unresolved", "{count} unresolved field(s) need a decision.", {
        count: M.fmtInt(unresolved)
      })
      : t("migration-plan-resolved", "Every field has a decision."),
      unresolved ? "warn" : "ok");

    each("[data-plan-validation]").forEach(function (node) {
      node.textContent = check.label;
      node.setAttribute("data-state", check.tone);
    });
    each("[data-plan-review]").forEach(function (node) {
      node.setAttribute("data-validation", check.key);
      node.setAttribute("data-unresolved", String(unresolved));
    });
    each('[data-action="plan-explain"]').forEach(function (node) {
      node.disabled = unresolved === 0;
      node.setAttribute("title", unresolved
        ? t("migration-chat-explain", "Explain this mapping warning")
        : t("migration-plan-resolved", "Every field has a decision."));
    });
  }

  function categoryLabel(category) {
    if (category === "blocking") return t("migration-conflict-blocking", "Blocking");
    if (category === "warning") return t("migration-conflict-warning", "Warning");
    return t("migration-conflict-info", "Info");
  }

  function stepLabel(step) {
    if (step === "mapping") return t("migration-tab-mapping", "Mapping");
    if (step === "dryrun") return t("migration-tab-dryrun", "Dry run");
    return t("migration-eyebrow", "Migration");
  }

  /* Re-resolve the reference at handoff time. The server is the authority on
   * whether this administrator may still read the job; no row or path is sent. */
  function recheck() {
    if (state.source === "preview") return Promise.resolve({ allowed: true });
    if (!state.jobId) {
      return Promise.resolve({
        allowed: false,
        message: t("migration-no-job",
          "No migration job selected. Open this console from a job or add ?job=<id> to the address.")
      });
    }
    if (!M.api || typeof M.api.getJob !== "function") {
      return Promise.resolve({ allowed: false, message: t("migration-engine-unknown",
        "The migration engine did not answer.") });
    }
    return M.api.getJob().then(function () {
      return { allowed: true };
    }).catch(function (error) {
      return { allowed: false, message: M.api.describe(error) };
    });
  }

  function openExplain(step, category) {
    var chat = window.GBEntityChat;
    if (!chat || typeof chat.mount !== "function") {
      M.status(t("migration-chat-unavailable", "Chat is not available in this window."), "error");
      return null;
    }
    var context = t("migration-chat-context", "Step: {step} · Validation: {category}", {
      step: stepLabel(step),
      category: categoryLabel(category)
    });
    return chat.mount({
      title: t("migration-chat-explain", "Explain this mapping warning"),
      entity: { type: "app", id: "migration", name: t("migration-eyebrow", "Migration") },
      context: context,
      question: t("migration-chat-explain", "Explain this mapping warning"),
      id: "migration-" + (step || "warning"),
      recheck: recheck
    });
  }

  function explainButton(conflict, step) {
    var category = conflict && conflict.class ? conflict.class : "info";
    var button = M.el("button", "gb-mig-btn gb-mig-btn-quiet",
      t("migration-chat-explain", "Explain this mapping warning"));
    button.type = "button";
    button.setAttribute("data-explain-warning", category);
    button.setAttribute("data-explain-step", step || "dryrun");
    button.setAttribute("aria-label", t("migration-chat-explain",
      "Explain this mapping warning"));
    button.addEventListener("click", function () {
      openExplain(step, category);
    });
    return button;
  }

  function focusReview() {
    var card = document.querySelector("[data-plan-review]");
    if (!card) return false;
    card.setAttribute("tabindex", "-1");
    if (typeof card.focus === "function") card.focus({ preventScroll: true });
    if (typeof card.scrollIntoView === "function") card.scrollIntoView({ block: "nearest" });
    return true;
  }

  M.mappingReview = {
    render: render,
    validation: validation,
    sourceText: sourceText,
    mappingText: mappingText,
    scopeText: scopeText,
    changeText: changeText,
    explainButton: explainButton,
    openExplain: openExplain,
    recheck: recheck,
    focusReview: focusReview
  };
})(window.GBMigration = window.GBMigration || {});
