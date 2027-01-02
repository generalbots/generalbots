"use strict";
/* #4270 — the shared milestone link picker used by Goals and Project.
 * It talks only to the /api/goals milestone endpoints, defaults to evidence-only
 * links, previews measurement effects and records gate decisions once. */
(function (window) {
  var api = window.GBMilestoneLinks = window.GBMilestoneLinks || {};

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback;
    return String(text).replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? String(params[name]) : match;
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function when(value) {
    if (!value) return "—";
    return typeof window.gbFormatDate === "function" ? window.gbFormatDate(value) : String(value).slice(0, 10);
  }

  function stateLabel(state) {
    var map = {
      scheduled: ["goals-milestone-state-scheduled", "Scheduled"],
      work_complete: ["goals-milestone-state-work-complete", "Work complete"],
      awaiting_acceptance: ["goals-milestone-state-awaiting-acceptance", "Awaiting acceptance"],
      accepted: ["goals-milestone-state-accepted", "Accepted"],
      rejected: ["goals-milestone-state-rejected", "Rejected"],
      reopened: ["goals-milestone-state-reopened", "Reopened"],
      blocked: ["goals-milestone-state-blocked", "Blocked"],
      milestone_deleted: ["goals-milestone-state-deleted", "Milestone deleted"],
      project_inaccessible: ["goals-milestone-state-inaccessible", "Project inaccessible"],
      missing_evidence: ["goals-milestone-state-missing-evidence", "Evidence missing"],
      stale_evidence: ["goals-milestone-state-stale-evidence", "Evidence stale"]
    };
    var entry = map[state] || [state, state];
    return t(entry[0], entry[1]);
  }

  function modeLabel(mode) {
    return {
      evidence_only: t("goals-milestone-mode-evidence", "Evidence only"),
      accepted: t("goals-milestone-mode-accepted", "Accepted milestones"),
      committed: t("goals-milestone-mode-committed", "Committed milestones")
    }[mode] || mode;
  }

  function request(url, options) {
    var init = options || {};
    init.credentials = "same-origin";
    init.headers = init.headers || {};
    var method = String(init.method || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD" && !init.headers["X-CSRF-Token"]) {
      var cookie = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (cookie) init.headers["X-CSRF-Token"] = decodeURIComponent(cookie[1]);
    }
    if (init.body && typeof init.body !== "string") {
      init.headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(init.body);
    }
    return fetch(url, init).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        if (!response.ok) {
          var error = new Error((body && (body.error || body.code)) || ("HTTP " + response.status));
          error.status = response.status;
          error.code = body && (body.code || body.error);
          error.body = body;
          throw error;
        }
        return body;
      });
    });
  }

  function failureMessage(error, fallbackKey, fallback) {
    var code = error && error.code;
    if (code === "measurement_conflict") return t("goals-milestone-conflict", "The measurement conflicts with existing tracking.");
    if (code === "project_revision_stale") return t("goals-milestone-stale-revision", "The project revision changed. Reload before saving.");
    if (code === "evidence_required") return t("goals-milestone-accept-requires-evidence", "Enter an evidence reference before accepting a gate.");
    if (code === "milestone_not_authorized" || (error && error.status === 403)) return t("goals-milestone-not-authorized", "Read-only — only an authorized owner can change milestone links.");
    return t(fallbackKey, fallback);
  }

  function renderSelect(id, labelKey, labelFallback, items, selected, emptyLabel) {
    return '<div class="milestone-links-field"><label for="' + id + '">' + esc(t(labelKey, labelFallback)) +
      '</label><select id="' + id + '" data-ms-select="' + id + '">' +
      (emptyLabel ? '<option value="">' + esc(emptyLabel) + "</option>" : "") +
      items.map(function (item) {
        return '<option value="' + esc(item.id) + '"' + (String(item.id) === String(selected) ? " selected" : "") + ">" + esc(item.label) + "</option>";
      }).join("") + "</select></div>";
  }

  function blockersHtml(info) {
    var list = (info && info.blockers) || [];
    if (!list.length) return "";
    return '<ul class="milestone-blockers">' + list.map(function (row) {
      return "<li>" + esc(row.name || row.id) + " · " + esc(row.dependency_type || "") + " · " + esc(row.reason || "") + "</li>";
    }).join("") + "</ul>";
  }

  function candidateHtml(info, state) {
    var checked = state.selected[String(info.id)] ? " checked" : "";
    var badges = '<span class="milestone-badge" data-state="' + esc(info.state) + '">' + esc(stateLabel(info.state)) + "</span>";
    if (info.review_state) badges += '<span class="milestone-badge" data-state="' + esc(info.review_state) + '">' + esc(stateLabel(info.review_state)) + "</span>";
    return '<li class="milestone-candidate" data-milestone-id="' + esc(info.id) + '">' +
      '<div class="milestone-candidate-head"><label><input type="checkbox" data-ms-pick="' + esc(info.id) + '"' + checked + "> " +
      '<span class="milestone-candidate-title">' + esc(info.name) + "</span></label>" + badges + "</div>" +
      '<div class="milestone-candidate-meta">' +
      "<span>" + esc(t("goals-milestone-wbs", "WBS")) + ": " + esc(info.wbs || "—") + "</span>" +
      "<span>" + esc(t("goals-milestone-baseline-finish", "Baseline finish")) + ": " + esc(when(info.baseline_finish)) + "</span>" +
      "<span>" + esc(t("goals-milestone-forecast-finish", "Forecast finish")) + ": " + esc(when(info.forecast_finish)) + "</span>" +
      "<span>" + esc(t("goals-milestone-owner", "Owner")) + ": " + esc(info.owner || t("goals-milestone-approver-unset", "Unassigned")) + "</span>" +
      "</div>" +
      (info.driving_predecessor ? '<p class="milestone-candidate-meta">' + esc(t("goals-milestone-driving-predecessor", "Driving predecessor")) + ": " + esc(info.driving_predecessor.name) + " · " + esc(info.driving_predecessor.reason || "") + "</p>" : "") +
      blockersHtml(info) +
      '<div class="milestone-candidate-meta"><span>' + esc(t("goals-milestone-signoff", "Sign-off evidence")) + ": " +
      esc(info.evidence_ref || (info.accepted_at ? when(info.accepted_at) : "—")) + "</span></div></li>";
  }

  function previewHtml(preview, numerator, denominator) {
    if (!preview) return "";
    var facts = [
      [t("goals-milestone-numerator", "Accepted"), numerator + " / " + denominator],
      [t("goals-milestone-ratio", "Ratio"), Math.round((preview.ratio || 0) * 10000) / 100 + "%"],
      [t("goals-milestone-effect-current", "Current value"), preview.current_value],
      [t("goals-milestone-effect-measured", "Measured value"), preview.measured_value == null ? "—" : preview.measured_value],
      [t("goals-milestone-criteria", "Acceptance criteria"), preview.acceptance_criteria || "—"],
      [t("goals-milestone-approver", "Approver"), preview.approver_name || preview.approver_id || t("goals-milestone-approver-unset", "Unassigned")],
      [t("goals-milestone-mode", "Measurement"), modeLabel(preview.measurement_mode)]
    ];
    var conflicts = (preview.conflicts || []).map(function (code) {
      return '<p class="milestone-links-status" data-kind="error">' + esc(code === "metric_source"
        ? t("goals-milestone-conflict-metric", "Conflicts with the existing live metric source. Clear it before using milestone measurement.")
        : t("goals-milestone-conflict-autotask", "Conflicts with an active AutoTask run. Stop it before using milestone measurement.")) + "</p>";
    }).join("");
    return '<dl class="milestone-preview">' + facts.map(function (fact) {
      return "<div><dt>" + esc(fact[0]) + "</dt><dd>" + esc(fact[1]) + "</dd></div>";
    }).join("") + "</dl>" + conflicts +
      '<p class="milestone-links-status" data-kind="' + (preview.would_change ? "success" : "") + '">' +
      esc(preview.would_change ? t("goals-milestone-effect-changes", "This choice changes the key result tracking.") : t("goals-milestone-effect-unchanged", "Existing tracking stays unchanged.")) + "</p>";
  }

  function linkRowHtml(link, state) {
    var events = (link.events || []).map(function (event) {
      return "<li>" + esc(when(event.created_at)) + " · " + esc(stateLabel(event.event_type === "submitted" ? "awaiting_acceptance" : event.event_type)) +
        " · r" + esc(event.project_revision) + (event.evidence_ref ? " · " + esc(event.evidence_ref) : "") + "</li>";
    }).join("");
    var evidence = state.evidenceRef[link.id] != null ? state.evidenceRef[link.id] : (link.evidence_ref || "");
    return '<article class="milestone-link-row" data-ms-link="' + esc(link.id) + '">' +
      '<div class="milestone-candidate-head"><strong>' + esc(link.milestone_name || link.name || link.milestone_id) + "</strong>" +
      '<span class="milestone-badge" data-state="' + esc(link.state) + '">' + esc(stateLabel(link.state)) + "</span>" +
      (link.review_state ? '<span class="milestone-badge" data-state="' + esc(link.review_state) + '">' + esc(stateLabel(link.review_state)) + "</span>" : "") +
      '<span class="milestone-badge">' + esc(modeLabel(link.measurement_mode)) + "</span></div>" +
      '<div class="milestone-candidate-meta"><span>' + esc(link.project_name || "") + " · r" + esc(link.project_revision == null ? "—" : link.project_revision) + "</span>" +
      "<span>" + esc(t("goals-milestone-wbs", "WBS")) + ": " + esc(link.wbs || "—") + "</span>" +
      "<span>" + esc(t("goals-milestone-baseline-finish", "Baseline finish")) + ": " + esc(when(link.baseline_finish)) + "</span>" +
      "<span>" + esc(t("goals-milestone-forecast-finish", "Forecast finish")) + ": " + esc(when(link.forecast_finish)) + "</span></div>" +
      (link.driving_predecessor ? '<p class="milestone-candidate-meta">' + esc(t("goals-milestone-driving-predecessor", "Driving predecessor")) + ": " + esc(link.driving_predecessor.name) + "</p>" : "") +
      '<div class="milestone-links-fields"><div class="milestone-links-field"><label>' + esc(t("goals-milestone-evidence", "Evidence reference")) +
      '</label><input type="text" data-ms-evidence="' + esc(link.id) + '" value="' + esc(evidence) + '" placeholder="' + esc(t("goals-milestone-evidence-placeholder", "Reference to sign-off evidence")) + '"></div></div>' +
      '<div class="milestone-links-actions">' +
      '<button type="button" class="btn-secondary" data-ms-event="submitted" data-ms-link-id="' + esc(link.id) + '">' + esc(t("goals-milestone-submit", "Submit for acceptance")) + "</button>" +
      '<button type="button" class="btn-primary" data-ms-event="accepted" data-ms-link-id="' + esc(link.id) + '">' + esc(t("goals-milestone-accept", "Accept gate")) + "</button>" +
      '<button type="button" class="btn-secondary" data-ms-event="rejected" data-ms-link-id="' + esc(link.id) + '">' + esc(t("goals-milestone-reject", "Reject")) + "</button>" +
      '<button type="button" class="btn-secondary" data-ms-event="reopened" data-ms-link-id="' + esc(link.id) + '">' + esc(t("goals-milestone-reopen", "Reopen")) + "</button>" +
      '<button type="button" class="btn-secondary" data-ms-unlink="' + esc(link.id) + '">' + esc(t("goals-milestone-unlink", "Unlink")) + "</button></div>" +
      (events ? '<ul class="milestone-events">' + events + "</ul>" : '<p class="milestone-links-status">' + esc(t("goals-milestone-no-events", "No sign-off decisions yet.")) + "</p>") +
      "</article>";
  }

  function render(state) {
    var host = state.host;
    if (!host || host.__gbMilestoneState !== state) return;
    var data = state.data || {};
    var candidates = state.candidates || {};
    var links = data.links || [];
    var milestones = candidates.milestones || [];
    var html = '<div class="milestone-links" data-milestone-root>' +
      '<div class="milestone-links-head"><h3>' + esc(t("goals-milestone-title", "Acceptance milestones")) + "</h3>" +
      '<span class="milestone-badge">' + esc(t("goals-milestone-project-revision", "Project revision {revision}", { revision: candidates.project_revision != null ? candidates.project_revision : "—" })) + "</span></div>";

    if (!state.fixedProject) {
      html += '<div class="milestone-links-fields">' + renderSelect("ms-project", "goals-milestone-project", "Project",
        state.projects.map(function (p) { return { id: p.id, label: p.name || p.id }; }), state.projectId, null) + "</div>";
    }
    if (!state.fixedKeyResult) {
      html += '<div class="milestone-links-fields">' +
        renderSelect("ms-objective", "goals-milestone-objective", "Objective",
          state.objectives.map(function (o) { return { id: o.id, label: o.title || o.id }; }), state.objectiveId, t("goals-milestone-select-objective", "Select an objective")) +
        renderSelect("ms-key-result", "goals-milestone-key-result", "Key result",
          state.keyResults.map(function (kr) { return { id: kr.id, label: kr.title || kr.id }; }), state.keyResultId, t("goals-milestone-select-key-result", "Select a key result")) +
        "</div>";
    }
    html += '<p class="milestone-links-status" data-kind="' + esc(state.kind || "") + '" role="status" aria-live="polite">' + esc(state.status || "") + "</p>";

    if (state.keyResultId) {
      html += '<div class="milestone-links-fields">' +
        '<div class="milestone-links-field"><label for="ms-mode">' + esc(t("goals-milestone-mode", "Measurement")) + "</label>" +
        '<select id="ms-mode" data-ms-mode>' +
        '<option value="evidence_only"' + (state.mode === "evidence_only" ? " selected" : "") + ">" + esc(modeLabel("evidence_only")) + "</option>" +
        '<option value="accepted"' + (state.mode === "accepted" ? " selected" : "") + ">" + esc(modeLabel("accepted")) + "</option>" +
        '<option value="committed"' + (state.mode === "committed" ? " selected" : "") + ">" + esc(modeLabel("committed")) + "</option>" +
        "</select></div>" +
        '<div class="milestone-links-field"><label for="ms-criteria">' + esc(t("goals-milestone-criteria", "Acceptance criteria")) + "</label>" +
        '<input id="ms-criteria" type="text" data-ms-criteria value="' + esc(state.criteria || "") + '"></div>' +
        '<div class="milestone-links-field"><label for="ms-approver">' + esc(t("goals-milestone-approver", "Approver")) + "</label>" +
        '<input id="ms-approver" type="text" data-ms-approver value="' + esc(state.approver || "") + '" placeholder="' + esc(t("goals-milestone-approver-unset", "Unassigned")) + '"></div></div>';
    }
    html += '<ul class="milestone-candidates">' + (milestones.length ? milestones.map(function (info) { return candidateHtml(info, state); }).join("") :
      '<li class="empty-message">' + esc(t("goals-milestone-no-milestones", "No milestones in this project revision.")) + "</li>") + "</ul>";
    html += '<div class="milestone-links-actions">' +
      '<button type="button" class="btn-secondary" data-ms-refresh>' + esc(t("goals-refresh", "Refresh")) + "</button>" +
      '<button type="button" class="btn-secondary" data-ms-preview>' + esc(t("goals-milestone-preview", "Preview effect")) + "</button>" +
      '<button type="button" class="btn-primary" data-ms-save>' + esc(t("goals-milestone-link-selected", "Link selected milestones")) + "</button></div>";
    html += previewHtml(state.preview || data.preview, state.preview ? state.preview.numerator : data.numerator, state.preview ? state.preview.denominator : data.denominator);
    if (data.change_count != null) html += '<p class="milestone-links-status">' + esc(t("goals-milestone-changes", "Recorded changes: {count}", { count: data.change_count })) + "</p>";
    html += '<h4>' + esc(t("goals-milestone-events", "Sign-off history")) + "</h4>";
    html += links.length ? links.map(function (link) { return linkRowHtml(link, state); }).join("") :
      '<p class="milestone-links-status">' + esc(t("goals-milestone-none-linked", "No milestone linked yet.")) + "</p>";
    if (state.projectLinks && state.projectLinks.length) {
      html += '<h4>' + esc(t("goals-milestone-project-links", "Linked milestone gates")) + "</h4>" +
        '<ul class="milestone-events">' + state.projectLinks.map(function (row) {
          return "<li>" + esc(row.objective_title) + " · " + esc(row.key_result_title) + " · " + esc(stateLabel(row.state)) + " · r" + esc(row.accepted_revision == null ? "—" : row.accepted_revision) + "</li>";
        }).join("") + "</ul>";
    }
    html += "</div>";
    host.innerHTML = html;
  }

  function setStatus(state, message, kind) {
    state.status = message || "";
    state.kind = kind || "";
    render(state);
  }

  function loadProjects(state) {
    if (state.fixedProject) return Promise.resolve();
    return request("/api/projects").then(function (rows) {
      state.projects = Array.isArray(rows) ? rows : [];
      if (!state.projectId && state.projects.length) state.projectId = state.projects[0].id;
    });
  }

  function loadCandidates(state) {
    if (!state.projectId) return Promise.resolve();
    return request("/api/goals/milestones?project_id=" + encodeURIComponent(state.projectId)).then(function (row) {
      state.candidates = row || {};
      state.projectLinks = (row && row.links) || [];
      if (!state.fixedKeyResult && state.mode == null) state.mode = "evidence_only";
    });
  }

  function loadKeyResultData(state) {
    if (!state.keyResultId) { state.data = null; return Promise.resolve(); }
    var keyResultId = state.keyResultId;
    var projectId = state.projectId;
    var generation = ++state.keyResultLoadGeneration;
    var url = "/api/goals/key-results/" + encodeURIComponent(keyResultId) + "/milestones";
    if (projectId) url += "?project_id=" + encodeURIComponent(projectId);
    return request(url).then(function (row) {
      if (generation !== state.keyResultLoadGeneration || keyResultId !== state.keyResultId || projectId !== state.projectId) return;
      state.data = row || {};
      state.mode = row.measurement_mode || "evidence_only";
      state.preview = row.preview || null;
      if (row.preview) {
        state.criteria = row.preview.acceptance_criteria || "";
        state.approver = row.preview.approver_id || "";
      }
    });
  }

  function loadObjectives(state) {
    if (state.fixedKeyResult) return Promise.resolve();
    return request("/api/goals/objectives?limit=200").then(function (rows) {
      state.objectives = Array.isArray(rows) ? rows : (rows && rows.objectives) || [];
      if (!state.objectiveId && state.objectives.length) state.objectiveId = state.objectives[0].id;
    });
  }

  function loadKeyResults(state) {
    if (state.fixedKeyResult || !state.objectiveId) return Promise.resolve();
    return request("/api/goals/objectives/" + encodeURIComponent(state.objectiveId) + "/key-results").then(function (rows) {
      state.keyResults = Array.isArray(rows) ? rows : (rows && rows.key_results) || [];
      if (!state.keyResultId && state.keyResults.length) state.keyResultId = state.keyResults[0].id;
    });
  }

  function refresh(state) {
    setStatus(state, t("goals-milestone-loading", "Loading milestones…"), "");
    return loadProjects(state).then(function () { return loadCandidates(state); })
      .then(function () { return loadObjectives(state); })
      .then(function () { return loadKeyResults(state); })
      .then(function () { return loadKeyResultData(state); })
      .then(function () { setStatus(state, "", ""); })
      .catch(function (error) { setStatus(state, failureMessage(error, "goals-milestone-load-failed", "Milestones could not be loaded."), "error"); });
  }

  function payload(state) {
    return {
      project_id: state.projectId,
      milestone_ids: Object.keys(state.selected).filter(function (id) { return state.selected[id]; }),
      measurement_mode: state.mode || "evidence_only",
      acceptance_criteria: state.criteria || "",
      approver_id: (state.approver || "").trim() || null,
      project_revision: state.candidates && state.candidates.project_revision
    };
  }

  api.mount = function (host, options) {
    var element = typeof host === "string" ? document.querySelector(host) : host;
    if (!element) return null;
    var opts = options || {};
    var state = {
      host: element,
      fixedProject: !!opts.projectId,
      fixedKeyResult: !!opts.keyResultId,
      projectId: opts.projectId || "",
      keyResultId: opts.keyResultId || "",
      objectiveId: "",
      projects: [], objectives: [], keyResults: [],
      candidates: null, data: null, projectLinks: [],
      selected: {}, evidenceRef: {},
      mode: "evidence_only", criteria: "", approver: "",
      preview: null, status: "", kind: "", saving: false, keyResultLoadGeneration: 0
    };
    element.__gbMilestoneState = state;
    if (!element.__gbMilestoneBound) {
      element.__gbMilestoneBound = true;
      element.addEventListener("change", function (event) {
        var target = event.target;
        if (!target) return;
        var active = element.__gbMilestoneState;
        if (!active) return;
        if (target.getAttribute("data-ms-pick")) {
          active.selected[target.getAttribute("data-ms-pick")] = target.checked;
        } else if (target.hasAttribute("data-ms-mode")) {
          active.mode = target.value;
          active.preview = null;
          if (active.data) active.data.preview = null;
          render(active);
        } else if (target.matches && target.matches("[data-ms-evidence]")) {
          active.evidenceRef[target.getAttribute("data-ms-evidence")] = target.value;
        } else if (target.id === "ms-project") {
          active.projectId = target.value; active.selected = {};
          refresh(active);
        } else if (target.id === "ms-objective") {
          active.objectiveId = target.value; active.keyResultId = "";
          active.keyResults = [];
          loadKeyResults(active).then(function () { return loadKeyResultData(active); })
            .then(function () { render(active); });
        } else if (target.id === "ms-key-result") {
          active.keyResultId = target.value;
          loadKeyResultData(active).then(function () { render(active); });
        }
      });
      element.addEventListener("input", function (event) {
        var target = event.target;
        var active = element.__gbMilestoneState;
        if (!target || !active) return;
        if (target.matches && target.matches("[data-ms-evidence]")) active.evidenceRef[target.getAttribute("data-ms-evidence")] = target.value;
        if (target.matches && target.matches("[data-ms-criteria]")) active.criteria = target.value;
        if (target.matches && target.matches("[data-ms-approver]")) active.approver = target.value;
      });
      element.addEventListener("click", function (event) {
        var target = event.target && event.target.closest ? event.target.closest("button") : null;
        var active = element.__gbMilestoneState;
        if (!target || !active || active.saving) return;
        if (target.hasAttribute("data-ms-refresh")) {
          active.saving = true; active.selected = {}; active.preview = null;
          Promise.all([loadCandidates(active), loadKeyResultData(active)]).then(function () { active.saving = false; setStatus(active, "", ""); })
            .catch(function (error) { active.saving = false; setStatus(active, failureMessage(error, "goals-milestone-load-failed", "Milestones could not be loaded."), "error"); });
          return;
        }
        if (target.hasAttribute("data-ms-preview")) {
          if (!active.keyResultId) return;
          active.saving = true;
          request("/api/goals/key-results/" + encodeURIComponent(active.keyResultId) + "/milestones/preview", { method: "POST", body: payload(active) })
            .then(function (row) { active.preview = row.preview; active.data = Object.assign({}, active.data || {}, row); active.saving = false; setStatus(active, "", ""); })
            .catch(function (error) { active.saving = false; setStatus(active, failureMessage(error, "goals-milestone-preview-failed", "The preview could not be calculated."), "error"); });
          return;
        }
        if (target.hasAttribute("data-ms-save")) {
          if (!active.keyResultId) return;
          active.saving = true;
          request("/api/goals/key-results/" + encodeURIComponent(active.keyResultId) + "/milestones", { method: "POST", body: payload(active) })
            .then(function () {
              active.saving = false; active.selected = {};
              return Promise.all([loadCandidates(active), loadKeyResultData(active)]).then(function () {
                setStatus(active, t("goals-milestone-saved", "Milestones linked."), "success");
              });
            })
            .catch(function (error) { active.saving = false; setStatus(active, failureMessage(error, "goals-milestone-save-failed", "Milestones could not be saved."), "error"); });
          return;
        }
        if (target.getAttribute("data-ms-unlink")) {
          active.saving = true;
          request("/api/goals/key-results/" + encodeURIComponent(active.keyResultId) + "/milestones/" + encodeURIComponent(target.getAttribute("data-ms-unlink")), { method: "DELETE" })
            .then(function (row) {
              active.saving = false;
              active.data = row;
              active.preview = row.preview || null;
              return loadCandidates(active).then(function () { setStatus(active, t("goals-milestone-saved", "Milestones linked."), "success"); });
            })
            .catch(function (error) { active.saving = false; setStatus(active, failureMessage(error, "goals-milestone-save-failed", "Milestones could not be saved."), "error"); });
          return;
        }
        var eventType = target.getAttribute("data-ms-event");
        if (eventType) {
          var linkId = target.getAttribute("data-ms-link-id");
          var evidence = (active.evidenceRef[linkId] || "").trim();
          if (eventType === "accepted" && !evidence) {
            setStatus(active, t("goals-milestone-accept-requires-evidence", "Enter an evidence reference before accepting a gate."), "error");
            return;
          }
          active.saving = true;
          var revision = active.candidates && active.candidates.project_revision;
          var body = {
            event_type: eventType,
            project_revision: revision,
            evidence_ref: evidence || null,
            idempotency_key: "ui-" + linkId + "-" + eventType + "-" + Date.now()
          };
          request("/api/goals/key-results/" + encodeURIComponent(active.keyResultId) + "/milestones/" + encodeURIComponent(linkId) + "/events", { method: "POST", body: body })
            .then(function (row) {
              active.saving = false;
              active.data = row;
              active.preview = row.preview || null;
              return loadCandidates(active).then(function () {
                setStatus(active, t(row.replayed ? "goals-milestone-event-replayed" : "goals-milestone-event-saved",
                  row.replayed ? "This decision was already recorded." : "Gate decision recorded."), "success");
              });
            })
            .catch(function (error) { active.saving = false; setStatus(active, failureMessage(error, "goals-milestone-event-failed", "The gate decision could not be saved."), "error"); });
        }
      });
    }
    render(state);
    refresh(state);
    return state;
  };

  api.refresh = function (host) {
    var element = typeof host === "string" ? document.querySelector(host) : host;
    if (element && element.__gbMilestoneState) refresh(element.__gbMilestoneState);
  };
})(window);
