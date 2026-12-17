"use strict";
/* #4291 — event wiring for the Project planning review screen. */
(function (window) {
  function bind(host, hooks) {
    var close = host.querySelector("[data-planning-close]");
    if (close) close.addEventListener("click", hooks.close);
    var cancel = host.querySelector("[data-planning-cancel]");
    if (cancel) cancel.addEventListener("click", hooks.cancel);
    host.querySelectorAll("[data-planning-open-draft]").forEach(function (button) {
      button.addEventListener("click", function () {
        hooks.openDraft(button.getAttribute("data-planning-open-draft"));
      });
    });
    host.querySelectorAll("[data-planning-package]").forEach(function (box) {
      box.addEventListener("change", function () {
        hooks.setPackage(box.getAttribute("data-planning-package"), box.checked);
      });
    });
    host.querySelectorAll("[data-planning-edit]").forEach(function (control) {
      control.addEventListener("change", function () {
        hooks.edit(control.getAttribute("data-task-id"), control.getAttribute("data-planning-edit"), control);
      });
    });
    var rerun = host.querySelector("[data-planning-rerun]");
    if (rerun) rerun.addEventListener("click", hooks.rerun);
    host.querySelectorAll("[data-planning-goal-check]").forEach(function (box) {
      box.addEventListener("change", function () {
        hooks.setGoal(box.getAttribute("data-planning-goal-check"), box.checked);
      });
    });
    host.querySelectorAll("[data-planning-goal-input]").forEach(function (input) {
      input.addEventListener("change", function () {
        hooks.setGoalInput(input.getAttribute("data-planning-goal-input"), input.value);
      });
    });
    var addRecipient = host.querySelector("[data-planning-add-recipient]");
    if (addRecipient) addRecipient.addEventListener("click", hooks.addRecipient);
    host.querySelectorAll("[data-planning-notification]").forEach(function (row) {
      var index = Number(row.getAttribute("data-planning-notification"));
      row.querySelectorAll("[data-planning-notification-field]").forEach(function (input) {
        input.addEventListener("change", function () {
          hooks.setNotification(index, input.getAttribute("data-planning-notification-field"), input.value);
        });
      });
    });
    var external = host.querySelector("[data-planning-confirm-external]");
    if (external) external.addEventListener("change", function () {
      hooks.setExternal(external.checked);
    });
    var reviewed = host.querySelector("[data-planning-review-changed]");
    if (reviewed) reviewed.addEventListener("change", function () {
      hooks.setReviewed(reviewed.checked);
    });
    var approve = host.querySelector("[data-planning-approve]");
    if (approve) approve.addEventListener("click", hooks.approve);
    var retry = host.querySelector("[data-planning-retry]");
    if (retry) retry.addEventListener("click", hooks.retry);
  }

  window.ProjectPlanningBindEvents = bind;
})(window);
