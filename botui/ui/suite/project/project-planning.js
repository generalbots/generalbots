/* #4287 — plain-language Project schedule draft controller. Intake is offline-safe:
 * drafts live behind /api/project-planning until an explicit publish. */
(function (window, document) {
  "use strict";

  var R = window.GBProjectIntakeRender;
  if (!R) return;
  var t = R.t;
  var esc = R.esc;
  var el = R.el;
  var state = { draft: null, draftId: "", busy: false, lastRetry: null, shellBuilt: false };

  function setStatus(message, kind, retry, brief) {
    var status = el("project-intake-status");
    if (!status) return;
    state.lastRetry = typeof retry === "function" ? retry : null;
    status.className = "project-intake-status" + (kind ? " " + kind : "");
    var html = message ? '<span>' + esc(message) + '</span>' : "";
    if (retry) html += ' <button type="button" class="btn-secondary" id="project-intake-retry">' + esc(t("action-retry", "Retry")) + '</button>';
    if (brief != null && brief !== "") html += ' <button type="button" class="btn-secondary" id="project-intake-error-manual">' + esc(t("project-intake-manual", "Continue manually with this brief")) + '</button>';
    status.innerHTML = html;
    var retryButton = el("project-intake-retry");
    if (retryButton) retryButton.addEventListener("click", function () { if (state.lastRetry) state.lastRetry(); });
    var manualButton = el("project-intake-error-manual");
    if (manualButton) manualButton.addEventListener("click", function () {
      var briefEl = el("project-intake-brief");
      if (briefEl && brief != null) briefEl.value = brief;
      window.projectPlanningManual();
    });
  }

  function loading(messageKey, fallback) {
    setStatus(t(messageKey, fallback), "loading", null);
  }

  function errorDetails(data) {
    var code = data && data.error ? String(data.error) : "";
    if (code === "automation_disabled") return { key: "project-intake-disabled", fallback: "Automation is disabled. Your brief is kept; continue manually.", manual: true };
    if (code === "viewer_read_only") return { key: "project-intake-viewer", fallback: "Viewer permissions are read-only. Your brief is kept; continue manually.", manual: true };
    if (code === "conflict") return { key: "project-intake-conflict", fallback: "The project or draft changed. Reload the draft and try again.", manual: false };
    if (data && data.manual_path) return { key: "project-intake-error", fallback: "Could not update the planning draft.", manual: true };
    if (code === "storage_error") return { key: "project-intake-unavailable", fallback: "Planning is unavailable. Your brief is kept; continue manually.", manual: true };
    return { key: "project-intake-error", fallback: "Could not update the planning draft.", manual: false };
  }

  function reportFailure(data, status, retry, brief) {
    if (!data && (status === 0 || status >= 500)) {
      setStatus(t("project-intake-unavailable", "Planning is unavailable. Your brief is kept; continue manually."), "error", retry, brief);
      return;
    }
    var detail = errorDetails(data);
    var message = t(detail.key, detail.fallback);
    if (data && Array.isArray(data.conflicts) && data.conflicts.length) {
      message += " " + data.conflicts.map(String).join("; ");
    }
    setStatus(message, "error", retry, detail.manual ? brief : null);
  }

  function csrfToken() {
    var match = String((document && document.cookie) || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : "";
  }

  function fetchJson(path, options) {
    var opts = Object.assign({}, options || {});
    var method = String(opts.method || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD") {
      var headers = new Headers(opts.headers || {});
      if (!headers.has("X-CSRF-Token")) {
        var token = csrfToken();
        if (token) headers.set("X-CSRF-Token", token);
      }
      opts.headers = headers;
    }
    return fetch(path, opts).then(function (resp) {
      return resp.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: resp.ok, status: resp.status, data: data };
      });
    }).catch(function () { return { ok: false, status: 0, data: null }; });
  }

  function draftIdParam() {
    var params = window.__gbAppParams__ || {};
    if (params.draft_id) return String(params.draft_id);
    try {
      var fromUrl = new URLSearchParams(window.location.search).get("draft_id");
      if (fromUrl) return fromUrl;
    } catch (error) { /* ignore malformed url */ }
    return "";
  }

  function renderDrafts(drafts) {
    var host = el("project-intake-drafts");
    if (!host) return;
    host.innerHTML = R.renderDraftsHtml(drafts);
    Array.prototype.forEach.call(host.querySelectorAll("[data-resume-draft]"), function (button) {
      button.addEventListener("click", function () {
        window.projectPlanningResume(button.getAttribute("data-resume-draft"));
      });
    });
  }

  function loadDraftList() {
    return fetchJson("/api/project-planning/drafts", { credentials: "same-origin" }).then(function (res) {
      if (res.ok && Array.isArray(res.data)) renderDrafts(res.data);
      else if (res.ok && res.data && Array.isArray(res.data.drafts)) renderDrafts(res.data.drafts);
    });
  }

  function renderDraft(draft) {
    if (!draft) return;
    state.draft = draft;
    state.draftId = String(draft.id || draft.draft_id || state.draftId || "");
    R.renderDraft(draft);
  }

  function loadDraft(id) {
    if (!id) return Promise.resolve();
    loading("project-intake-loading", "Loading draft…");
    return fetchJson("/api/project-planning/drafts/" + encodeURIComponent(id), { credentials: "same-origin" }).then(function (res) {
      if (res.ok && res.data) {
        renderDraft(res.data);
        setStatus("", "");
        return res.data;
      }
      reportFailure(res.data, res.status, function () { loadDraft(id); }, "");
      return null;
    });
  }

  function open() {
    var host = el("project-intake-root");
    if (!host) return;
    if (!state.shellBuilt) {
      host.innerHTML = R.shellHtml();
      state.shellBuilt = true;
    }
    host.hidden = false;
    host.setAttribute("aria-hidden", "false");
    var briefEl = el("project-intake-brief");
    if (briefEl && typeof briefEl.focus === "function") briefEl.focus();
    loadDraftList();
    if (state.draftId) loadDraft(state.draftId);
    else {
      var fromLink = draftIdParam();
      if (fromLink) loadDraft(fromLink);
    }
  }

  function close() {
    var host = el("project-intake-root");
    if (!host) return;
    host.hidden = true;
    host.setAttribute("aria-hidden", "true");
    var opener = el("project-ai-schedule-btn") || el("project-ai-schedule-btn-sidebar");
    if (opener && typeof opener.focus === "function") opener.focus();
  }

  function example(button) {
    if (!button) return;
    var key = button.getAttribute("data-prompt-key") || "";
    var briefEl = el("project-intake-brief");
    if (!briefEl) return;
    briefEl.value = t(key, R.exampleFallback(key));
    briefEl.focus();
    if (typeof briefEl.setSelectionRange === "function") {
      briefEl.setSelectionRange(briefEl.value.length, briefEl.value.length);
    }
    setStatus("", "");
  }

  function projectId() {
    return typeof window.currentProjectId === "string" ? window.currentProjectId : "";
  }

  function submit() {
    if (state.busy) return;
    var briefEl = el("project-intake-brief");
    var brief = briefEl ? String(briefEl.value || "").trim() : "";
    if (!brief) {
      setStatus(t("project-intake-brief-label", "Project brief") + ": " + t("project-intake-error", "Could not update the planning draft."), "error");
      if (briefEl) briefEl.focus();
      return;
    }
    var payload = { brief: brief, automation_enabled: true };
    if (state.draftId) payload.draft_id = state.draftId;
    if (projectId()) payload.project_id = projectId();
    state.busy = true;
    loading("project-intake-saving", "Updating draft…");
    fetchJson("/api/project-planning/turn", {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (res) {
      state.busy = false;
      if (res.ok && res.data && res.data.draft) {
        renderDraft(res.data.draft);
        setStatus("", "");
        loadDraftList();
        return;
      }
      if (res.data && res.data.manual_path && res.data.brief && briefEl) briefEl.value = res.data.brief;
      reportFailure(res.data, res.status, submit, brief);
    });
  }

  function followUp() {
    if (state.busy) return;
    var field = el("project-intake-followup");
    var message = field ? String(field.value || "").trim() : "";
    if (!message) { if (field) field.focus(); return; }
    if (!state.draftId) {
      var briefEl = el("project-intake-brief");
      if (briefEl) briefEl.value = message;
      submit();
      return;
    }
    var payload = { draft_id: state.draftId, message: message };
    if (projectId()) payload.project_id = projectId();
    state.busy = true;
    loading("project-intake-saving", "Updating draft…");
    fetchJson("/api/project-planning/turn", {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (res) {
      state.busy = false;
      if (res.ok && res.data && res.data.draft) {
        renderDraft(res.data.draft);
        if (field) field.value = "";
        var answer = res.data.answer;
        var answerEl = el("project-intake-answer");
        if (answer && answerEl) {
          answerEl.textContent = (answer.read_only ? t("project-intake-question-readonly", "Read-only answer; the plan was not changed.") + " " : "") + (answer.answer || "");
        }
        setStatus("", "");
        return;
      }
      reportFailure(res.data, res.status, followUp, message);
    });
  }

  function ask() {
    if (state.busy) return;
    var field = el("project-intake-question");
    var question = field ? String(field.value || "").trim() : "";
    if (!question) { if (field) field.focus(); return; }
    if (!state.draftId) {
      setStatus(t("project-intake-error", "Could not update the planning draft."), "error");
      return;
    }
    state.busy = true;
    loading("project-intake-asking", "Checking the draft…");
    fetchJson("/api/project-planning/drafts/" + encodeURIComponent(state.draftId) + "/question", {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ question: question })
    }).then(function (res) {
      state.busy = false;
      if (res.ok && res.data) {
        var answer = res.data.answer || {};
        var answerEl = el("project-intake-answer");
        if (answerEl) {
          answerEl.textContent = t("project-intake-question-readonly", "Read-only answer; the plan was not changed.") + " " + (answer.answer || "");
        }
        if (res.data.draft) renderDraft(res.data.draft);
        if (field) field.value = "";
        setStatus("", "");
        return;
      }
      reportFailure(res.data, res.status, ask, question);
    });
  }

  function numberOrUndefined(id) {
    var node = el(id);
    if (!node || String(node.value || "").trim() === "") return undefined;
    var parsed = Number(node.value);
    return Number.isFinite(parsed) ? parsed : undefined;
  }

  function saveConstraints() {
    if (state.busy || !state.draftId) return;
    var payload = {};
    var name = el("pp-name");
    if (name && String(name.value || "").trim()) payload.name = String(name.value).trim();
    var start = el("pp-start");
    if (start && start.value) payload.start_date = start.value;
    var target = el("pp-target");
    if (target && target.value) payload.target_finish = target.value;
    var horizon = numberOrUndefined("pp-horizon");
    if (horizon !== undefined) payload.horizon_months = horizon;
    var headcount = numberOrUndefined("pp-headcount");
    if (headcount !== undefined) payload.headcount_ceiling = headcount;
    var budget = numberOrUndefined("pp-budget");
    if (budget !== undefined) payload.budget = budget;
    var currency = el("pp-currency");
    if (currency && String(currency.value || "").trim()) payload.currency = String(currency.value).trim();
    var calendar = el("pp-calendar");
    if (calendar) payload.site_calendar = String(calendar.value || "");
    state.busy = true;
    loading("project-intake-saving", "Updating draft…");
    fetchJson("/api/project-planning/drafts/" + encodeURIComponent(state.draftId), {
      method: "PUT", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (res) {
      state.busy = false;
      if (res.ok && res.data) {
        renderDraft(res.data);
        setStatus("", "");
        loadDraftList();
        return;
      }
      reportFailure(res.data, res.status, saveConstraints, state.draft && state.draft.brief);
    });
  }

  function cancelDraft() {
    if (state.busy || !state.draftId) return;
    var terminal = state.draft && state.draft.status;
    if (terminal === "published" || terminal === "cancelled") return;
    state.busy = true;
    loading("project-intake-saving", "Updating draft…");
    fetchJson("/api/project-planning/drafts/" + encodeURIComponent(state.draftId) + "/cancel", {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: "{}"
    }).then(function (res) {
      state.busy = false;
      if (res.ok && res.data) {
        renderDraft(res.data);
        setStatus(t("project-intake-cancelled", "Draft cancelled. Nothing was committed to Project."), "");
        loadDraftList();
        return;
      }
      reportFailure(res.data, res.status, cancelDraft, state.draft && state.draft.brief);
    });
  }

  function openManual(brief) {
    var briefText = brief;
    if (briefText == null) {
      var briefEl = el("project-intake-brief");
      briefText = briefEl ? String(briefEl.value || "") : "";
    }
    close();
    var modal = document.getElementById("project-modal");
    if (!modal) return;
    fetch("/api/ui/project/new", { credentials: "same-origin" }).then(function (resp) {
      if (!resp.ok) throw new Error("manual form unavailable");
      return resp.text();
    }).then(function (html) {
      modal.innerHTML = html;
      var desc = document.getElementById("new-project-description");
      if (desc && briefText) desc.value = briefText;
      var name = document.getElementById("new-project-name");
      if (name && briefText && !name.value) {
        name.value = String(briefText).split(/\r?\n/)[0].trim().slice(0, 80);
      }
      var focusEl = name || desc;
      if (focusEl && typeof focusEl.focus === "function") focusEl.focus();
    }).catch(function () {
      if (window.projectAlert) window.projectAlert(t("project-intake-unavailable", "Planning is unavailable. Your brief is kept; continue manually."));
    });
  }

  function manual() {
    var briefEl = el("project-intake-brief");
    openManual(briefEl ? briefEl.value : "");
  }

  function resume(id) {
    if (!id) return;
    state.draftId = String(id);
    loadDraft(state.draftId);
  }

  function init() {
    var fromLink = draftIdParam();
    if (fromLink && !state.draftId) {
      state.draftId = fromLink;
      open();
    }
  }

  window.projectPlanningOpen = open;
  window.openProjectPlanning = open;
  window.projectPlanningClose = close;
  window.projectPlanningExample = example;
  window.projectPlanningSubmit = submit;
  window.projectPlanningFollowUp = followUp;
  window.projectPlanningAsk = ask;
  window.projectPlanningSaveConstraints = saveConstraints;
  window.projectPlanningCancel = cancelDraft;
  window.projectPlanningManual = manual;
  window.projectPlanningResume = resume;
  window.projectPlanningOpenManual = openManual;
  window.GBProjectPlanning = { open: open, close: close, submit: submit, ask: ask, resume: resume, loadDraft: loadDraft, state: state };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.setTimeout(init, 300);
})(window, document);
