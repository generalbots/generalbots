// #3374/#4220/#4221/#4222 — weekly review, pagination, briefing and follow-up hooks.
(function (app) {
  "use strict";
  const { state, t, escapeHtml } = app;
  let reviewLoads = 0;
  function reviewState() {
    if (!state.review) {
      state.review = {
        items: [], counts: {}, loaded: false, loading: false, failed: false,
        filters: { period: "", owner: "", team: "" }, scroll: 0,
        total: 0, authorizedTotal: 0, cursor: null, hasMore: false,
        truncated: false, complete: true, filterOptions: null, briefing: null,
        targetChanges: [],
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
      pending_task: ["goals-review-category-task", "Work in progress"],
      overdue_check_in: ["goals-review-category-overdue", "Overdue check-in"],
      off_track: ["goals-review-category-off", "Off track"],
      missing_data: ["goals-review-category-missing", "No data"],
      missed_deadline: ["goals-review-category-deadline", "Missed deadline"],
      behind_pace: ["goals-review-category-pace", "Behind pace"],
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
  function fillFilters(items, options) {
    const filters = reviewState().filters;
    const periods = {}, owners = {}, teams = {}, opt = options || {};
    (opt.periods || []).forEach((p) => { if (p) periods[p] = String(p); });
    (opt.owners || []).forEach((o) => { if (o && o.id) owners[o.id] = o.name || o.id.slice(0, 8); });
    (opt.teams || []).forEach((t) => { if (t && t.id) teams[t.id] = t.name || t.id.slice(0, 8); });
    items.forEach((item) => {
      if (item.period) periods[item.period] = String(item.period);
      if (item.owner_id) owners[item.owner_id] = item.owner_name || item.owner_id.slice(0, 8);
      if (item.team_id) teams[item.team_id] = item.team_name || item.team_id.slice(0, 8);
      if (item.department_id) teams[item.department_id] = item.department_name || item.department_id.slice(0, 8);
    });
    const fill = (id, values, allKey, allLabel, field) => {
      const select = document.getElementById(id);
      if (!select) return;
      select.innerHTML = optionHtml("", reviewT(allKey, allLabel), !filters[field]) +
        Object.keys(values).sort().map((key) => optionHtml(key, values[key], filters[field] === key)).join("");
      filters[field] = select.value;
    };
    fill("goals-review-period", periods, "goals-review-all-periods", "All periods", "period");
    fill("goals-review-owner", owners, "goals-review-all-owners", "All owners", "owner");
    fill("goals-review-team", teams, "goals-review-all-teams", "All teams", "team");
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
    const action = item && item.next_action;
    if (action === "review_outcome" || action === "fix_run" || action === "open_task" ||
        action === "check_in" || action === "review") return action;
    return "check_in";
  }
  function reviewIsIncomplete(review) {
    if (!review || !review.loaded || review.failed) return true;
    if (review.truncated || review.hasMore || review.complete === false) return true;
    if (review.cursor || review.nextCursor) return true;
    if (Number(review.total || 0) > review.items.length) return true;
    return false;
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
    const action = primaryAction(item), label = nextActionLabel(action), key = escapeHtml(item.key_result_id);
    const fact = (title, value) => "<div><dt>" + escapeHtml(title) + "</dt><dd>" + value + "</dd></div>";
    return '<article class="review-item" role="listitem" tabindex="' + (index === 0 ? "0" : "-1") +
      '" data-review-item="' + key + '" data-review-action="' + action + '">' +
      '<header class="review-item-head"><div class="review-item-titles">' +
      '<h3 class="review-item-title">' + escapeHtml(item.key_result_title) + "</h3>" +
      '<p class="review-item-objective">' + escapeHtml(item.objective_title) +
      (item.period ? " · " + escapeHtml(item.period) : "") + "</p></div>" +
      '<div class="review-chips">' + categories + "</div></header>" +
      '<dl class="review-facts">' +
      fact(reviewT("goals-review-baseline", "Baseline"), escapeHtml(number(item.baseline, true)) + unit) +
      fact(reviewT("goals-review-current", "Current"), escapeHtml(number(item.current, hasData)) + unit) +
      fact(reviewT("goals-review-target", "Target"), escapeHtml(number(item.target, true)) + unit) +
      fact(reviewT("goals-review-trend", "Trend"), trend) +
      fact(reviewT("goals-review-evidence", "Last evidence"), evidence) +
      fact(reviewT("goals-review-owner", "Owner"), escapeHtml(item.owner_name || reviewT("goals-unassigned", "Unassigned"))) +
      "</dl>" +
      '<div class="review-item-actions">' +
      '<button class="btn-runs review-primary" type="button" data-review-open="' + key + '" ' +
      'data-review-do="' + action + '">' + escapeHtml(reviewT(label[0], label[1])) + "</button>" +
      (action !== "check_in" ? '<button class="btn-run review-check-in" type="button" data-review-open="' +
        key + '" data-review-do="check_in">' + escapeHtml(reviewT("goals-review-action-check-in", "Check in")) + "</button>" : "") +
      (action !== "review" ? '<button class="btn-run review-open-result" type="button" data-review-open="' +
        key + '" data-review-do="review">' + escapeHtml(reviewT("goals-review-action-open-result", "Open result")) + "</button>" : "") +
      (item.run_id ? '<button class="btn-run review-run" type="button" data-review-run="' +
        escapeHtml(item.run_id) + '">' + escapeHtml(reviewT("goals-review-open-run", "Open run")) + "</button>" : "") +
      (item.task_id && action !== "open_task" ? '<button class="btn-run review-task" type="button" data-review-task="' +
        escapeHtml(item.task_id) + '">' + escapeHtml(reviewT("goals-review-action-task", "Open task")) + "</button>" : "") +
      "</div></article>";
  }
  function incompleteHtml(review) {
    const message = review.truncated
      ? reviewT("goals-review-truncated", "The review is partial: it reached the scan limit. Results may be missing.")
      : reviewT("goals-review-partial", "The review is partial: more results exist. Load more or retry.");
    const more = review.hasMore && review.cursor
      ? ' <button class="btn-runs" type="button" data-review-more="' + escapeHtml(review.cursor) + '">' +
        escapeHtml(reviewT("goals-review-load-more", "Load more")) + "</button>"
      : "";
    const retry = ' <button class="btn-run" type="button" data-review-retry="1">' +
      escapeHtml(reviewT("action-retry", "Retry")) + "</button>";
    return '<p class="review-incomplete-message" role="status">' + escapeHtml(message) + more + retry + "</p>";
  }
  function renderIncomplete(review, incomplete) {
    const box = document.getElementById("goals-review-incomplete");
    if (!box) return false;
    box.hidden = !incomplete;
    box.innerHTML = incomplete ? incompleteHtml(review) : "";
    return true;
  }
  function renderBriefing(review) {
    if (typeof app.renderReviewBriefing === "function") app.renderReviewBriefing(review);
  }

  function renderTargetChanges(review) {
    const box = document.getElementById("goals-review-target-changes");
    if (!box) return;
    const events = review.targetChanges || [];
    if (!events.length) {
      box.hidden = true;
      box.innerHTML = "";
      return;
    }
    box.hidden = false;
    box.innerHTML = '<h3 id="goals-review-target-changes-title">' +
      escapeHtml(reviewT("goals-commitment-history-title", "Target changes")) + "</h3>" +
      '<ul class="kr-history-list" role="list">' + events.map((event) => {
        const reason = event.reason
          ? '<span class="kr-history-note">' + escapeHtml(event.reason) + "</span>"
          : (event.sensitive_restricted
            ? '<span class="kr-history-note">' + escapeHtml(reviewT(
                "goals-commitment-sensitive-restricted",
                "Reason and evidence are restricted to permitted viewers.")) + "</span>"
            : "");
        const target = event.previous_target !== null && event.previous_target !== undefined
          ? reviewT("goals-commitment-target-change", "Target { $before } → { $after }", {
              before: number(event.previous_target, true),
              after: number(event.new_target, true),
            })
          : reviewT("goals-commitment-target-initial", "Initial target { $target }", {
              target: number(event.new_target, true),
            });
        return '<li class="kr-history-item" data-target-change="' + escapeHtml(event.key_result_id) +
          '" data-revision="' + escapeHtml(event.revision) + '">' +
          '<span class="kr-history-when">' + escapeHtml(event.key_result_title) + " · " +
          escapeHtml(event.objective_title) + "</span>" +
          '<span class="kr-history-value">' + escapeHtml(target) + "</span>" +
          '<span class="kr-history-source">' + escapeHtml(reviewT(
            "goals-commitment-revision-title", "Revision { $revision }",
            { revision: event.revision })) + " · " + escapeHtml(event.status) + "</span>" +
          (event.changed_fields && event.changed_fields.length
            ? '<span class="kr-history-note">' + escapeHtml(reviewT(
                "goals-commitment-changed-fields", "Changed: { $fields }",
                { fields: event.changed_fields.join(", ") })) + "</span>"
            : "") + reason +
          '<button class="btn-run" type="button" data-commitment-open="' +
          escapeHtml(event.key_result_id) + '">' + escapeHtml(reviewT(
            "goals-commitment-open-revisions", "Commitment and revisions")) + "</button></li>";
      }).join("") + "</ul>";
  }

  function renderWeeklyReview() {
    const list = document.getElementById("goals-review-list");
    if (!list) return;
    const review = reviewState();
    if (!review.loaded) {
      list.innerHTML = '<p class="empty-message">' + escapeHtml(reviewT("goals-review-loading", "Loading the weekly review…")) + "</p>";
      return;
    }
    const incomplete = reviewIsIncomplete(review), externalIncomplete = renderIncomplete(review, incomplete);
    renderBriefing(review);
    renderTargetChanges(review);
    const items = visibleItems();
    if (!items.length) {
      if (incomplete) {
        list.innerHTML = (externalIncomplete ? "" : incompleteHtml(review)) +
          '<p class="empty-message">' + escapeHtml(reviewT("goals-review-partial-empty", "No loaded result matches yet, but the review is incomplete.")) + "</p>";
        return;
      }
      list.innerHTML = '<p class="empty-message">' + escapeHtml(review.items.length
        ? reviewT("goals-review-filtered-empty", "No item matches these filters.")
        : reviewT("goals-review-empty", "Nothing needs review this week.")) + "</p>";
      return;
    }
    list.innerHTML = items.map(itemHtml).join("") +
      (incomplete && !externalIncomplete ? '<div class="goals-review-incomplete">' + incompleteHtml(review) + "</div>" : "");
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
  function reviewFetchUrl(cursor, filters) {
    const params = [];
    const active = filters || reviewState().filters;
    if (active.period) params.push("period=" + encodeURIComponent(active.period));
    if (active.owner) params.push("owner=" + encodeURIComponent(active.owner));
    if (active.team) params.push("team=" + encodeURIComponent(active.team));
    if (cursor) params.push("cursor=" + encodeURIComponent(cursor));
    return "/api/goals/review" + (params.length ? "?" + params.join("&") : "");
  }
  async function loadWeeklyReview(options) {
    const review = reviewState();
    const append = !!(options && options.append && !options.force);
    if (append && review.loading) return;
    const sequence = ++reviewLoads; review.loading = true;
    status(reviewT("goals-review-loading", "Loading the weekly review…"), "loading", false);
    try {
      const response = await fetch(
        reviewFetchUrl(append ? review.cursor : null, review.filters),
        { credentials: "include" },
      );
      if (!response.ok) throw new Error("HTTP " + response.status);
      const payload = await response.json();
      if (!payload || !Array.isArray(payload.items)) throw new Error("invalid payload");
      if (sequence !== reviewLoads) return;
      if (append) {
        const seen = {};
        review.items.forEach((entry) => { if (entry && entry.key_result_id) seen[entry.key_result_id] = true; });
        payload.items.forEach((entry) => {
          const id = entry && entry.key_result_id;
          if (id && seen[id]) return;
          if (id) seen[id] = true;
          review.items.push(entry);
        });
      } else {
        review.items = payload.items;
      }
      review.counts = payload.counts || {};
      review.total = typeof payload.total === "number" ? payload.total : review.items.length;
      review.authorizedTotal = typeof payload.authorized_total === "number"
        ? payload.authorized_total : review.total;
      review.cursor = payload.cursor || payload.next_cursor || null;
      review.hasMore = payload.has_more === true || !!review.cursor;
      review.truncated = payload.truncated === true;
      review.complete = payload.complete === undefined ? !review.truncated : payload.complete !== false;
      if (payload.filter_options) review.filterOptions = payload.filter_options;
      if (payload.briefing) review.briefing = payload.briefing;
      review.targetChanges = Array.isArray(payload.target_change_events)
        ? payload.target_change_events : [];
      review.loaded = true;
      review.failed = false;
      fillFilters(review.items, review.filterOptions);
      bindFilters();
      renderWeeklyReview();
      status("", "", false);
      if (options && options.announce) {
        status(reviewT("goals-review-updated", "Weekly review updated."), "success", false);
      }
    } catch (error) {
      if (sequence !== reviewLoads) return;
      console.error("Failed to load the weekly review:", error);
      review.failed = true;
      if (!review.loaded) {
        const list = document.getElementById("goals-review-list");
        if (list) {
          list.innerHTML = '<p class="empty-message">' +
            escapeHtml(reviewT("goals-review-error", "The review could not be loaded.")) + "</p>";
        }
      } else {
        renderWeeklyReview();
      }
      status(reviewT("goals-review-error", "The review could not be loaded."), "error", true);
    } finally { if (sequence === reviewLoads) review.loading = false; }
  }
  function loadMoreWeeklyReview() {
    const review = reviewState();
    if (!review.hasMore || !review.cursor) return Promise.resolve();
    return loadWeeklyReview({ append: true });
  }
  function openCheckIn(keyResultId) {
    saveScroll();
    if (typeof window.checkIn === "function") window.checkIn(keyResultId);
  }
  function openReviewItem(item, explicitAction) {
    if (!item) return;
    saveScroll();
    const action = explicitAction || primaryAction(item);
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
    if (action === "review") {
      if (typeof app.openReviewResult === "function") {
        app.openReviewResult(item.key_result_id, item);
        return;
      }
      openCheckIn(item.key_result_id);
      return;
    }
    openCheckIn(item.key_result_id);
  }
  function onOpen(event) {
    const trigger = event.target.closest && event.target.closest("[data-review-open]");
    if (!trigger) return;
    const id = trigger.getAttribute("data-review-open");
    const item = reviewState().items.find((entry) => entry.key_result_id === id);
    const explicit = trigger.getAttribute("data-review-do");
    openReviewItem(item, explicit || null);
  }
  function onReviewControl(event) {
    const trigger = event.target.closest && event.target.closest(
      "[data-review-more], [data-review-retry]",
    );
    if (!trigger || !trigger.closest) return;
    if (trigger.closest("[data-review-more]")) {
      loadMoreWeeklyReview();
      return;
    }
    if (trigger.closest("[data-review-retry]")) loadWeeklyReview({ force: true });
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
        // Server filters before its bounded scan; clearing a filter must re-query.
        loadWeeklyReview({ force: true });
      });
    });
  }
  function onSaved() {
    if (state.currentView !== "review") return;
    saveScroll();
    loadWeeklyReview({ announce: true });
  }
  document.addEventListener("click", onOpen);
  document.addEventListener("click", onReviewControl);
  document.addEventListener("click", onRun);
  document.addEventListener("click", onTask);
  document.addEventListener("keydown", onKeydown);
  document.body.addEventListener("objectiveCreated", onSaved);
  document.body.addEventListener("objectiveUpdated", onSaved);
  document.addEventListener("goals:autotask-updated", onSaved);
  Object.assign(app, {
    loadWeeklyReview,
    loadMoreWeeklyReview,
    renderWeeklyReview,
    visibleReviewItems: visibleItems,
    reviewState,
    reviewIsIncomplete,
    reviewFetchUrl,
    openCheckIn,
  });
  ensureReviewView();
  document.addEventListener("DOMContentLoaded", bindFilters);
})(window.__gbGoals = window.__gbGoals || {});
