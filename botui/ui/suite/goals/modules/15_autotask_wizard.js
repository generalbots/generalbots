// #3228 — Runs-tab door into the shared AutoTask draft/consent pipeline.
(function (app) {
  "use strict";

  const host = document.getElementById("goals-autotask-wizard");
  if (!host) return;
  const t = app.t;
  const esc = app.escapeHtml;
  const state = app.state;
  const tr = (key, fallback) => t(key, fallback);
  const labels = {
    title: ["goals-autotask-title", "Author an AutoTask"],
    hint: ["goals-autotask-hint", "Choose a key result and describe the task in plain language. Review the generated BASIC program before approval; nothing is saved until then."],
    objective: ["goals-autotask-objective", "Objective"],
    kr: ["goals-autotask-key-result", "Key result"],
    description: ["goals-autotask-description", "Describe what the task should do"],
    program: ["goals-autotask-program", "BASIC program"],
    programHint: ["goals-autotask-program-hint", "The generated BASIC source will appear on the consent card for review."],
    draft: ["goals-autotask-draft", "Generate draft"],
    noObjectives: ["goals-autotask-no-objectives", "Create an objective and key result before authoring an AutoTask."],
    objectivePick: ["goals-autotask-pick-objective", "Choose an objective"],
    krPick: ["goals-autotask-pick-key-result", "Choose a key result"],
    error: ["goals-autotask-error", "The draft could not be created. Check your permission and try again."],
    forbidden: ["chat-autotask-draft-forbidden", "You are not allowed to bind a program to this key result."],
    invalid: ["chat-autotask-draft-refused", "The program was refused: it does not parse."],
    repo: ["chat-autotask-draft-repo-required", "This bot has no repository, so the program cannot be committed."],
  };
  function keyResults(objective) {
    return objective && Array.isArray(objective.key_results) ? objective.key_results : [];
  }
  let requestedTarget = null;
  function render() {
    const previousForm = host.querySelector("form");
    const previous = previousForm ? new FormData(previousForm) : new FormData();
    const previousCard = host.querySelector(".goals-autotask-result")?.firstElementChild;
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
        <p class="goals-autotask-program-hint">${esc(tr(...labels.programHint))}</p>
        <button class="btn-primary" type="submit">${esc(tr(...labels.draft))}</button>
      </form><div class="goals-autotask-status" role="status" aria-live="polite" aria-atomic="true"></div>
      <div class="goals-autotask-result"></div>`;
    const form = host.querySelector("form");
    const objectiveSelect = form.elements.objective_id;
    const krSelect = form.elements.key_result_id;
    const fillKrs = () => {
      const obj = objectives.find((entry) => String(entry.id) === objectiveSelect.value);
      krSelect.innerHTML = `<option value="">${esc(tr(...labels.krPick))}</option>` + keyResults(obj)
        .map((kr) => `<option value="${esc(kr.id)}">${esc(kr.title || "")}</option>`).join("");
    };
    objectiveSelect.value = String(requestedTarget?.okr_id || previous.get("objective_id") || params.okr_id || query.get("okr_id") || "");
    fillKrs();
    krSelect.value = String(requestedTarget?.kr_id || previous.get("key_result_id") || params.kr_id || query.get("kr_id") || "");
    form.elements.description.value = String(previous.get("description") || "");
    if (!requestedTarget && previousCard) host.querySelector(".goals-autotask-result").appendChild(previousCard);
    requestedTarget = null;
    objectiveSelect.addEventListener("change", fillKrs);
    form.addEventListener("submit", submit);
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
    const objectiveId = form.elements.objective_id.value;
    const krId = form.elements.key_result_id.value;
    const objective = state.objectives.find((entry) => String(entry.id) === objectiveId);
    const kr = keyResults(objective).find((entry) => String(entry.id) === krId);
    if (!objective || !kr || button.disabled) return;
    const payload = {
      objective_id: objectiveId,
      key_result_id: krId,
      description: form.elements.description.value.trim(),
      program: "",
    };
    button.disabled = true;
    status.textContent = tr("goals-autotask-working", "Creating a reviewable draft…");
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
        body: JSON.stringify({ intent: payload.description, bot_id: botId }),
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
        objective_id: objectiveId, key_result_id: krId,
        objective: objective.title || "", key_result: kr.title || "",
      });
      const card = window.GBChatGoals && window.GBChatGoals.buildDraftCard
        ? window.GBChatGoals.buildDraftCard(draft) : null;
      if (!card) throw new Error(tr(...labels.error));
      if (!form.isConnected) return;
      host.querySelector(".goals-autotask-result").replaceChildren(card);
      const consentObserver = new MutationObserver(() => {
        if (card.getAttribute("data-state") !== "approved") return;
        consentObserver.disconnect();
        if (typeof app.loadGoalRuns === "function") app.loadGoalRuns();
      });
      consentObserver.observe(card, { attributes: true, attributeFilter: ["data-state"] });
      status.textContent = "";
    } catch (error) {
      status.textContent = error.message || tr(...labels.error);
      status.dataset.kind = "error";
    } finally {
      button.disabled = false;
    }
  }
  document.addEventListener("gb:deep-link", (event) => {
    const params = event.detail && event.detail.params;
    if (!params || params.tab !== "runs" || !params.okr_id) return;
    requestedTarget = params;
    render();
  });
  function localeChanged() { render(); }
  window.addEventListener("localeChanged", localeChanged);
  document.addEventListener("goals:objectives-loaded", render);
  render();
})(window.__gbGoals = window.__gbGoals || {});
