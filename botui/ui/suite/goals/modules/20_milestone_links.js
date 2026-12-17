// #4270 — Goals entry point for the shared milestone link picker.
(function (app) {
  "use strict";
  const { t, escapeHtml } = app;

  let currentKeyResult = "";

  function close() {
    const host = document.getElementById("goals-modal");
    if (!host) return;
    host.innerHTML = "";
    host.classList.remove("open");
    currentKeyResult = "";
  }

  function openMilestoneLinks(keyResultId) {
    const host = document.getElementById("goals-modal");
    if (!host || !keyResultId) return;
    currentKeyResult = String(keyResultId);
    const title = escapeHtml(t("goals-milestone-link-action", "Link milestone"));
    host.classList.add("open");
    host.innerHTML =
      '<div class="goal-milestone-modal" role="dialog" aria-modal="true" aria-label="' + title + '">' +
        '<div class="modal-header"><h3>' + title + '</h3>' +
        '<button class="btn-close" type="button" data-goal-milestone-close aria-label="' +
          escapeHtml(t("action-close", "Close")) + '">&times;</button></div>' +
        '<div id="goal-milestone-picker-host" class="goal-milestone-picker-host">' +
          '<p class="empty-message">' +
          escapeHtml(t("goals-milestone-loading", "Loading milestones…")) + "</p></div>" +
      "</div>";
    const closeButton = host.querySelector("[data-goal-milestone-close]");
    if (closeButton) closeButton.addEventListener("click", close);
    const pickerHost = host.querySelector("#goal-milestone-picker-host");
    if (pickerHost && window.GBMilestoneLinks && typeof window.GBMilestoneLinks.mount === "function") {
      window.GBMilestoneLinks.mount(pickerHost, { keyResultId: currentKeyResult });
    }
  }

  document.addEventListener("click", function (event) {
    const trigger = event.target.closest && event.target.closest("[data-kr-milestone-link]");
    if (!trigger) return;
    event.preventDefault();
    event.stopPropagation();
    openMilestoneLinks(trigger.getAttribute("data-kr-milestone-link"));
  }, true);

  Object.assign(app, { openMilestoneLinks: openMilestoneLinks });
})(window.__gbGoals = window.__gbGoals || {});
