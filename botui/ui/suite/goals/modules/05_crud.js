
(function (app) {
  "use strict";

  const { state, showNotification, loadObjectives, closeGoalsPanel } = app;


  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function gbConfirm(message) {
    return new Promise(function (resolve) {
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        var settled = false;
        var result = window.GBModal.confirm(
          message,
          t("modal-confirm-title", "Confirm Action"),
          function () { settled = true; resolve(true); },
          function () { settled = true; resolve(false); },
        );
        if (!settled && typeof result === "boolean") { resolve(result); }
        return;
      }
      resolve(false);
    });
  }

  function gbAsk(message, fallback) {
    return new Promise(function (resolve) {
      if (window.GBModal && typeof window.GBModal.prompt === "function") {
        var settled = false;
        var result = window.GBModal.prompt(
          message,
          fallback,
          t("modal-input-title", "Input"),
          function (value) { settled = true; resolve(value == null ? null : String(value)); },
        );
        if (!settled && result !== undefined) {
          resolve(result == null ? null : String(result));
        }
        return;
      }
      resolve(null);
    });
  }

  // #3251 — the create form is the server fragment (it owns the owner list,
  // the period list and the template picker); `14d_objective_form` adds the
  // hierarchy block and turns its submit into the JSON write.
  function showCreateObjectiveModal() {
    const host = document.getElementById("goals-modal");
    if (host && window.htmx && typeof window.htmx.ajax === "function") {
      window.htmx.ajax("GET", "/api/ui/goals/new-objective", {
        target: "#goals-modal",
        swap: "innerHTML",
      });
      return;
    }
    if (typeof app.openObjectiveForm === "function" && app.openObjectiveForm(null)) {
      return;
    }
    gbAsk(t("goals-enter-objective-title", "Enter objective title:")).then(function (title) {
      if (title) { createObjective({ title, period: currentPeriodValue(), level: "individual" }); }
    });
  }

  function currentPeriodValue() {
    const select = document.getElementById("period-select");
    const value = (select && select.value) || "";
    // #3251 — the selector can be on "all" (every period); a new objective
    // still needs a concrete period key.
    if (value && value !== "all") return value;
    return "q" + (Math.floor(new Date().getMonth() / 3) + 1) + "-" + new Date().getFullYear();
  }

  function closeCreateObjectiveModal() {
    const host = document.getElementById("goals-modal");
    if (host) {
      host.innerHTML = "";
      host.classList.remove("open");
      host.__checkInForm = null;
      host.__checkInHtml = null;
      host.__checkInGeneration = (typeof host.__checkInGeneration === "number" ? host.__checkInGeneration : 0) + 1;
    }
  }

  // The typed refusal of a write: `code` names the contract and `reason` names
  // the field rule (`unit_required`, `unit_not_allowed`), so the form can
  // explain it without parsing server prose.
  async function readRefusal(response) {
    try {
      const body = await response.json();
      return {
        status: response.status,
        code: (body && (body.code || body.error)) || null,
        reason: (body && body.reason) || null,
      };
    } catch (e) {
      return { status: response.status, code: null, reason: null };
    }
  }

  async function createObjective(data) {
    try {
      const response = await fetch("/api/goals/objectives", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      if (response.ok) {
        showNotification(t("goals-objective-created", "Objective created."), "success");
        closeCreateObjectiveModal();
        loadObjectives();
        if (document.body) document.body.dispatchEvent(new Event("objectiveCreated"));
        return { ok: true };
      }
      const refusal = await readRefusal(response);
      // A hierarchy refusal is rendered on the form field by the caller.
      if (refusal.code !== "illegal_hierarchy") {
        showNotification(t("goals-objective-create-failed", "Could not create the objective."), "error");
      }
      return Object.assign({ ok: false }, refusal);
    } catch (e) {
      console.error("Failed to create objective:", e);
      showNotification(t("goals-objective-create-failed", "Could not create the objective."), "error");
      return { ok: false, status: 0, code: null, reason: null };
    }
  }

  // #3251 — editing opens the same level block instead of a title-only prompt.
  async function editObjective(objectiveId) {
    const objective = state.objectives.find((o) => o.id === objectiveId);
    if (!objective) return;

    if (typeof app.openObjectiveForm === "function" && app.openObjectiveForm(objective)) {
      return;
    }
    const newTitle = await gbAsk(t("goals-edit-objective-title", "Edit objective title:"), objective.title);
    if (newTitle && newTitle !== objective.title) {
      updateObjective(objectiveId, { title: newTitle });
    }
  }

  async function updateObjective(objectiveId, data) {
    try {
      const response = await fetch(`/api/goals/objectives/${objectiveId}`, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      if (response.ok) {
        showNotification(t("goals-objective-updated", "Objective updated."), "success");
        closeCreateObjectiveModal();
        loadObjectives();
        if (document.body) document.body.dispatchEvent(new Event("objectiveUpdated"));
        return { ok: true };
      }
      const refusal = await readRefusal(response);
      if (refusal.code !== "illegal_hierarchy") {
        showNotification(t("goals-objective-update-failed", "Could not update the objective."), "error");
      }
      return Object.assign({ ok: false }, refusal);
    } catch (e) {
      console.error("Failed to update objective:", e);
      showNotification(t("goals-objective-update-failed", "Could not update the objective."), "error");
      return { ok: false, status: 0, code: null, reason: null };
    }
  }

  async function deleteObjective(objectiveId) {
    if (!(await gbConfirm(t("goals-delete-objective-confirm", "Delete this objective? This cannot be undone.")))) return;

    try {
      const response = await fetch(`/api/goals/objectives/${objectiveId}`, {
        method: "DELETE",
      });
      if (response.ok) {
        showNotification(t("goals-objective-deleted", "Objective deleted."), "success");
        state.selectedObjective = null;
        closeGoalsPanel();
        loadObjectives();
        if (document.body) document.body.dispatchEvent(new Event("objectiveDeleted"));
      } else {
        showNotification(t("goals-objective-delete-failed", "Could not delete the objective."), "error");
      }
    } catch (e) {
      console.error("Failed to delete objective:", e);
      showNotification(t("goals-objective-delete-failed", "Could not delete the objective."), "error");
    }
  }

  async function addKeyResult(objectiveId) {
    if (typeof app.openKeyResultForm === "function") {
      app.openKeyResultForm(objectiveId, null);
      return;
    }
  }

  async function createKeyResult(objectiveId, data) {
    try {
      const response = await fetch(
        `/api/goals/objectives/${objectiveId}/key-results`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(data),
        },
      );
      if (response.ok) {
        showNotification(t("goals-key-result-added", "Key result added."), "success");
        closeCreateObjectiveModal();
        loadObjectives().then(function () {
          // Refresh the open details panel with the new key result (#3254).
          if (state.selectedObjective && typeof app.hydrateKeyResults === "function") {
            app.hydrateKeyResults(state.selectedObjective);
          }
        });
        if (document.body) document.body.dispatchEvent(new Event("objectiveCreated"));
        return { ok: true };
      }
      const refusal = await readRefusal(response);
      showNotification(t("goals-key-result-add-failed", "Could not add the key result."), "error");
      return Object.assign({ ok: false }, refusal);
    } catch (e) {
      console.error("Failed to create key result:", e);
      showNotification(t("goals-key-result-add-failed", "Could not add the key result."), "error");
      return { ok: false, status: 0, code: null, reason: null };
    }
  }

  Object.assign(app, {
    showCreateObjectiveModal,
    closeCreateObjectiveModal,
    createObjective,
    editObjective,
    updateObjective,
    deleteObjective,
    addKeyResult,
    createKeyResult,
  });
})(window.__gbGoals = window.__gbGoals || {});
