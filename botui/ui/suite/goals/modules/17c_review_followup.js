// #4222 — open result detail, preview-confirmed recovery task assignment,
// ordinary work vs actual approvals, reassignment and impact verification.
(function (app) {
  "use strict";
  const { t, escapeHtml } = app;
  let current = null;
  let pendingProposal = null;
  let preview = null;
  function view() { return app.followupView || {}; }

  function tr(key, fallback, params) {
    let value = "";
    try { value = typeof t === "function" ? t(key, fallback, params) : ""; } catch (error) { value = ""; }
    const text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function when(value) {
    if (!value) return tr("goals-review-no-data", "No data");
    if (typeof app.formatDate === "function") {
      const formatted = app.formatDate(value);
      if (formatted) return formatted;
    }
    return String(value);
  }

  function num(value, unit) {
    if (value === null || value === undefined || value === "") return "—";
    const numeric = Number(value);
    const text = Number.isFinite(numeric) ? String(Math.round(numeric * 100) / 100) : String(value);
    return unit ? text + " " + unit : text;
  }

  function host() { return document.getElementById("goals-modal"); }

  function closeReviewModal() {
    const node = host();
    if (node) node.innerHTML = "";
    current = null;
    pendingProposal = null;
    preview = null;
  }

  function verificationLabel(verification) {
    const status = verification && verification.status;
    if (status === "verified") {
      return tr("goals-followup-verified", "Verified by a trusted reading of {value} on {when}", {
        value: num(verification.observed_value), when: when(verification.verified_at),
      });
    }
    if (status === "not_verified") {
      return tr("goals-followup-not-verified", "A trusted reading of {value} did not reach the expected {expected}", {
        value: num(verification.observed_value), expected: num(verification.expected_value),
      });
    }
    if (status === "pending_reading") {
      return tr("goals-followup-pending-reading", "Waiting for a subsequent trusted reading; expected {expected}", {
        expected: num(verification.expected_value),
      });
    }
    if (status === "unverifiable") {
      return tr("goals-followup-unverifiable", "This follow-up has no measurable target to verify.");
    }
    return tr("goals-followup-in-progress", "In progress — completing the task alone does not verify impact");
  }

  function stableKey(keyResultId, fields) {
    const source = [keyResultId, fields.assignee_id, fields.due_date || "", fields.action,
      fields.expected_value, fields.expected_change || ""].join("|");
    // Deterministic FNV-1a style 32-bit hashes (two seeds) so the same
    // proposal opened again or retried later reuses one idempotency key.
    const hash = (seed) => {
      let value = seed >>> 0;
      for (let index = 0; index < source.length; index += 1) {
        value ^= source.charCodeAt(index);
        value = Math.imul(value, 16777619) >>> 0;
      }
      return value.toString(36);
    };
    return "followup-" + hash(2166136261) + hash(374761393);
  }

  function buildAssignmentPreview(context, draft, keepKey) {
    const kr = (context && context.key_result) || {};
    const expected = draft.expected_value === "" || draft.expected_value === undefined ||
      draft.expected_value === null ? Number(kr.target) : Number(draft.expected_value);
    const baseline = Number(kr.baseline);
    const direction = expected >= baseline ? "increase" : "decrease";
    const fields = {
      title: String(draft.action || "").trim(),
      action: String(draft.action || "").trim(),
      assignee_id: draft.assignee_id,
      due_date: draft.due_date || null,
      expected_value: expected,
      expected_change: String(draft.expected_change || "").trim(),
      evidence_note: String(draft.evidence_note || "").trim(),
      idempotency_key: keepKey || stableKey(kr.id, draft),
      mode: draft.mode || "task",
      confirmed: false,
    };
    return {
      payload: fields,
      summary: {
        title: fields.title || tr("goals-followup-default-action", "Recover key result"),
        assignee: (context.assignees || []).find((entry) => String(entry.id) === String(fields.assignee_id)) || null,
        expected_value: expected,
        expected_delta: expected - Number(kr.current),
        direction: direction,
        expected_change: fields.expected_change || tr("goals-followup-default-change", "Reach {value} {unit}", {
          value: num(expected), unit: kr.unit || "",
        }),
        due_date: fields.due_date,
        supporting_evidence: {
          current: kr.current,
          target: kr.target,
          baseline: kr.baseline,
          last_evidence_at: kr.last_evidence_at,
          last_evidence_source: kr.last_evidence_source,
          trend: kr.trend,
        },
        requires_preview: true,
        requires_approval: fields.mode !== "task",
      },
    };
  }

  function renderContext(context, options) {
    const node = host();
    if (!node || !context || !context.key_result) return;
    const kr = context.key_result;
    const unit = kr.unit ? escapeHtml(kr.unit) : "";
    const trend = kr.trend === null || kr.trend === undefined
      ? "—" : (kr.trend >= 0 ? "▲ +" : "▼ ") + escapeHtml(String(kr.trend));
    const evidenceDate = kr.last_evidence_at
      ? escapeHtml(when(kr.last_evidence_at)) + (kr.last_evidence_source ? " · " + escapeHtml(kr.last_evidence_source) : "")
      : '<span class="review-missing">' + escapeHtml(tr("goals-review-no-data", "No data")) + "</span>";
    const proposal = (options && options.proposal) || pendingProposal || {};
    node.innerHTML = '<div class="goals-outcome-modal goals-followup-modal" role="dialog" aria-modal="true" ' +
      'aria-labelledby="goals-followup-heading" data-key-result-id="' + escapeHtml(kr.id) + '">' +
      '<div class="modal-header"><h3 id="goals-followup-heading">' +
      escapeHtml(tr("goals-followup-title", "Result detail")) + "</h3>" +
      '<button class="btn-close" type="button" data-followup-close="1" aria-label="' +
      escapeHtml(tr("action-close", "Close")) + '">&times;</button></div>' +
      '<p class="goals-outcome-goal">' + escapeHtml(kr.objective_title || "") + " › <strong>" +
      escapeHtml(kr.title || "") + "</strong></p>" +
      '<dl class="review-facts goals-followup-facts">' +
      view().fact(tr("goals-review-baseline", "Baseline"), escapeHtml(num(kr.baseline)) + " " + unit) +
      view().fact(tr("goals-review-current", "Current"), escapeHtml(num(kr.current)) + " " + unit) +
      view().fact(tr("goals-review-target", "Target"), escapeHtml(num(kr.target)) + " " + unit) +
      view().fact(tr("goals-review-trend", "Trend"), trend + " " + unit) +
      view().fact(tr("goals-review-owner", "Owner"), escapeHtml(kr.owner_name || tr("goals-unassigned", "Unassigned"))) +
      view().fact(tr("goals-kr-due", "Due"), escapeHtml(kr.due_date ? when(kr.due_date) : "—")) +
      view().fact(tr("goals-review-evidence", "Last evidence"), evidenceDate) +
      "</dl>" +
      "<h4>" + escapeHtml(tr("goals-followup-evidence-title", "Evidence")) + "</h4>" + view().evidenceHtml(context) +
      view().approvalsHtml(context) +
      "<h4>" + escapeHtml(tr("goals-followup-work-title", "Work in progress")) + "</h4>" + view().tasksHtml(context) +
      '<div class="goals-followup-assign-host">' +
      view().assignFormHtml(context, proposal) + "</div>" +
      '<p class="goals-outcome-status goals-followup-status" role="status" aria-live="polite" aria-atomic="true"></p>' +
      "</div>";
    const heading = node.querySelector("#goals-followup-heading");
    if (heading && heading.focus) heading.focus();
  }

  async function loadContext(keyResultId, options) {
    const node = host();
    if (!node) return;
    node.innerHTML = '<div class="goals-outcome-modal" role="dialog" aria-modal="true"><p class="empty-message">' +
      escapeHtml(tr("goals-review-loading", "Loading the weekly review…")) + "</p></div>";
    try {
      const response = await fetch(
        "/api/goals/key-results/" + encodeURIComponent(keyResultId) + "/review-context",
        { credentials: "include" },
      );
      if (!response.ok) throw new Error("HTTP " + response.status);
      const context = await response.json();
      if (!context || !context.key_result) throw new Error("invalid payload");
      current = { keyResultId, context };
      preview = null;
      renderContext(context, options || {});
      if (options && options.autoPreview) {
        const proposal = options.proposal || pendingProposal || {};
        const firstAssignee = (context.assignees || [])[0] || {};
        showPreview({
          action: proposal.action || tr("goals-followup-propose-action", "Recover {title}", {
            title: context.key_result.title || "",
          }),
          assignee_id: firstAssignee.id || "",
          due_date: null,
          expected_value: proposal.expected_value === undefined ? context.key_result.target : proposal.expected_value,
          expected_change: proposal.expected_change || "",
          evidence_note: "",
          mode: "task",
        });
      }
    } catch (error) {
      console.error("Failed to load the review result:", error);
      node.innerHTML = '<div class="goals-outcome-modal" role="dialog" aria-modal="true">' +
        '<p class="empty-message" role="status">' +
        escapeHtml(tr("goals-review-error", "The review could not be loaded.")) + "</p>" +
        '<button class="btn-runs" type="button" data-followup-close="1">' +
        escapeHtml(tr("action-close", "Close")) + "</button></div>";
    }
  }

  function openReviewResult(keyResultId, item) {
    if (!keyResultId) return;
    const proposal = item && item.recovery_proposal ? item.recovery_proposal : null;
    pendingProposal = proposal;
    loadContext(keyResultId, { proposal });
  }

  function requestRecovery(keyResultId, proposal, decision, entry) {
    if (!keyResultId) return;
    const item = entry && entry.item ? entry.item : entry;
    const derived = proposal && proposal.expected_value !== undefined ? proposal : {
      expected_value: item ? item.target : undefined,
      expected_change: decision && decision.expected_change,
      action: decision && decision.key_result_title
        ? tr("goals-followup-propose-action", "Recover {title}", { title: decision.key_result_title }) : "",
    };
    pendingProposal = derived;
    loadContext(keyResultId, { proposal: derived, autoPreview: true });
  }

  function setStatus(message, kind) {
    const node = host();
    if (!node) return;
    const region = node.querySelector(".goals-followup-status");
    if (region) {
      region.textContent = message || "";
      region.dataset.kind = kind || "";
    }
  }

  function collectDraft(node) {
    const value = (name) => {
      const field = node.querySelector("[name=" + name + "]");
      return field ? field.value : "";
    };
    return {
      action: value("followup_action"),
      assignee_id: value("followup_assignee"),
      due_date: value("followup_due_date") || null,
      expected_value: value("followup_expected"),
      expected_change: value("followup_change"),
      evidence_note: value("followup_evidence"),
      mode: "task",
    };
  }

  function showPreview(draft) {
    if (!current) return;
    const built = buildAssignmentPreview(current.context, draft, null);
    preview = built;
    const node = host();
    if (!node) return;
    const holder = node.querySelector(".goals-followup-preview-host") || node;
    const hostNode = node.querySelector(".goals-followup-assign-host") || node.querySelector(".goals-followup-modal");
    if (hostNode && !node.querySelector(".goals-followup-preview")) {
      const wrapper = document.createElement("div");
      wrapper.className = "goals-followup-preview-host";
      wrapper.innerHTML = view().previewHtml(built);
      const form = node.querySelector("[data-followup-form=assign]");
      if (form && form.parentNode) form.parentNode.insertBefore(wrapper, form);
      else hostNode.appendChild(wrapper);
    } else if (holder) {
      holder.innerHTML = view().previewHtml(built);
    }
  }

  async function postJson(url, payload) {
    const headers = { "Content-Type": "application/json" };
    const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    const response = await fetch(url, {
      method: "POST",
      credentials: "include",
      headers: headers,
      body: JSON.stringify(payload),
    });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(body.code || body.reason || body.error || ("HTTP " + response.status));
    return body;
  }

  async function confirmAssignment(button) {
    if (!current || !preview) return;
    const payload = Object.assign({}, preview.payload, { confirmed: true });
    if (button) button.disabled = true;
    setStatus(tr("goals-followup-saving", "Creating the follow-up task…"), "loading");
    try {
      const saved = await postJson(
        "/api/goals/key-results/" + encodeURIComponent(current.keyResultId) + "/followups",
        payload,
      );
      document.dispatchEvent(new CustomEvent("goals:autotask-updated", {
        detail: { key_result_id: current.keyResultId },
      }));
      await loadContext(current.keyResultId, {});
      setStatus(
        saved.duplicate
          ? tr("goals-followup-duplicate", "This follow-up was already assigned.")
          : tr("goals-followup-assigned", "Follow-up assigned."),
        "success",
      );
    } catch (error) {
      if (button) button.disabled = false;
      const message = String(error.message || "");
      setStatus(
        message === "preview_confirmation_required"
          ? tr("goals-followup-confirm-required", "Preview and confirm before assigning.")
          : tr("goals-followup-save-failed", "The follow-up could not be saved. Retry to reuse the same task."),
        "error",
      );
    }
  }

  async function confirmReassign(taskId, node) {
    if (!current || !taskId) return;
    const assignee = node.querySelector("[name=reassign_assignee]");
    const reason = node.querySelector("[name=reassign_reason]");
    if (!assignee || !assignee.value) return;
    const button = node.querySelector("[data-followup-reassign-confirm]");
    if (button) button.disabled = true;
    setStatus(tr("goals-followup-reassigning", "Reassigning…"), "loading");
    try {
      await postJson("/api/goals/followups/" + encodeURIComponent(taskId) + "/reassign", {
        assignee_id: assignee.value,
        reason: reason ? reason.value : "",
      });
      document.dispatchEvent(new CustomEvent("goals:autotask-updated", {
        detail: { key_result_id: current.keyResultId },
      }));
      await loadContext(current.keyResultId, {});
      setStatus(tr("goals-followup-reassigned", "Follow-up reassigned."), "success");
    } catch (error) {
      if (button) button.disabled = false;
      setStatus(tr("goals-followup-reassign-failed", "The follow-up could not be reassigned."), "error");
    }
  }

  document.addEventListener("click", (event) => {
    const target = event.target;
    if (!target || !target.closest || !host()) return;
    if (target.closest("[data-followup-close]")) {
      event.preventDefault();
      closeReviewModal();
      return;
    }
    const task = target.closest("[data-task-id]");
    if (task && target.closest(".goals-followup-modal") && typeof window.openDeepLink === "function") {
      event.preventDefault();
      window.openDeepLink("tasks", { task_id: task.getAttribute("data-task-id") });
      return;
    }
    const run = target.closest("[data-followup-run]");
    if (run) {
      event.preventDefault();
      if (typeof app.openRunsForKeyResult === "function") {
        app.openRunsForKeyResult(run.getAttribute("data-followup-key"), "");
      }
      return;
    }
    const checkIn = target.closest("[data-followup-checkin]");
    if (checkIn) {
      event.preventDefault();
      if (typeof app.closeAutotaskOutcome === "function") app.closeAutotaskOutcome();
      closeReviewModal();
      if (typeof app.openCheckIn === "function") app.openCheckIn(checkIn.getAttribute("data-followup-checkin"));
      else if (typeof window.checkIn === "function") window.checkIn(checkIn.getAttribute("data-followup-checkin"));
      return;
    }
    if (target.closest("[data-followup-preview]")) {
      event.preventDefault();
      const node = host();
      if (node && current) showPreview(collectDraft(node));
      return;
    }
    if (target.closest("[data-followup-edit]")) {
      event.preventDefault();
      const previewBox = host() && host().querySelector(".goals-followup-preview-host");
      if (previewBox) previewBox.innerHTML = "";
      preview = null;
      return;
    }
    if (target.closest("[data-followup-confirm]")) {
      event.preventDefault();
      confirmAssignment(target.closest("[data-followup-confirm]"));
      return;
    }
    const reassign = target.closest("[data-followup-reassign]");
    if (reassign) {
      event.preventDefault();
      if (!current) return;
      const holder = host();
      if (!holder) return;
      const existing = holder.querySelector(".goals-followup-reassign-host");
      const targetHost = existing || holder.querySelector(".goals-followup-assign-host");
      if (targetHost) targetHost.innerHTML = view().reassignFormHtml(current.context, reassign.getAttribute("data-followup-reassign"));
      return;
    }
    if (target.closest("[data-followup-reassign-confirm]")) {
      event.preventDefault();
      const form = target.closest("[data-followup-form=reassign]");
      if (form) confirmReassign(form.getAttribute("data-followup-task"), form);
      return;
    }
    if (target.closest("[data-followup-back]")) {
      event.preventDefault();
      if (current) renderContext(current.context, {});
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && host() && host().innerHTML) closeReviewModal();
  });

  Object.assign(app, {
    openReviewResult,
    requestRecovery,
    closeReviewModal,
    buildAssignmentPreview,
    followupVerificationLabel: verificationLabel,
  });
})(window.__gbGoals = window.__gbGoals || {});
