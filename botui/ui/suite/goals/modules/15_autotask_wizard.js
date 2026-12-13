// #3228 / #3372 — Runs-tab door into the shared AutoTask draft/consent pipeline.
//
// A consent belongs to the exact objective + key result it was drafted for.
// The card is mounted in a wrapper that names that target; switching the form
// to another target hides it (never moves an actionable A card under B), drafts
// stay addressable per target, and the approval path re-checks the visible
// target before the shared card may post. The server still revalidates owner,
// permission and the draft hash at confirmation.
(function (app) {
  "use strict";

  const host = document.getElementById("goals-autotask-wizard");
  if (!host) return;
  const t = app.t;
  const esc = app.escapeHtml;
  const state = app.state;
  const tr = (key, fallback, params) => t(key, fallback, params);
  const labels = {
    title: ["goals-autotask-title", "Author an AutoTask"],
    hint: ["goals-autotask-hint", "Choose a key result and describe the task in plain language. Review the generated BASIC program before approval; nothing is saved until then."],
    objective: ["goals-autotask-objective", "Objective"],
    kr: ["goals-autotask-key-result", "Key result"],
    description: ["goals-autotask-description", "Describe what the task should do"],
    programHint: ["goals-autotask-program-hint", "The generated BASIC source will appear on the consent card for review."],
    draft: ["goals-autotask-draft", "Generate draft"],
    noObjectives: ["goals-autotask-no-objectives", "Create an objective and key result before authoring an AutoTask."],
    objectivePick: ["goals-autotask-pick-objective", "Choose an objective"],
    krPick: ["goals-autotask-pick-key-result", "Choose a key result"],
    error: ["goals-autotask-error", "The draft could not be created. Check your permission and try again."],
    forbidden: ["chat-autotask-draft-forbidden", "You are not allowed to bind a program to this key result."],
    invalid: ["chat-autotask-draft-refused", "The program was refused: it does not parse."],
    repo: ["chat-autotask-draft-repo-required", "This bot has no repository, so the program cannot be committed."],
    schedule: ["goals-autotask-schedule", "Checkpoint schedule"],
    hourly: ["goals-autotask-schedule-hourly", "Every hour"],
    daily: ["goals-autotask-schedule-daily", "Every day"],
    weekly: ["goals-autotask-schedule-weekly", "Every week"],
    access: ["goals-autotask-access", "Requested access"],
    accessReview: ["goals-autotask-access-review", "Review each measured change before it moves the key result"],
    accessAuto: ["goals-autotask-access-auto", "Apply measured changes automatically (explicit measurement policy)"],
    task: ["goals-autotask-task", "Task"],
    targetChanged: ["goals-autotask-target-changed", "The target changed. Generate a draft for this key result before approving."],
    draftReady: ["goals-autotask-draft-ready", "A draft for { $kr } is ready. Select that key result to review it."],
    working: ["goals-autotask-working", "Creating a reviewable draft…"],
    consentTitle: ["goals-autotask-consent-title", "Consent review"],
  };

  // Drafts and descriptions are stored per (objective, key result), never per
  // form position: a late A response cannot become a B card.
  const drafts = new Map();
  const descriptions = new Map();
  let requestedTarget = null;

  function keyResults(objective) {
    return objective && Array.isArray(objective.key_results) ? objective.key_results : [];
  }

  const targetKey = app.autotaskTargetKey || function (objectiveId, krId) {
    return String(objectiveId || "") + "::" + String(krId || "");
  };
  const consentMatches = app.autotaskConsentMatches || function (a, b) {
    return !!a && !!b && String(a.key) === String(b.key);
  };

  function formTarget(form) {
    if (!form || !form.elements) return null;
    const objectiveId = String(form.elements.objective_id.value || "");
    const keyResultId = String(form.elements.key_result_id.value || "");
    if (!objectiveId || !keyResultId) return null;
    return (app.autotaskConsentTarget || function (objective, keyResult) {
      return { key: targetKey(objective, keyResult), objectiveId: objective, keyResultId: keyResult };
    })(objectiveId, keyResultId);
  }

  function findObjective(id) {
    return (Array.isArray(state.objectives) ? state.objectives : [])
      .find((entry) => String(entry.id) === String(id)) || null;
  }

  function findKeyResult(objective, id) {
    return keyResults(objective).find((entry) => String(entry.id) === String(id)) || null;
  }

  function scheduleLabel(seconds) {
    return Number(seconds) >= 604800
      ? tr(...labels.weekly)
      : Number(seconds) >= 86400
        ? tr(...labels.daily)
        : tr(...labels.hourly);
  }

  function saveDescription() {
    const form = host.querySelector("form");
    const target = formTarget(form);
    if (!target) return;
    descriptions.set(target.key, String(form.elements.description.value || ""));
  }

  function loadDescription(form) {
    const target = formTarget(form);
    if (target && descriptions.has(target.key)) {
      form.elements.description.value = descriptions.get(target.key);
    } else {
      form.elements.description.value = "";
    }
  }

  function currentOptions(form) {
    return {
      interval: Number(form.elements.interval_seconds.value || 3600),
      auto: !!form.elements.auto_check_in.checked,
    };
  }

  function wrapperFor(target, draft, options) {
    const objective = findObjective(target.objectiveId);
    const kr = findKeyResult(objective, target.keyResultId);
    const wrapper = document.createElement("div");
    wrapper.className = "goals-autotask-consent";
    wrapper.setAttribute("data-state", "draft");
    wrapper.setAttribute("data-target-objective", target.objectiveId);
    wrapper.setAttribute("data-target-kr", target.keyResultId);
    wrapper.setAttribute("data-draft-hash", String(draft.hash || ""));
    const facts = [
      [tr(...labels.objective), (objective && objective.title) || draft.objective || ""],
      [tr(...labels.kr), (kr && kr.title) || draft.key_result || ""],
      [tr(...labels.task), draft.description || ""],
      [tr(...labels.schedule), scheduleLabel(options.interval)],
      [tr(...labels.access), options.auto ? tr(...labels.accessAuto) : tr(...labels.accessReview)],
    ].map((row) => "<div><dt>" + esc(row[0]) + "</dt><dd>" + esc(row[1]) + "</dd></div>").join("");
    wrapper.innerHTML =
      '<h4 class="goals-autotask-consent-title">' + esc(tr(...labels.consentTitle)) + "</h4>" +
      '<dl class="goals-autotask-facts">' + facts + "</dl>" +
      '<div class="goals-autotask-result-card"></div>' +
      '<p class="goals-autotask-consent-status" role="status" aria-live="polite" aria-atomic="true"></p>';
    return wrapper;
  }

  function observe(wrapper, card) {
    const observer = new MutationObserver(() => {
      const stateName = card.getAttribute("data-state") || "draft";
      wrapper.setAttribute("data-state", stateName);
      if (stateName !== "approved" && stateName !== "saved") return;
      observer.disconnect();
      if (typeof app.loadGoalRuns === "function") app.loadGoalRuns();
    });
    observer.observe(card, { attributes: true, attributeFilter: ["data-state"] });
  }

  function cardFor(draft) {
    return window.GBChatGoals && window.GBChatGoals.buildDraftCard
      ? window.GBChatGoals.buildDraftCard(draft)
      : null;
  }

  function showDraft(target) {
    const result = host.querySelector(".goals-autotask-result");
    if (!result) return false;
    const entry = drafts.get(target.key);
    result.replaceChildren();
    if (!entry) return false;
    let wrapper = entry.wrapper;
    if (!wrapper || !wrapper._gbDraftCard) {
      wrapper = wrapperFor(target, entry.draft, entry.options);
      const card = cardFor(entry.draft);
      if (!card) return false;
      wrapper._gbDraftCard = card;
      wrapper.querySelector(".goals-autotask-result-card").appendChild(card);
      observe(wrapper, card);
      entry.wrapper = wrapper;
    }
    result.appendChild(wrapper);
    return true;
  }

  function syncTarget() {
    const form = host.querySelector("form");
    const target = formTarget(form);
    const result = host.querySelector(".goals-autotask-result");
    if (!result) return;
    if (!target || !showDraft(target)) result.replaceChildren();
  }

  function render() {
    const previousForm = host.querySelector("form");
    const previousTarget = formTarget(previousForm);
    if (previousForm) saveDescription();
    const previous = previousForm ? new FormData(previousForm) : new FormData();
    const query = new URLSearchParams(window.location.search);
    const params = requestedTarget || window.__gbAppParams__ || {};
    const objectives = Array.isArray(state.objectives) ? state.objectives : [];
    if (!objectives.length) {
      host.innerHTML = `<h3 id="goals-autotask-title">${esc(tr(...labels.title))}</h3><p>${esc(tr(...labels.noObjectives))}</p>`;
      return;
    }
    const options = objectives.map((obj) => `<option value="${esc(obj.id)}">${esc(obj.title || "")}</option>`).join("");
    host.innerHTML = `<h3 id="goals-autotask-title">${esc(tr(...labels.title))}</h3>
      <p>${esc(tr(...labels.hint))}</p>
      <form class="goals-autotask-form" id="goals-autotask-form">
        <label>${esc(tr(...labels.objective))}<select name="objective_id" required><option value="">${esc(tr(...labels.objectivePick))}</option>${options}</select></label>
        <label>${esc(tr(...labels.kr))}<select name="key_result_id" required><option value="">${esc(tr(...labels.krPick))}</option></select></label>
        <label>${esc(tr(...labels.description))}<textarea name="description" required maxlength="4000"></textarea></label>
        <label>${esc(tr(...labels.schedule))}<select name="interval_seconds">
          <option value="3600">${esc(tr(...labels.hourly))}</option>
          <option value="86400">${esc(tr(...labels.daily))}</option>
          <option value="604800">${esc(tr(...labels.weekly))}</option>
        </select></label>
        <label class="goals-autotask-policy"><input type="checkbox" name="auto_check_in" /> ${esc(tr(...labels.access))} <span class="goals-autotask-policy-hint">${esc(tr(...labels.accessReview))}</span></label>
        <p class="goals-autotask-program-hint">${esc(tr(...labels.programHint))}</p>
        <button class="btn-primary" type="submit">${esc(tr(...labels.draft))}</button>
      </form><div class="goals-autotask-status" role="status" aria-live="polite" aria-atomic="true"></div>
      <div class="goals-autotask-result"></div>`;
    const form = host.querySelector("form");
    const objectiveSelect = form.elements.objective_id;
    const krSelect = form.elements.key_result_id;
    const fillKrs = () => {
      const obj = findObjective(objectiveSelect.value);
      krSelect.innerHTML = `<option value="">${esc(tr(...labels.krPick))}</option>` + keyResults(obj)
        .map((kr) => `<option value="${esc(kr.id)}">${esc(kr.title || "")}</option>`).join("");
    };
    objectiveSelect.value = String(
      (requestedTarget && requestedTarget.okr_id) ||
      (previousTarget && previousTarget.objectiveId) ||
      previous.get("objective_id") ||
      params.okr_id ||
      query.get("okr_id") ||
      "",
    );
    fillKrs();
    krSelect.value = String(
      (requestedTarget && requestedTarget.kr_id) ||
      (previousTarget && previousTarget.keyResultId) ||
      previous.get("key_result_id") ||
      params.kr_id ||
      query.get("kr_id") ||
      "",
    );
    const target = formTarget(form);
    if (target && descriptions.has(target.key)) {
      form.elements.description.value = descriptions.get(target.key);
    } else {
      form.elements.description.value = String(previous.get("description") || "");
    }
    if (previous.get("interval_seconds")) form.elements.interval_seconds.value = String(previous.get("interval_seconds"));
    form.elements.auto_check_in.checked = previous.get("auto_check_in") === "on";
    const policyHint = form.querySelector(".goals-autotask-policy-hint");
    const syncPolicyHint = () => {
      if (!policyHint) return;
      policyHint.textContent = form.elements.auto_check_in.checked
        ? tr(...labels.accessAuto)
        : tr(...labels.accessReview);
    };
    form.elements.auto_check_in.addEventListener("change", syncPolicyHint);
    syncPolicyHint();
    objectiveSelect.addEventListener("change", () => {
      saveDescription();
      fillKrs();
      loadDescription(form);
      syncTarget();
    });
    krSelect.addEventListener("change", () => {
      saveDescription();
      loadDescription(form);
      syncTarget();
    });
    form.addEventListener("submit", submit);
    syncTarget();
    requestedTarget = null;
  }

  function refusalMessage(body) {
    const code = String(body && (body.code || body.error_code || body.error) || "");
    if (code === "error-goals-automation-forbidden") return tr(...labels.forbidden);
    if (code === "program_repo_required" || code === "error-goals-automation-repo-required") return tr(...labels.repo);
    if (code === "error-goals-automation-invalid") return tr(...labels.invalid);
    return tr(...labels.error);
  }

  async function submit(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const status = host.querySelector(".goals-autotask-status");
    const button = form.querySelector("button[type=submit]");
    const target = formTarget(form);
    if (!target || button.disabled) return;
    const objective = findObjective(target.objectiveId);
    const kr = findKeyResult(objective, target.keyResultId);
    if (!objective || !kr) return;
    const description = form.elements.description.value.trim();
    if (!description) return;
    descriptions.set(target.key, description);
    const options = currentOptions(form);
    const payload = {
      objective_id: target.objectiveId,
      key_result_id: target.keyResultId,
      description: description,
      program: "",
      interval_seconds: options.interval,
      auto_check_in: options.auto,
    };
    button.disabled = true;
    status.textContent = tr(...labels.working);
    status.dataset.kind = "";
    try {
      const headers = { "Content-Type": "application/json" };
      try {
        const token = (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken()) || sessionStorage.getItem("gb-access-token");
        if (token) headers.Authorization = "Bearer " + token;
      } catch (error) { /* session may be unavailable in embedded views */ }
      const botId = (window.GBAssistant && window.GBAssistant.botId) || app.botId || null;
      const compiledResponse = await fetch("/api/autotask/compile", {
        method: "POST", headers,
        body: JSON.stringify({ intent: description, bot_id: botId }),
      });
      const compiled = await compiledResponse.json().catch(() => ({}));
      if (!compiledResponse.ok || !compiled.success || !String(compiled.basic_program || "").trim()) {
        throw new Error(compiled.error || tr(...labels.error));
      }
      payload.program = compiled.basic_program;
      const response = await fetch("/api/goals/automation/draft", { method: "POST", headers, body: JSON.stringify(payload) });
      const body = await response.json().catch(() => ({}));
      if (!response.ok || !body.draft) throw new Error(refusalMessage(body));
      const draft = Object.assign({}, body.draft, {
        objective_id: target.objectiveId,
        key_result_id: target.keyResultId,
        objective: objective.title || "",
        key_result: kr.title || "",
        interval_seconds: options.interval,
        auto_check_in: options.auto,
      });
      drafts.set(target.key, { draft: draft, options: options });
      if (!form.isConnected) return;
      const current = formTarget(host.querySelector("form"));
      if (current && current.key === target.key) {
        showDraft(target);
        status.textContent = "";
      } else {
        status.textContent = tr(...labels.draftReady, { kr: kr.title || "" });
        status.dataset.kind = "info";
      }
    } catch (error) {
      status.textContent = error.message || tr(...labels.error);
      status.dataset.kind = "error";
    } finally {
      button.disabled = false;
    }
  }

  // A consent may only be approved while its target is the one on screen. The
  // capture listener runs before the shared card's own click handler, so a
  // stale card never posts.
  host.addEventListener("click", (event) => {
    const approve = event.target && event.target.closest
      ? event.target.closest("[data-i18n='chat-autotask-draft-approve']")
      : null;
    if (!approve) return;
    const wrapper = approve.closest(".goals-autotask-consent");
    if (!wrapper) return;
    const current = formTarget(host.querySelector("form"));
    const target = (app.autotaskConsentTarget || function (objective, keyResult) {
      return { key: targetKey(objective, keyResult), objectiveId: objective, keyResultId: keyResult };
    })(
      wrapper.getAttribute("data-target-objective"),
      wrapper.getAttribute("data-target-kr"),
    );
    if (consentMatches(target, current)) return;
    event.preventDefault();
    event.stopPropagation();
    const region = wrapper.querySelector(".goals-autotask-consent-status");
    if (region) {
      region.textContent = tr(...labels.targetChanged);
      region.dataset.kind = "error";
    }
  }, true);

  document.addEventListener("gb:deep-link", (event) => {
    const params = event.detail && event.detail.params;
    if (!params || params.tab !== "runs" || !params.okr_id) return;
    requestedTarget = params;
    render();
  });
  // Test/UAT hook: which draft is stored for one target (never the drawer itself).
  app.autotaskStoredDraft = function (objectiveId, keyResultId) {
    const entry = drafts.get(targetKey(objectiveId, keyResultId));
    return entry ? entry.draft : null;
  };

  function localeChanged() { render(); }
  window.addEventListener("localeChanged", localeChanged);
  document.addEventListener("goals:objectives-loaded", render);
  render();
})(window.__gbGoals = window.__gbGoals || {});
