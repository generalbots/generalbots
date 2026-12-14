// #3375 — the AutoTask outcome of a key result.
//
// Opens from a key result row and answers the review contract: the bound task,
// the last run, the ledger evidence, the next run and the responsible owner.
// A proposal is shown only when a checkpoint succeeded with a measured value
// and the run has no explicit auto-update policy; Apply persists it as an
// audited check-in, Reverse restores the previous value with a new row.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  let currentKeyResult = "";

  function tr(key, fallback, params) {
    let value = "";
    try {
      value = typeof t === "function" ? t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    const text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function host() {
    return document.getElementById("goals-modal");
  }

  function close() {
    const node = host();
    if (!node) return;
    node.innerHTML = "";
    node.classList.remove("open");
    currentKeyResult = "";
  }

  function when(value) {
    if (!value) return "—";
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

  function sourceLabel(source) {
    return {
      manual: ["goals-outcome-source-manual", "Manual"],
      auto: ["goals-outcome-source-auto", "Automatic"],
      demo: ["goals-outcome-source-demo", "Demo"],
      review: ["goals-outcome-source-review", "Reviewed"],
      review_correction: ["goals-outcome-source-correction", "Corrected"],
      review_reversal: ["goals-outcome-source-reversal", "Reversed"],
      import: ["goals-outcome-source-import", "Import"],
    }[source] || [source, source];
  }

  function taskLink(task) {
    if (!task || !task.id) return "";
    return '<a class="goals-outcome-task" href="/tasks?task_id=' + encodeURIComponent(task.id) +
      '" data-task-id="' + escapeHtml(task.id) + '">' +
      escapeHtml(tr("goals-outcome-open-task", "Open the bound task")) +
      " — " + escapeHtml(task.title) + "</a>";
  }

  function evidenceHtml(evidence) {
    if (!evidence || !evidence.length) {
      return '<p class="empty-message">' +
        escapeHtml(tr("goals-outcome-no-evidence", "This run has not recorded a checkpoint yet.")) + "</p>";
    }
    return '<ul class="goals-outcome-evidence" role="list">' + evidence.map((entry) => {
      const applied = entry.applied
        ? '<span class="outcome-chip">' + escapeHtml(tr("goals-outcome-applied", "Applied")) + "</span>"
        : (entry.checkin_source
          ? '<span class="outcome-chip">' + escapeHtml(tr("goals-outcome-source-auto", "Automatic")) + "</span>"
          : "");
      return '<li class="outcome-evidence-item" data-slot="' + escapeHtml(String(entry.slot)) + '">' +
        '<span class="outcome-evidence-when">' + escapeHtml(when(entry.finished_at || entry.started_at)) + "</span> " +
        '<span class="outcome-evidence-value">' + escapeHtml(num(entry.value)) + "</span> " +
        '<span class="outcome-evidence-outcome">' + escapeHtml(entry.outcome) + "</span> " +
        applied + (entry.output ? '<span class="outcome-evidence-output">' + escapeHtml(entry.output) + "</span>" : "") +
        "</li>";
    }).join("") + "</ul>";
  }

  function historyHtml(history) {
    if (!history || !history.length) return "";
    return '<h4>' + escapeHtml(tr("goals-outcome-history", "History")) + "</h4>" +
      '<ul class="goals-outcome-history" role="list">' + history.map((entry) => {
        const label = sourceLabel(entry.source);
        const reversible = !entry.reversed &&
          (entry.source === "review" || entry.source === "auto" || entry.source === "review_correction");
        return '<li class="outcome-history-item" data-source="' + escapeHtml(entry.source) + '">' +
          '<span class="outcome-chip">' + escapeHtml(tr(label[0], label[1])) + "</span> " +
          '<span class="outcome-history-value">' + escapeHtml(num(entry.previous_value)) + " → " +
          escapeHtml(num(entry.new_value)) + "</span> " +
          '<span class="outcome-history-when">' + escapeHtml(when(entry.created_at)) + "</span>" +
          (entry.note ? '<p class="outcome-history-note">' + escapeHtml(entry.note) + "</p>" : "") +
          (reversible ? '<button class="btn-run" type="button" data-outcome-reverse="' +
            escapeHtml(entry.id) + '">' + escapeHtml(tr("goals-outcome-reverse", "Reverse")) + "</button>" : "") +
          "</li>";
      }).join("") + "</ul>";
  }

  function proposalHtml(data, kr) {
    const proposal = data.proposal;
    if (!proposal) {
      return '<p class="empty-message">' + escapeHtml(tr(
        "goals-outcome-no-proposal",
        "No measured change is waiting for review. A successful run without a number adds nothing.",
      )) + "</p>";
    }
    const unit = proposal.unit || "";
    const previous = proposal.previous_value;
    const proposed = proposal.value;
    return '<div class="goals-outcome-proposal" data-proposal-slot="' +
      escapeHtml(String(proposal.slot)) + '" data-proposal-value="' +
      escapeHtml(proposed === null || proposed === undefined ? "" : String(proposed)) +
      '" data-outcome-run-id="' +
      escapeHtml(String(proposal.run_id || "")) + '">' +
      '<p class="outcome-proposal-title">' + escapeHtml(tr(
        "goals-outcome-proposal-title",
        "Measured change from run { $run } checkpoint { $slot }",
        { run: String(proposal.run_id || "").slice(0, 8), slot: proposal.slot },
      )) + "</p>" +
      '<p class="outcome-proposal-detail">' + escapeHtml(tr(
        "goals-outcome-proposal-detail",
        "{ $previous } → { $proposed } { $unit } · measured { $when }",
        {
          previous: num(previous),
          proposed: num(proposed),
          unit: unit,
          when: when(proposal.measured_at),
        },
      )) + "</p>" +
      '<dl class="review-facts goals-outcome-proposal-facts">' +
      '<div><dt>' + escapeHtml(tr("goals-outcome-expected", "Expected outcome")) + "</dt><dd>" +
      escapeHtml(num(previous) + " → " + num(proposed) + (unit ? " " + unit : "")) + "</dd></div>" +
      '<div><dt>' + escapeHtml(tr("goals-outcome-scope", "Scope")) + "</dt><dd>" +
      escapeHtml(tr("goals-outcome-scope-value", "Key result {title}, checkpoint {slot}", {
        title: (kr && kr.title) || "—",
        slot: proposal.slot,
      })) + "</dd></div>" +
      '<div><dt>' + escapeHtml(tr("goals-outcome-approval", "Approval status")) + "</dt><dd>" +
      escapeHtml(data.can_apply
        ? tr("goals-outcome-approval-waiting", "Waiting for review")
        : tr("goals-outcome-approval-readonly", "Read-only — another owner must approve")) + "</dd></div></dl>" +
      (proposal.output ? '<pre class="outcome-proposal-evidence">' +
        escapeHtml(proposal.output) + "</pre>" : "") +
      '<label class="outcome-field">' + escapeHtml(tr("goals-outcome-value", "Check-in value")) +
      '<input type="number" step="any" name="outcome_value" value="' +
      escapeHtml(proposed === null || proposed === undefined ? "" : String(proposed)) +
      '"' + (data.can_apply ? "" : " disabled") + " /></label>" +
      '<label class="outcome-field">' + escapeHtml(tr("goals-outcome-note", "Review note")) +
      '<input type="text" name="outcome_note" maxlength="400"' +
      (data.can_apply ? "" : " disabled") + " /></label>" +
      (data.can_apply
        ? '<button class="btn-primary" type="button" data-outcome-apply="1">' +
          escapeHtml(tr("goals-outcome-apply", "Apply as check-in")) + "</button>"
        : '<p class="empty-message">' + escapeHtml(tr(
          "goals-outcome-readonly",
          "Only the key result or objective owner can confirm this outcome.",
        )) + "</p>") +
      "</div>";
  }

  function render(data) {
    const node = host();
    if (!node) return;
    const kr = data.key_result || {};
    const run = data.run;
    const unit = kr.unit || "";
    const facts = [
      ["goals-review-baseline", "Baseline", num(kr.baseline)],
      ["goals-review-current", "Current", num(kr.current)],
      ["goals-review-target", "Target", num(kr.target)],
    ].map((row) => "<div><dt>" + escapeHtml(tr(row[0], row[1])) + "</dt><dd>" +
      escapeHtml(row[2]) + (unit ? " " + escapeHtml(unit) : "") + "</dd></div>").join("");
    const runFacts = run
      ? "<div><dt>" + escapeHtml(tr("goals-outcome-run-status", "Run status")) + "</dt><dd>" +
        escapeHtml(run.status) + (run.reason ? " · " + escapeHtml(run.reason) : "") + "</dd></div>" +
        "<div><dt>" + escapeHtml(tr("goals-outcome-last-run", "Last run")) + "</dt><dd>" +
        escapeHtml(when(run.last_run_at)) + "</dd></div>" +
        "<div><dt>" + escapeHtml(tr("goals-outcome-next-run", "Next run")) + "</dt><dd>" +
        escapeHtml(when(run.next_run_at)) + "</dd></div>"
      : "<div><dt>" + escapeHtml(tr("goals-outcome-run-status", "Run status")) + "</dt><dd>" +
        escapeHtml(tr("goals-outcome-no-run", "No AutoTask bound yet.")) + "</dd></div>";
    node.innerHTML = '<div class="goals-outcome-modal" role="dialog" aria-modal="true" ' +
      'aria-labelledby="goals-outcome-heading">' +
      '<div class="modal-header"><h3 id="goals-outcome-heading">' +
      escapeHtml(tr("goals-outcome-title", "AutoTask outcome")) + "</h3>" +
      '<button class="btn-close" type="button" data-outcome-close="1" aria-label="' +
      escapeHtml(tr("action-close", "Close")) + '">&times;</button></div>' +
      '<p class="goals-outcome-goal">' + escapeHtml(kr.objective_title || "") +
      " › <strong>" + escapeHtml(kr.title || "") + "</strong></p>" +
      '<p class="goals-outcome-owner">' + escapeHtml(tr("goals-review-owner", "Owner")) + ": " +
      escapeHtml(kr.owner_name || tr("goals-unassigned", "Unassigned")) + "</p>" +
      '<dl class="review-facts goals-outcome-facts">' + facts + "</dl>" +
      '<dl class="review-facts goals-outcome-facts">' + runFacts + "</dl>" +
      taskLink(data.task) +
      "<h4>" + escapeHtml(tr("goals-outcome-proposal", "Waiting for review")) + "</h4>" +
      proposalHtml(data, kr) +
      "<h4>" + escapeHtml(tr("goals-outcome-evidence-title", "Evidence")) + "</h4>" +
      evidenceHtml(data.evidence) +
      historyHtml(data.history) +
      '<p class="goals-outcome-status" role="status" aria-live="polite" aria-atomic="true"></p>' +
      "</div>";
    const closeButton = node.querySelector("[data-outcome-close]");
    if (closeButton) closeButton.focus();
  }

  function setStatus(message, kind) {
    const node = host();
    if (!node) return;
    const region = node.querySelector(".goals-outcome-status");
    if (!region) return;
    region.textContent = message || "";
    region.dataset.kind = kind || "";
  }

  function setStatusCheckIn(message, checkInId) {
    const node = host();
    if (!node) return;
    const region = node.querySelector(".goals-outcome-status");
    if (!region) return;
    region.textContent = message + " ";
    if (!checkInId) return;
    const link = document.createElement("button");
    link.type = "button";
    link.className = "btn-secondary";
    link.setAttribute("data-outcome-checkin", checkInId);
    link.textContent = tr("goals-outcome-checkin-link", "View the linked check-in");
    region.appendChild(link);
    region.dataset.kind = "success";
  }

  async function load(keyResultId) {
    const node = host();
    if (!node) return;
    // #3508 — switching key results invalidates the open approval before the
    // new read starts: an Apply click can never target the previous proposal.
    if (currentKeyResult && currentKeyResult !== String(keyResultId)) node.innerHTML = "";
    currentKeyResult = String(keyResultId);
    node.innerHTML = '<div class="goals-outcome-modal" role="dialog" aria-modal="true">' +
      '<p class="empty-message">' + escapeHtml(tr("goals-outcome-loading", "Loading the outcome…")) +
      "</p></div>";
    try {
      const response = await fetch(
        "/api/goals/key-results/" + encodeURIComponent(keyResultId) + "/autotask",
        { credentials: "include" },
      );
      if (!response.ok) throw new Error("HTTP " + response.status);
      const data = await response.json();
      if (!data || !data.key_result) throw new Error("invalid payload");
      currentKeyResult = keyResultId;
      render(data);
    } catch (error) {
      console.error("Failed to load the AutoTask outcome:", error);
      const current = host();
      if (current) {
        current.innerHTML = '<div class="goals-outcome-modal" role="dialog" aria-modal="true">' +
          '<p class="empty-message" role="status">' +
          escapeHtml(tr("goals-outcome-error", "The AutoTask outcome could not be loaded.")) +
          '</p><button class="btn-runs" type="button" data-outcome-close="1">' +
          escapeHtml(tr("action-close", "Close")) + "</button></div>";
      }
    }
  }

  function open(keyResultId) {
    if (!keyResultId) return;
    load(keyResultId);
  }

  async function post(url, payload) {
    const response = await fetch(url, {
      method: "POST",
      credentials: "include",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) {
      const code = body && (body.code || body.reason || body.error);
      throw new Error(code || "HTTP " + response.status);
    }
    return body;
  }

  async function apply() {
    const node = host();
    if (!node || !currentKeyResult) return;
    const form = node.querySelector(".goals-outcome-proposal");
    if (!form) return;
    const button = form.querySelector("[data-outcome-apply]");
    const slot = Number(form.getAttribute("data-proposal-slot"));
    const runId = form.getAttribute("data-outcome-run-id") || "";
    const valueInput = form.querySelector("[name=outcome_value]");
    const noteInput = form.querySelector("[name=outcome_note]");
    // Omitting the value approves the measurement; the server only audits a
    // correction when the number actually differs (#3375).
    let value;
    if (valueInput && valueInput.value !== "") {
      const typed = Number(valueInput.value);
      const proposedText = form.getAttribute("data-proposal-value");
      const proposed = proposedText === null || proposedText === "" ? NaN : Number(proposedText);
      if (Number.isFinite(typed) && !(Number.isFinite(proposed) && typed === proposed)) {
        value = typed;
      }
    }
    if (button) button.disabled = true;
    setStatus(tr("goals-outcome-applying", "Saving the check-in…"), "loading");
    try {
      const saved = await post(
        "/api/goals/key-results/" + encodeURIComponent(currentKeyResult) + "/autotask/apply",
        {
          run_id: runId,
          slot: slot,
          value: value,
          note: noteInput ? noteInput.value : "",
        },
      );
      document.dispatchEvent(new CustomEvent("goals:autotask-updated", {
        detail: { key_result_id: currentKeyResult },
      }));
      await load(currentKeyResult);
      // #3508 — the accepted run points at the check-in it created.
      setStatusCheckIn(
        tr("goals-outcome-applied-ok", "Check-in saved."),
        saved && saved.check_in_id,
      );
    } catch (error) {
      if (button) button.disabled = false;
      const message = String(error.message || "");
      setStatus(
        message === "already_applied"
          ? tr("goals-outcome-already", "This outcome was already applied.")
          : tr("goals-outcome-apply-failed", "The check-in could not be saved."),
        "error",
      );
    }
  }

  async function reverse(checkInId) {
    if (!currentKeyResult || !checkInId) return;
    setStatus(tr("goals-outcome-reversing", "Reversing the outcome…"), "loading");
    try {
      await post(
        "/api/goals/key-results/" + encodeURIComponent(currentKeyResult) + "/autotask/reverse",
        { check_in_id: checkInId },
      );
      document.dispatchEvent(new CustomEvent("goals:autotask-updated", {
        detail: { key_result_id: currentKeyResult },
      }));
      await load(currentKeyResult);
      setStatus(tr("goals-outcome-reversed-ok", "Outcome reversed."), "success");
    } catch (error) {
      setStatus(tr("goals-outcome-reverse-failed", "The outcome could not be reversed."), "error");
    }
  }

  document.addEventListener("click", (event) => {
    const target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("[data-outcome-close]")) {
      close();
      return;
    }
    const linkedCheckIn = target.closest("[data-outcome-checkin]");
    if (linkedCheckIn) {
      event.preventDefault();
      const keyResult = currentKeyResult;
      const checkInId = linkedCheckIn.getAttribute("data-outcome-checkin");
      close();
      if (window.GBGoalsKeyResultPanel && keyResult) {
        window.GBGoalsKeyResultPanel.select(keyResult);
        window.setTimeout(function () {
          const row = document.querySelector('.kr-history-item[data-checkin-id="' + checkInId + '"]');
          if (row) {
            row.scrollIntoView({ block: "nearest" });
            row.classList.add("is-linked");
          }
        }, 400);
      }
      return;
    }
    const task = target.closest("[data-task-id]");
    if (task && typeof window.openDeepLink === "function") {
      event.preventDefault();
      window.openDeepLink("tasks", { task_id: task.getAttribute("data-task-id") });
      return;
    }
    if (target.closest("[data-outcome-apply]")) {
      event.preventDefault();
      apply();
      return;
    }
    const reverseButton = target.closest("[data-outcome-reverse]");
    if (reverseButton) {
      event.preventDefault();
      reverse(reverseButton.getAttribute("data-outcome-reverse"));
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && currentKeyResult) close();
  });

  window.openAutotaskOutcome = open;
  Object.assign(app, { openAutotaskOutcome: open, closeAutotaskOutcome: close });
})(window.__gbGoals = window.__gbGoals || {});
