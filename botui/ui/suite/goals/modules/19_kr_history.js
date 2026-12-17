"use strict";
// #3508 — a compact check-in history and a reviewable AutoTask proposal next to
// the selected key result. Selecting another key result invalidates the open
// proposal, so an approval can never be applied to the new selection.
(function (app) {
  var state = { selected: "", request: 0, proposal: null };
  var PANEL = "goals-kr-side-panel";

  function t(key, fallback, params) {
    return typeof app.t === "function" ? app.t(key, fallback, params) : fallback;
  }

  function esc(value) {
    return typeof app.escapeHtml === "function" ? app.escapeHtml(value) : String(value == null ? "" : value);
  }

  function when(value) {
    if (!value) return "—";
    if (typeof app.formatDate === "function") {
      var formatted = app.formatDate(value);
      if (formatted) return formatted;
    }
    return String(value);
  }

  function num(value, unit) {
    if (value === null || value === undefined || value === "") return "—";
    var n = Number(value);
    var text = Number.isFinite(n) ? String(Math.round(n * 100) / 100) : String(value);
    return unit ? text + " " + unit : text;
  }

  function krElement(id) {
    return document.querySelector('.key-result-item[data-kr-id="' + (window.CSS && CSS.escape ? CSS.escape(id) : id) + '"]');
  }

  function krFromState(id) {
    var objectives = (app.state && app.state.objectives) || [];
    for (var i = 0; i < objectives.length; i += 1) {
      var list = objectives[i].key_results || [];
      for (var j = 0; j < list.length; j += 1) {
        if (String(list[j].id) === String(id)) return list[j];
      }
    }
    return null;
  }

  function unitFor(kr) {
    return (kr && (kr.unit || kr.units)) || "";
  }

  function factsHtml(kr) {
    var unit = unitFor(kr);
    return '<dl class="kr-facts">' +
      '<div><dt>' + esc(t("goals-review-baseline", "Baseline")) + '</dt><dd>' +
      esc(num(kr.start_value, unit)) + '</dd></div>' +
      '<div><dt>' + esc(t("goals-review-current", "Current")) + '</dt><dd>' +
      esc(num(kr.current_value, unit)) + '</dd></div>' +
      '<div><dt>' + esc(t("goals-review-target", "Target")) + '</dt><dd>' +
      esc(num(kr.target_value, unit)) + '</dd></div>' +
      '<div><dt>' + esc(t("goals-kr-unit", "Unit")) + '</dt><dd>' +
      esc(unit || "—") + '</dd></div>' +
      '<div><dt>' + esc(t("goals-kr-due", "Due")) + '</dt><dd>' +
      esc(kr.due_date ? when(kr.due_date) : "—") + '</dd></div>' +
      '</dl>';
  }

  function historyRows(rows) {
    if (!rows || !rows.length) {
      return '<p class="empty-message">' + esc(t("goals-kr-history-empty", "No check-ins yet.")) + '</p>';
    }
    return '<ul class="kr-history-list" role="list">' + rows.slice(0, 6).map(function (row) {
      return '<li class="kr-history-item" data-checkin-id="' + esc(row.id) + '">' +
        '<span class="kr-history-when">' + esc(when(row.created_at)) + '</span>' +
        '<span class="kr-history-value">' + esc(num(row.previous_value)) + ' → ' +
        esc(num(row.new_value)) + '</span>' +
        '<span class="kr-history-source">' + esc(row.source || "manual") + '</span>' +
        (row.commitment_revision > 0 ? '<span class="kr-history-revision">' +
          esc(t("goals-commitment-revision-badge", "Definition v{ $revision }", {
            revision: row.commitment_revision,
          })) + '</span>' : "") +
        (row.note ? '<span class="kr-history-note">' + esc(row.note) + '</span>' : "") +
        '</li>';
    }).join("") + '</ul>';
  }

  function proposalHtml(proposal, run) {
    if (!proposal) {
      return '<p class="empty-message">' + esc(t("goals-kr-proposal-empty",
        "No measured change is waiting for review.")) + '</p>';
    }
    var unit = proposal.unit || "";
    var status = proposal.can_apply === false
      ? t("goals-kr-approval-readonly", "Read-only — another owner must approve")
      : t("goals-kr-approval-waiting", "Waiting for review");
    var auto = run && run.auto_check_in
      ? t("goals-kr-approval-auto", "Automatic measurement policy")
      : t("goals-kr-approval-manual", "Manual approval");
    return '<dl class="kr-proposal-facts">' +
      '<div><dt>' + esc(t("goals-kr-expected-outcome", "Expected outcome")) + '</dt><dd>' +
      esc(num(proposal.previous_value)) + ' → ' + esc(num(proposal.value, unit)) + '</dd></div>' +
      '<div><dt>' + esc(t("goals-kr-scope", "Scope")) + '</dt><dd>' +
      esc(t("goals-kr-scope-value", "This key result, checkpoint {slot}", { slot: proposal.slot })) + '</dd></div>' +
      '<div><dt>' + esc(t("goals-kr-approval", "Approval status")) + '</dt><dd>' +
      esc(status) + ' · ' + esc(auto) + '</dd></div></dl>' +
      '<button class="btn-secondary" type="button" data-kr-review>' +
      esc(t("goals-kr-review", "Review the outcome")) + '</button>';
  }

  function panelFor(kr) {
    var node = krElement(kr.id);
    if (!node) return null;
    var panel = node.querySelector("." + PANEL);
    if (!panel) {
      panel = document.createElement("div");
      panel.className = PANEL;
      panel.setAttribute("role", "region");
      panel.setAttribute("aria-live", "polite");
      var actions = node.querySelector(".kr-actions");
      if (actions && actions.parentNode) actions.parentNode.insertBefore(panel, actions.nextSibling);
      else node.appendChild(panel);
    }
    return panel;
  }


  function targetChangesHtml(commitment) {
    if (!commitment || !commitment.revisions || !commitment.revisions.length) return "";
    return '<ul class="kr-history-list" role="list">' + commitment.revisions.slice().reverse().map(function (rev) {
      var def = rev.definition || {};
      var changed = rev.changed_fields && rev.changed_fields.length
        ? rev.changed_fields.join(", ")
        : "";
      var reason = rev.reason
        ? '<span class="kr-history-note">' + esc(rev.reason) + '</span>'
        : (rev.sensitive_restricted
          ? '<span class="kr-history-note">' + esc(t("goals-commitment-sensitive-restricted",
              "Reason and evidence are restricted to permitted viewers.")) + '</span>'
          : "");
      return '<li class="kr-history-item" data-commitment-revision="' + esc(rev.revision) + '">' +
        '<span class="kr-history-when">' + esc(t("goals-commitment-revision-title",
          "Revision { $revision }", { revision: rev.revision })) + '</span>' +
        '<span class="kr-history-value">' + esc(t("goals-commitment-field-target", "Target")) +
        ': ' + esc(num(def.target_value, def.unit)) + '</span>' +
        '<span class="kr-history-source">' + esc(rev.status) + '</span>' +
        (changed ? '<span class="kr-history-note">' + esc(t("goals-commitment-changed-fields",
          "Changed: { $fields }", { fields: changed })) + '</span>' : "") +
        reason + '</li>';
    }).join("") + '</ul>' +
      '<button class="btn-secondary" type="button" data-commitment-open="' +
      esc(commitment.key_result_id) + '">' +
      esc(t("goals-commitment-open-revisions", "Commitment and revisions")) + '</button>';
  }

  function renderPanel(kr, history, proposal, run, commitment) {
    var panel = panelFor(kr);
    if (!panel) return;
    panel.innerHTML =
      '<div class="kr-side-head"><strong>' + esc(kr.title || "") + '</strong></div>' +
      factsHtml(kr) +
      (targetChangesHtml(commitment)
        ? '<div class="kr-side-block"><h4>' + esc(t("goals-commitment-history-title", "Target changes")) +
          '</h4>' + targetChangesHtml(commitment) + '</div>' : "") +
      '<div class="kr-side-block"><h4>' + esc(t("goals-kr-history", "Check-in history")) + '</h4>' +
      historyRows(history) + '</div>' +
      '<div class="kr-side-block"><h4>' + esc(t("goals-kr-proposal", "AutoTask proposal")) + '</h4>' +
      proposalHtml(proposal, run) + '</div>' +
      '<p class="kr-side-status" role="status" aria-live="polite"></p>';
    var review = panel.querySelector("[data-kr-review]");
    if (review) {
      review.addEventListener("click", function () {
        if (typeof window.openAutotaskOutcome === "function") window.openAutotaskOutcome(kr.id);
      });
    }
  }

  function invalidate() {
    var hadProposal = !!state.proposal;
    state.proposal = null;
    var panels = document.querySelectorAll("." + PANEL);
    for (var i = 0; i < panels.length; i += 1) {
      panels[i].removeAttribute("data-kr");
      panels[i].innerHTML = '<p class="empty-message">' + esc(t("goals-kr-invalidated",
        "The selection changed. Open this key result again to review its proposal.")) + '</p>';
    }
    document.dispatchEvent(new CustomEvent("goals:key-result-selected", {
      detail: { key_result_id: state.selected, had_proposal: hadProposal },
    }));
  }

  function select(id) {
    if (!id) return;
    if (state.selected && state.selected !== id) invalidate();
    state.selected = String(id);
    var kr = krFromState(id);
    var node = krElement(id);
    if (node) {
      document.querySelectorAll(".key-result-item").forEach(function (item) {
        item.classList.toggle("is-selected", item === node);
        item.setAttribute("aria-selected", item === node ? "true" : "false");
      });
    }
    if (!kr) return;
    var panel = panelFor(kr);
    if (panel) {
      panel.setAttribute("data-kr", state.selected);
      panel.innerHTML = '<p class="empty-message">' + esc(t("goals-kr-loading", "Loading the check-in history…")) + '</p>';
    }
    var seq = ++state.request;
    Promise.all([
      fetch("/api/goals/key-results/" + encodeURIComponent(id) + "/history", { credentials: "include" })
        .then(function (response) { return response.ok ? response.json() : []; })
        .catch(function () { return null; }),
      fetch("/api/goals/key-results/" + encodeURIComponent(id) + "/autotask", { credentials: "include" })
        .then(function (response) { return response.ok ? response.json() : null; })
        .catch(function () { return null; }),
      fetch("/api/goals/key-results/" + encodeURIComponent(id) + "/commitment", { credentials: "include" })
        .then(function (response) { return response.ok ? response.json() : null; })
        .catch(function () { return null; }),
    ]).then(function (results) {
      if (seq !== state.request || state.selected !== String(id)) return;
      var history = results[0];
      var outcome = results[1];
      var commitment = results[2];
      var proposal = outcome && outcome.proposal ? outcome.proposal : null;
      state.proposal = proposal;
      if (panel) panel.setAttribute("data-kr", state.selected);
      renderPanel(kr, history, proposal, outcome && outcome.run, commitment);
      if (history === null) {
        var status = panel && panel.querySelector(".kr-side-status");
        if (status) status.textContent = t("goals-kr-history-error", "The check-in history could not be read.");
      }
    });
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var row = target.closest(".key-result-item[data-kr-id]");
    if (!row) return;
    if (target.closest("button")) return;
    select(row.getAttribute("data-kr-id"));
  });

  document.addEventListener("keydown", function (event) {
    if (event.key !== "Enter" && event.key !== " ") return;
    var row = event.target.closest && event.target.closest(".key-result-item[data-kr-id]");
    if (!row || event.target.closest("button")) return;
    event.preventDefault();
    select(row.getAttribute("data-kr-id"));
  });

  document.addEventListener("goals:key-result-selected", function (event) {
    // The outcome modal owns its own copy; a selection change invalidates the
    // approval it was showing, even though the proposal card is already gone.
    var hadProposal = event.detail && event.detail.had_proposal;
    if (typeof app.closeAutotaskOutcome === "function" && hadProposal) app.closeAutotaskOutcome();
  });

  function objectiveFor(id) {
    var objectives = (app.state && app.state.objectives) || [];
    for (var i = 0; i < objectives.length; i += 1) {
      var list = objectives[i].key_results || [];
      for (var j = 0; j < list.length; j += 1) {
        if (String(list[j].id) === String(id)) return objectives[i];
      }
    }
    return null;
  }

  function periodText(objective) {
    if (!objective) return "—";
    var start = objective.period_start || objective.start_date;
    var end = objective.period_end || objective.end_date;
    return (start ? when(start) : "—") + " – " + (end ? when(end) : "—");
  }

  function chat(id) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    select(id);
    var kr = krFromState(id);
    var objective = objectiveFor(id);
    var expected = kr && kr.title;
    window.GBEntityChat.open({
      app: "goals",
      title: t("goals-kr-suggest", "Suggest one next action for this key result"),
      context: {
        label: t("goals-kr-chat-context", "Objective {objective} · key result {kr} · period {period}", {
          objective: (objective && objective.title) || "—",
          kr: (kr && kr.title) || id,
          period: periodText(objective),
        }),
      },
      question: t("goals-kr-chat-question", "Suggest one next action for this key result. A Chat reply cannot authorize an AutoTask run."),
      placeholder: t("goals-kr-chat-placeholder", "Describe the next action you want to consider"),
      resolve: function () {
        var current = krFromState(id);
        return current && String(current.title || "") === String(expected || current.title || "")
          ? { allowed: true }
          : { allowed: false, message: t("goals-kr-chat-stale", "The key result changed, so the draft was not created.") };
      },
    });
  }

  window.GBGoalsKeyResultPanel = { select: select, invalidate: invalidate, chat: chat };
})(window.__gbGoals = window.__gbGoals || {});
