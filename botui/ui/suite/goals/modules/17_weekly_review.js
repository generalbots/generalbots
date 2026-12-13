// #3374 — the weekly review: overdue check-ins, off-track results, pending
// task approvals and failed automations in one owner-focused list.
//
// The list is read from `GET /api/goals/review` (one statement, already scoped
// to the caller's units). Filters are applied in memory and kept across a
// reload, so opening a check-in and saving it returns to the same place and the
// same scroll position. A key result with no evidence is rendered as "No data",
// never as zero progress.
(function (app) {
  "use strict";

  const { state, t, escapeHtml } = app;

  function reviewState() {
    if (!state.review) {
      state.review = {
        items: [],
        counts: {},
        loaded: false,
        loading: false,
        failed: false,
        filters: { period: "", owner: "", team: "" },
        scroll: 0,
      };
    }
    return state.review;
  }

  function reviewT(key, fallback, params) {
    let value = "";
    try {
      value = typeof t === "function" ? t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    const text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function status(message, kind, retry) {
    const region = document.getElementById("goals-review-status");
    if (!region) return;
    region.textContent = message || "";
    region.dataset.kind = kind || "";
    if (!retry) return;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "btn-runs";
    button.textContent = reviewT("action-retry", "Retry");
    button.addEventListener("click", () => loadWeeklyReview({ force: true }));
    region.appendChild(document.createTextNode(" "));
    region.appendChild(button);
  }

  function when(value) {
    if (!value) return "";
    if (typeof app.formatDate === "function") {
      const formatted = app.formatDate(value);
      if (formatted) return formatted;
    }
    return String(value);
  }

  function number(value, hasData) {
    if (!hasData) return "—";
    if (value === null || value === undefined || value === "") return "—";
    const numeric = Number(value);
    if (!Number.isFinite(numeric)) return String(value);
    return String(Math.round(numeric * 100) / 100);
  }

  function categoryLabel(category) {
    return {
      failed_automation: ["goals-review-category-failed", "Failed automation"],
      pending_approval: ["goals-review-category-approval", "Outcome to review"],
      pending_task: ["goals-review-category-task", "Task approval"],
      overdue_check_in: ["goals-review-category-overdue", "Overdue check-in"],
      off_track: ["goals-review-category-off", "Off track"],
      missing_data: ["goals-review-category-missing", "No data"],
    }[category] || [category, category];
  }

  function nextActionLabel(action) {
    return {
      review_outcome: ["goals-review-action-review", "Review outcome"],
      fix_run: ["goals-review-action-fix", "Fix run"],
      open_task: ["goals-review-action-task", "Open task"],
      check_in: ["goals-review-action-check-in", "Check in"],
      review: ["goals-review-action-open", "Open result"],
    }[action] || ["goals-review-action-open", "Open"];
  }

  function optionHtml(value, label, selected) {
    return '<option value="' + escapeHtml(value) + '"' + (selected ? " selected" : "") +
      ">" + escapeHtml(label) + "</option>";
  }

  function fillFilters(items) {
    const filters = reviewState().filters;
    const periods = {};
    const owners = {};
    const teams = {};
    items.forEach((item) => {
      if (item.period) periods[item.period] = true;
      if (item.owner_id) owners[item.owner_id] = item.owner_name || item.owner_id.slice(0, 8);
      if (item.team_id) teams[item.team_id] = item.team_name || item.team_id.slice(0, 8);
      if (item.department_id) {
        teams[item.department_id] = item.department_name || item.department_id.slice(0, 8);
      }
    });
    const periodSelect = document.getElementById("goals-review-period");
    if (periodSelect) {
      periodSelect.innerHTML = optionHtml("", reviewT("goals-review-all-periods", "All periods"), !filters.period) +
        Object.keys(periods).sort().map((period) =>
          optionHtml(period, period, filters.period === period)).join("");
      filters.period = periodSelect.value;
    }
    const ownerSelect = document.getElementById("goals-review-owner");
    if (ownerSelect) {
      ownerSelect.innerHTML = optionHtml("", reviewT("goals-review-all-owners", "All owners"), !filters.owner) +
        Object.keys(owners).sort().map((id) =>
          optionHtml(id, owners[id], filters.owner === id)).join("");
      filters.owner = ownerSelect.value;
    }
    const teamSelect = document.getElementById("goals-review-team");
    if (teamSelect) {
      teamSelect.innerHTML = optionHtml("", reviewT("goals-review-all-teams", "All teams"), !filters.team) +
        Object.keys(teams).sort().map((id) =>
          optionHtml(id, teams[id], filters.team === id)).join("");
      filters.team = teamSelect.value;
    }
  }

  function visibleItems() {
    const filters = reviewState().filters;
    return reviewState().items.filter((item) => {
      if (filters.period && item.period !== filters.period) return false;
      if (filters.owner && String(item.owner_id) !== filters.owner) return false;
      if (filters.team &&
          String(item.team_id) !== filters.team &&
          String(item.department_id) !== filters.team) return false;
      return true;
    });
  }

  function primaryAction(item) {
    // The server names the next action (`review_outcome`, `fix_run`,
    // `open_task`, `check_in`, `review`); the row must run that action, not
    // collapse every unknown one into a check-in.
    const action = item && item.next_action;
    if (action === "review_outcome" || action === "fix_run" || action === "open_task" ||
        action === "check_in" || action === "review") return action;
    return "check_in";
  }

  function itemHtml(item, index) {
    const hasData = item.has_data !== false;
    const unit = item.unit ? " " + escapeHtml(item.unit) : "";
    const categories = (item.categories || []).map((category) => {
      const entry = categoryLabel(category);
      return '<span class="review-chip" data-review-category="' + escapeHtml(category) + '">' +
        escapeHtml(reviewT(entry[0], entry[1])) + "</span>";
    }).join("");
    const trend = item.trend === null || item.trend === undefined
      ? '<span class="review-trend" data-trend="none">' + escapeHtml(reviewT("goals-review-no-trend", "No trend")) + "</span>"
      : '<span class="review-trend" data-trend="' + (item.trend >= 0 ? "up" : "down") + '">' +
        (item.trend >= 0 ? "▲ +" : "▼ ") + escapeHtml(String(item.trend)) + unit + "</span>";
    const evidence = item.last_evidence_at
      ? escapeHtml(when(item.last_evidence_at))
      : '<span class="review-missing">' + escapeHtml(reviewT("goals-review-no-data", "No data")) + "</span>";
    const action = primaryAction(item);
    const label = nextActionLabel(action);
    const key = escapeHtml(item.key_result_id);
    return '<article class="review-item" role="listitem" tabindex="' + (index === 0 ? "0" : "-1") +
      '" data-review-item="' + key + '" data-review-action="' + action + '">' +
      '<header class="review-item-head"><div class="review-item-titles">' +
      '<h3 class="review-item-title">' + escapeHtml(item.key_result_title) + "</h3>" +
      '<p class="review-item-objective">' + escapeHtml(item.objective_title) +
      (item.period ? " · " + escapeHtml(item.period) : "") + "</p></div>" +
      '<div class="review-chips">' + categories + "</div></header>" +
      '<dl class="review-facts">' +
      "<div><dt>" + escapeHtml(reviewT("goals-review-baseline", "Baseline")) + "</dt><dd>" +
      escapeHtml(number(item.baseline, true)) + unit + "</dd></div>" +
      "<div><dt>" + escapeHtml(reviewT("goals-review-current", "Current")) + "</dt><dd>" +
      escapeHtml(number(item.current, hasData)) + unit + "</dd></div>" +
      "<div><dt>" + escapeHtml(reviewT("goals-review-target", "Target")) + "</dt><dd>" +
      escapeHtml(number(item.target, true)) + unit + "</dd></div>" +
      "<div><dt>" + escapeHtml(reviewT("goals-review-trend", "Trend")) + "</dt><dd>" + trend + "</dd></div>" +
      "<div><dt>" + escapeHtml(reviewT("goals-review-evidence", "Last evidence")) + "</dt><dd>" +
      evidence + "</dd></div>" +
      "<div><dt>" + escapeHtml(reviewT("goals-review-owner", "Owner")) + "</dt><dd>" +
      escapeHtml(item.owner_name || reviewT("goals-unassigned", "Unassigned")) + "</dd></div>" +
      "</dl>" +
      '<div class="review-item-actions">' +
      '<button class="btn-runs review-primary" type="button" data-review-open="' + key + '" ' +
      'data-review-do="' + action + '">' + escapeHtml(reviewT(label[0], label[1])) + "</button>" +
      (item.run_id ? '<button class="btn-run review-run" type="button" data-review-run="' +
        escapeHtml(item.run_id) + '">' + escapeHtml(reviewT("goals-review-open-run", "Open run")) + "</button>" : "") +
      (item.task_id && action !== "open_task" ? '<button class="btn-run review-task" type="button" data-review-task="' +
        escapeHtml(item.task_id) + '">' + escapeHtml(reviewT("goals-review-action-task", "Open task")) + "</button>" : "") +
      "</div></article>";
  }

  function renderWeeklyReview() {
    const list = document.getElementById("goals-review-list");
    if (!list) return;
    const review = reviewState();
    if (!review.loaded) {
      list.innerHTML = '<p class="empty-message">' + escapeHtml(reviewT("goals-review-loading", "Loading the weekly review…")) + "</p>";
      return;
    }
    const items = visibleItems();
    if (!items.length) {
      list.innerHTML = '<p class="empty-message">' + escapeHtml(
        review.items.length
          ? reviewT("goals-review-filtered-empty", "No item matches these filters.")
          : reviewT("goals-review-empty", "Nothing needs review this week."),
      ) + "</p>";
      return;
    }
    list.innerHTML = items.map(itemHtml).join("");
    restoreScroll();
  }

  function scrollHost() {
    return document.querySelector(".goals-app .goals-main") ||
      document.getElementById("goals-review-list");
  }

  function saveScroll() {
    const host = scrollHost();
    reviewState().scroll = host ? (host.scrollTop || 0) : 0;
  }

  function restoreScroll() {
    const review = reviewState();
    if (!review.scroll) return;
    const host = scrollHost();
    if (host) host.scrollTop = review.scroll;
  }

  async function loadWeeklyReview(options) {
    const review = reviewState();
    if (review.loading) return;
    review.loading = true;
    status(reviewT("goals-review-loading", "Loading the weekly review…"), "loading", false);
    try {
      const response = await fetch("/api/goals/review", { credentials: "include" });
      if (!response.ok) throw new Error("HTTP " + response.status);
      const payload = await response.json();
      if (!payload || !Array.isArray(payload.items)) throw new Error("invalid payload");
      review.items = payload.items;
      review.counts = payload.counts || {};
      review.loaded = true;
      review.failed = false;
      fillFilters(review.items);
      renderWeeklyReview();
      status("", "", false);
      if (options && options.announce) {
        status(reviewT("goals-review-updated", "Weekly review updated."), "success", false);
      }
    } catch (error) {
      console.error("Failed to load the weekly review:", error);
      review.failed = true;
      if (!review.loaded) {
        const list = document.getElementById("goals-review-list");
        if (list) {
          list.innerHTML = '<p class="empty-message">' +
            escapeHtml(reviewT("goals-review-error", "The review could not be loaded.")) + "</p>";
        }
      }
      status(reviewT("goals-review-error", "The review could not be loaded."), "error", true);
    } finally {
      review.loading = false;
    }
  }

  function openCheckIn(keyResultId) {
    saveScroll();
    if (typeof window.checkIn === "function") window.checkIn(keyResultId);
  }

  function openReviewItem(item) {
    if (!item) return;
    saveScroll();
    const action = primaryAction(item);
    if (action === "review_outcome" && typeof window.openAutotaskOutcome === "function") {
      window.openAutotaskOutcome(item.key_result_id);
      return;
    }
    if (action === "fix_run" && typeof app.openRunsForKeyResult === "function") {
      app.openRunsForKeyResult(item.key_result_id, item.key_result_title);
      return;
    }
    if (action === "open_task" && typeof window.openDeepLink === "function") {
      window.openDeepLink("tasks", { task_id: item.task_id });
      return;
    }
    openCheckIn(item.key_result_id);
  }

  function onOpen(event) {
    const trigger = event.target.closest && event.target.closest("[data-review-open]");
    if (!trigger) return;
    const id = trigger.getAttribute("data-review-open");
    const item = reviewState().items.find((entry) => entry.key_result_id === id);
    openReviewItem(item);
  }

  function onRun(event) {
    const trigger = event.target.closest && event.target.closest("[data-review-run]");
    if (!trigger) return;
    const runId = trigger.getAttribute("data-review-run");
    const item = reviewState().items.find((entry) => entry.run_id === runId);
    if (item && typeof app.openRunsForKeyResult === "function") {
      app.openRunsForKeyResult(item.key_result_id, item.key_result_title);
    }
  }

  function onTask(event) {
    const trigger = event.target.closest && event.target.closest("[data-review-task]");
    if (!trigger) return;
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink("tasks", { task_id: trigger.getAttribute("data-review-task") });
    }
  }

  // Keyboard: arrows move between rows, Enter opens the row's primary action.
  // A focused button inside the row keeps its native Enter/Space activation.
  function onKeydown(event) {
    const item = event.target.closest && event.target.closest("[data-review-item]");
    if (!item) return;
    const interactive = event.target.closest &&
      event.target.closest("button, a, input, select, textarea");
    if (interactive && (event.key === "Enter" || event.key === " ")) return;
    const items = Array.prototype.slice.call(
      document.querySelectorAll("#goals-review-list [data-review-item]"),
    );
    const index = items.indexOf(item);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const next = event.key === "ArrowDown"
        ? items[Math.min(items.length - 1, index + 1)]
        : items[Math.max(0, index - 1)];
      items.forEach((row) => { row.tabIndex = -1; });
      if (next) {
        next.tabIndex = 0;
        next.focus();
      }
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const data = reviewState().items.find(
        (entry) => entry.key_result_id === item.getAttribute("data-review-item"),
      );
      openReviewItem(data);
    }
  }

  function ensureReviewView() {
    if (typeof app.ensureWeeklyReviewView === "function") app.ensureWeeklyReviewView();
  }

  function bindFilters() {
    ["goals-review-period", "goals-review-owner", "goals-review-team"].forEach((id) => {
      const select = document.getElementById(id);
      if (!select || select.dataset.bound === "1") return;
      select.dataset.bound = "1";
      select.addEventListener("change", () => {
        const filters = reviewState().filters;
        filters.period = (document.getElementById("goals-review-period") || {}).value || "";
        filters.owner = (document.getElementById("goals-review-owner") || {}).value || "";
        filters.team = (document.getElementById("goals-review-team") || {}).value || "";
        renderWeeklyReview();
      });
    });
  }

  // A saved check-in fires `objectiveCreated`; reload the numbers in place and
  // keep the filters/scroll position.
  function onSaved() {
    if (state.currentView !== "review") return;
    saveScroll();
    loadWeeklyReview({ announce: true });
  }

  document.addEventListener("click", onOpen);
  document.addEventListener("click", onRun);
  document.addEventListener("click", onTask);
  document.addEventListener("keydown", onKeydown);
  document.body.addEventListener("objectiveCreated", onSaved);
  document.body.addEventListener("objectiveUpdated", onSaved);
  document.addEventListener("goals:autotask-updated", onSaved);

  Object.assign(app, {
    loadWeeklyReview,
    renderWeeklyReview,
    visibleReviewItems: visibleItems,
    reviewState,
  });

  ensureReviewView();
  document.addEventListener("DOMContentLoaded", bindFilters);
})(window.__gbGoals = window.__gbGoals || {});
