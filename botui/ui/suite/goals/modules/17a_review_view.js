// #3374 — the review tab/panel builder (kept out of the 450-line module).
(function (app) {
  "use strict";

  const { escapeHtml } = app;

  function tr(key, fallback) {
    let value = "";
    try {
      value = typeof app.t === "function" ? app.t(key, fallback) : "";
    } catch (error) {
      value = "";
    }
    const text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  // The review tab and its panel are built here so `goals.html` stays inside
  // the 450-line budget; every label still goes through the catalogue.
  function ensureWeeklyReviewView() {
    const main = document.querySelector(".goals-app .goals-views");
    if (main && !document.getElementById("review-view")) {
      const view = document.createElement("div");
      view.id = "review-view";
      view.className = "view-container";
      view.setAttribute("role", "tabpanel");
      view.setAttribute("aria-labelledby", "goals-tab-review");
      view.tabIndex = 0;
      view.innerHTML = '<section class="goals-review" aria-labelledby="goals-review-heading">' +
        '<header class="goals-review-head"><div>' +
        '<h2 id="goals-review-heading" data-i18n="goals-review-title">' +
        escapeHtml(tr("goals-review-title", "Weekly review")) + "</h2>" +
        '<p data-i18n="goals-review-hint">' +
        escapeHtml(tr("goals-review-hint",
          "What needs an owner this week: overdue check-ins, off-track results, outcomes waiting for review and failed automations.")) +
        "</p></div>" +
        '<button class="btn-runs" id="goals-review-refresh" type="button">' +
        '<span data-icon="refresh" aria-hidden="true"></span><span data-i18n="goals-refresh">' +
        escapeHtml(tr("goals-refresh", "Refresh")) + "</span></button></header>" +
        '<div class="goals-review-filters">' +
        '<label for="goals-review-period"><span data-i18n="goals-review-period">' +
        escapeHtml(tr("goals-review-period", "Period")) + "</span>" +
        '<select id="goals-review-period"></select></label>' +
        '<label for="goals-review-owner"><span data-i18n="goals-review-owner">' +
        escapeHtml(tr("goals-review-owner", "Owner")) + "</span>" +
        '<select id="goals-review-owner"></select></label>' +
        '<label for="goals-review-team"><span data-i18n="goals-review-team">' +
        escapeHtml(tr("goals-review-team", "Team")) + "</span>" +
        '<select id="goals-review-team"></select></label></div>' +
        '<p id="goals-review-status" class="goals-review-status" role="status" ' +
        'aria-live="polite" aria-atomic="true"></p>' +
        '<section id="goals-review-briefing" class="goals-review-briefing" ' +
        'aria-labelledby="goals-review-briefing-title"></section>' +
        '<section id="goals-review-target-changes" class="goals-review-target-changes" ' +
        'aria-labelledby="goals-review-target-changes-title" hidden></section>' +
        '<div id="goals-review-incomplete" class="goals-review-incomplete" hidden></div>' +
        '<div id="goals-review-list" class="goals-review-list" role="list" ' +
        'aria-label="' + escapeHtml(tr("goals-review-title", "Weekly review")) + '">' +
        '<p class="empty-message" data-i18n="goals-review-loading">' +
        escapeHtml(tr("goals-review-loading", "Loading the weekly review…")) + "</p></div>" +
        '<div id="goals-review-pagination" class="goals-review-pagination"></div></section>';
      const templates = main && main.querySelector("#templates-view");
      main.insertBefore(view, templates || null);
    }
    const toggle = document.querySelector(".goals-app .view-toggle");
    if (toggle && !document.getElementById("goals-tab-review")) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "view-btn";
      button.id = "goals-tab-review";
      button.dataset.view = "review";
      button.setAttribute("role", "tab");
      button.setAttribute("aria-selected", "false");
      button.setAttribute("aria-controls", "review-view");
      button.innerHTML = '<span data-icon="clipboard" aria-hidden="true"></span>' +
        '<span data-i18n="goals-review-tab">' +
        escapeHtml(tr("goals-review-tab", "Weekly review")) + "</span>";
      button.addEventListener("click", () => {
        if (typeof app.switchGoalsView === "function") app.switchGoalsView("review");
      });
      const templatesTab = document.getElementById("goals-tab-templates");
      toggle.insertBefore(button, templatesTab || null);
    }
    const refresh = document.getElementById("goals-review-refresh");
    if (refresh && refresh.dataset.bound !== "1") {
      refresh.dataset.bound = "1";
      refresh.addEventListener("click", () => app.loadWeeklyReview({ force: true }));
    }
  }


  Object.assign(app, { ensureWeeklyReviewView: ensureWeeklyReviewView });
})(window.__gbGoals = window.__gbGoals || {});
