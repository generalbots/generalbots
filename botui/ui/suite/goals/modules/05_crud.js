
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

  function showCreateObjectiveModal() {
    const modal = document.getElementById("create-objective-modal");
    if (modal) {
      if (modal.showModal) {
        modal.showModal();
      } else {
        modal.classList.add("open");
      }
      return;
    }
    const host = document.getElementById("goals-modal");
    if (host && window.htmx && typeof window.htmx.ajax === "function") {
      window.htmx.ajax("GET", "/api/ui/goals/new-objective", {
        target: "#goals-modal",
        swap: "innerHTML",
      });
      return;
    }
    gbAsk(t("goals-enter-objective-title", "Enter objective title:")).then(function (title) {
      if (title) { createObjective({ title, period: currentPeriodValue() }); }
    });
  }

  function currentPeriodValue() {
    const select = document.getElementById("period-select");
    return (select && select.value) || "annual-" + new Date().getFullYear();
  }

  function closeCreateObjectiveModal() {
    const modal = document.getElementById("create-objective-modal");
    if (modal) {
      if (modal.close) {
        modal.close();
      } else {
        modal.classList.remove("open");
      }
    }
    const host = document.getElementById("goals-modal");
    if (host) {
      host.innerHTML = "";
      host.classList.remove("open");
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
        loadObjectives();
        closeCreateObjectiveModal();
      } else {
        showNotification(t("goals-objective-create-failed", "Could not create the objective."), "error");
      }
    } catch (e) {
      console.error("Failed to create objective:", e);
      showNotification(t("goals-objective-create-failed", "Could not create the objective."), "error");
    }
  }

  async function editObjective(objectiveId) {
    const objective = state.objectives.find((o) => o.id === objectiveId);
    if (!objective) return;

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
        loadObjectives();
      } else {
        showNotification(t("goals-objective-update-failed", "Could not update the objective."), "error");
      }
    } catch (e) {
      console.error("Failed to update objective:", e);
      showNotification(t("goals-objective-update-failed", "Could not update the objective."), "error");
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
      } else {
        showNotification(t("goals-objective-delete-failed", "Could not delete the objective."), "error");
      }
    } catch (e) {
      console.error("Failed to delete objective:", e);
      showNotification(t("goals-objective-delete-failed", "Could not delete the objective."), "error");
    }
  }

  async function addKeyResult(objectiveId) {
    const title = await gbAsk(t("goals-enter-key-result-title", "Enter key result title:"));
    if (!title) return;

    const targetValue = await gbAsk(t("goals-enter-target-value", "Enter target value:"), "100");
    if (!targetValue) return;

    createKeyResult(objectiveId, {
      title,
      target_value: parseFloat(targetValue) || 100,
      current_value: 0,
    });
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
        loadObjectives().then(function () {
          // Refresh the open details panel with the new key result (#3254).
          if (state.selectedObjective && typeof app.hydrateKeyResults === "function") {
            app.hydrateKeyResults(state.selectedObjective);
          }
        });
      } else {
        showNotification(t("goals-key-result-add-failed", "Could not add the key result."), "error");
      }
    } catch (e) {
      console.error("Failed to create key result:", e);
      showNotification(t("goals-key-result-add-failed", "Could not add the key result."), "error");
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
