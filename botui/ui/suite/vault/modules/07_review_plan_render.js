/* #4101 — upcoming reviews grouped by owner or week: sections, counts,
 * completion and reschedule actions. Review dates stay separate from expiry. */
(function (window) {
  "use strict";
  var Vault = window.Vault;
  if (!Vault) return;
  var planner = Vault.reviewPlanner;
  if (!planner) return;

  var SECTIONS = ["overdue", "upcoming", "unassigned", "unscheduled"];
  var SECTION_FALLBACK = {
    overdue: "Overdue",
    upcoming: "Next 30 days",
    unassigned: "Unassigned",
    unscheduled: "Unscheduled"
  };

  function t(key, fallback, params) {
    var text = Vault.t ? Vault.t(key, fallback, params) : fallback;
    var value = String(text == null ? "" : text);
    Object.keys(params || {}).forEach(function (name) {
      value = value.split("{ $ " + name + " }").join(String(params[name]));
      value = value.split("{ $" + name + " }").join(String(params[name]));
      value = value.split("{" + name + "}").join(String(params[name]));
    });
    return value;
  }

  function esc(value) {
    return Vault.esc ? Vault.esc(value) : String(value == null ? "" : value);
  }

  function state() {
    return Vault.state || (Vault.state = {});
  }

  function view() {
    var current = state();
    if (!current.reviewView) {
      current.reviewView = { open: false, workspace: "", groupBy: "owner", byWorkspace: {} };
    }
    if (!current.reviewView.byWorkspace) current.reviewView.byWorkspace = {};
    return current.reviewView;
  }

  function clone(value) {
    return JSON.parse(JSON.stringify(value || {}));
  }

  function groupRows(rows, groupBy) {
    var groups = [];
    var index = Object.create(null);
    rows.forEach(function (row) {
      var key;
      var label;
      if (groupBy === "week") {
        key = row.dueDate ? planner.weekStart(row.dueDate) : "undated";
        label = row.dueDate
          ? t("vault-review-week", "Week of { $date }", { date: planner.weekStart(row.dueDate) })
          : t("vault-review-undated", "No review date");
      } else {
        key = row.owner || "unassigned";
        label = row.owner || t("vault-review-owner-unassigned", "Unassigned");
      }
      if (!index[key]) {
        index[key] = { key: key, label: label, rows: [] };
        groups.push(index[key]);
      }
      index[key].rows.push(row);
    });
    groups.forEach(function (group) {
      group.rows.sort(function (left, right) {
        if (left.dueDate !== right.dueDate) return String(left.dueDate) < String(right.dueDate) ? -1 : 1;
        return left.label < right.label ? -1 : 1;
      });
    });
    groups.sort(function (left, right) {
      if (left.key === "undated") return 1;
      if (right.key === "undated") return -1;
      return left.label < right.label ? -1 : 1;
    });
    return groups;
  }

  function historyHtml(row) {
    if (!row.history.length) return "";
    var entries = row.history.map(function (entry) {
      var when = entry.at ? Vault.formatDate(entry.at)
        : entry.dueDate ? planner.formatDay(entry.dueDate) : "";
      var text = entry.action === "completed"
        ? t("vault-review-history-completed", "Completed { $date }", { date: when })
        : t("vault-review-history-rescheduled", "Rescheduled to { $date }", { date: when });
      return "<li>" + esc(text) + "</li>";
    }).join("");
    return '<details class="vault-review-history"><summary>' +
      esc(t("vault-review-history", "History")) + " (" + row.history.length + ")</summary><ul>" +
      entries + "</ul></details>";
  }

  function actionHtml(row) {
    var key = esc(row.key);
    var html = '<div class="vault-review-actions">';
    if (row.status !== "completed") {
      html += '<button type="button" class="vault-btn" data-vault-review-action="complete" data-key="' + key +
        '" aria-label="' + esc(t("vault-review-complete-label", "Mark { $label } review complete", { label: row.label })) +
        '">' + esc(t("vault-review-complete", "Complete review")) + "</button>";
    }
    html += '<label class="vault-field vault-review-date"><span class="vault-label">' +
      esc(t("vault-review-date", "Review date")) + "</span>" +
      '<input type="date" data-vault-review-date value="' + esc(row.dueDate || "") +
      '" aria-label="' + esc(t("vault-review-date-label", "New review date for { $label }", { label: row.label })) +
      '" /></label>' +
      '<button type="button" class="vault-btn" data-vault-review-action="reschedule" data-key="' + key +
      '" aria-label="' + esc(t("vault-review-reschedule-label", "Reschedule { $label }", { label: row.label })) +
      '">' + esc(t("vault-review-reschedule", "Reschedule")) + "</button></div>";
    return html;
  }

  function rowHtml(row) {
    var badge = row.status === "completed"
      ? ' <span class="vault-review-badge">' + esc(t("vault-review-completed-badge", "Completed")) + "</span>"
      : "";
    var due = row.dueDate
      ? '<time datetime="' + esc(row.dueDate) + '">' + esc(planner.formatDay(row.dueDate)) + "</time>"
      : esc(t("vault-review-unscheduled-date", "No review date"));
    var expiry = row.expiry
      ? '<time datetime="' + esc(row.expiry) + '">' + esc(Vault.formatDate(row.expiry)) + "</time>"
      : esc(t("vault-review-no-expiry", "No expiry"));
    return '<li class="vault-review-row" data-vault-review-key="' + esc(row.key) +
      '" data-vault-review-status="' + esc(row.status) +
      '" data-vault-review-expiry="' + esc(row.expiry) + '">' +
      '<div class="vault-review-label"><strong>' + esc(row.label) + "</strong>" + badge + "</div>" +
      '<dl class="vault-review-meta">' +
      "<div><dt>" + esc(t("vault-review-owner", "Owner")) + "</dt><dd>" +
      esc(row.owner || t("vault-review-owner-unassigned", "Unassigned")) + "</dd></div>" +
      "<div><dt>" + esc(t("vault-review-due", "Review due")) + "</dt><dd>" + due + "</dd></div>" +
      "<div><dt>" + esc(t("vault-review-expiry", "Expiry")) + "</dt><dd>" + expiry + "</dd></div>" +
      "</dl>" +
      '<p class="vault-review-preview" data-vault-review-preview hidden></p>' +
      historyHtml(row) + actionHtml(row) + "</li>";
  }

  function listHtml(rows, groupBy) {
    if (!rows.length) {
      return '<p class="vault-review-empty">' +
        esc(t("vault-review-empty", "No reviews in this section.")) + "</p>";
    }
    return '<ul class="vault-review-list">' + groupRows(rows, groupBy).map(function (group) {
      return '<li class="vault-review-group"><h4>' + esc(group.label) + "</h4>" +
        '<ul class="vault-review-rows">' + group.rows.map(rowHtml).join("") + "</ul></li>";
    }).join("") + "</ul>";
  }

  function sectionHtml(kind, rows, groupBy) {
    return '<section class="vault-review-section" data-vault-review-section="' + kind + '">' +
      "<h3><span>" + esc(t("vault-review-section-" + kind, SECTION_FALLBACK[kind])) +
      '</span> <span class="vault-review-count" data-vault-review-section-count="' + kind + '">' +
      rows.length + "</span></h3>" + listHtml(rows, groupBy) + "</section>";
  }

  function showError(message) {
    var box = document.getElementById("vault-review-error");
    if (!box) return;
    box.hidden = false;
    box.textContent = message;
  }

  function setRetry(visible) {
    var retry = document.getElementById("vault-review-retry");
    if (retry) retry.hidden = !visible;
  }

  function clearError() {
    var box = document.getElementById("vault-review-error");
    if (box) {
      box.hidden = true;
      box.textContent = "";
    }
    setRetry(false);
  }

  function announce(message) {
    var status = document.getElementById("vault-review-status");
    if (status) status.textContent = message || "";
  }

  function basePlan(row) {
    return {
      key: row.key,
      workspace: row.workspace,
      recordId: row.recordId,
      cycleId: row.cycleId,
      dueDate: row.dueDate || "",
      status: row.status === "completed" ? "completed" : "open",
      completedAt: row.completedAt || null,
      history: row.history.slice()
    };
  }

  function commit(key, row, mutate, successMessage) {
    var all = clone(state().reviewPlans);
    var plan = all[key] || basePlan(row);
    if (!Array.isArray(plan.history)) plan.history = [];
    mutate(plan);
    all[key] = plan;
    try {
      planner.store.save(all);
    } catch (ignore) {
      state().reviewPending = { key: key, row: row, mutate: mutate, successMessage: successMessage };
      showError(t("vault-review-save-error", "The review change was not saved. Retry to apply it."));
      setRetry(true);
      renderAgenda();
      return false;
    }
    state().reviewPlans = all;
    state().reviewPending = null;
    clearError();
    announce(successMessage);
    renderAgenda();
    return true;
  }

  function completeReview(key) {
    var row = planner.rowByKey(key);
    if (!row || row.status === "completed") return;
    var at = new Date().toISOString();
    commit(key, row, function (plan) {
      plan.status = "completed";
      plan.completedAt = at;
      plan.completedDue = row.dueDate || null;
      plan.history.push({ action: "completed", at: at, dueDate: row.dueDate || null });
    }, t("vault-review-completed", "Review completed. The record expiry is unchanged."));
  }

  function rescheduleReview(key, next) {
    var row = planner.rowByKey(key);
    if (!row) return;
    var value = String(next || "").trim();
    if (!planner.parseDay(value)) {
      showError(t("vault-review-date-required", "Choose a review date first."));
      return;
    }
    var at = new Date().toISOString();
    commit(key, row, function (plan) {
      var before = plan.dueDate || "";
      plan.dueDate = value;
      plan.status = "open";
      plan.completedAt = null;
      plan.history.push({ action: "rescheduled", at: at, from: before, dueDate: value });
    }, t("vault-review-rescheduled", "Review date updated. The record expiry is unchanged."));
  }

  function retry() {
    var pending = state().reviewPending;
    if (!pending || !planner.rowByKey(pending.key) || state().reviewPending !== pending) return;
    state().reviewPending = null;
    clearError();
    commit(pending.key, pending.row, pending.mutate, pending.successMessage);
  }

  function fillWorkspaces(rows) {
    var select = document.getElementById("vault-review-workspace");
    var current = view();
    var list = planner.workspacesOf(rows);
    if (current.workspace && list.indexOf(current.workspace) === -1) current.workspace = "";
    if (!current.workspace) current.workspace = list[0];
    if (select) {
      select.innerHTML = list.map(function (workspace) {
        var label = workspace === "default"
          ? t("vault-review-workspace-default", "Default workspace")
          : workspace;
        return '<option value="' + esc(workspace) + '"' +
          (workspace === current.workspace ? " selected" : "") + ">" + esc(label) + "</option>";
      }).join("");
      select.value = current.workspace;
    }
    return current.workspace;
  }

  function renderAgenda() {
    var panel = document.getElementById("vault-review-panel");
    if (!panel) return;
    var current = view();
    var toggle = document.getElementById("vault-review-open");
    if (toggle) toggle.setAttribute("aria-expanded", current.open ? "true" : "false");
    panel.hidden = !current.open;
    if (!current.open) return;
    var data = planner.rows(state().items || [], planner.localDay(new Date()));
    var workspace = fillWorkspaces(data.rows);
    var buckets = { overdue: [], upcoming: [], unassigned: [], unscheduled: [], completed: [] };
    data.rows.forEach(function (row) {
      if (row.workspace !== workspace) return;
      var bucket = planner.bucket(row, data.today);
      if (buckets[bucket]) buckets[bucket].push(row);
    });
    var summary = document.getElementById("vault-review-summary");
    if (summary) {
      summary.innerHTML = ["overdue", "upcoming", "unassigned", "unscheduled", "completed"].map(function (kind) {
        var label = kind === "completed"
          ? t("vault-review-section-completed", "Completed")
          : t("vault-review-section-" + kind, SECTION_FALLBACK[kind]);
        return '<span class="vault-review-count" data-vault-review-count="' + kind + '">' +
          "<strong>" + buckets[kind].length + "</strong> " + esc(label) + "</span>";
      }).join("");
    }
    var agenda = document.getElementById("vault-review-agenda");
    if (agenda) {
      agenda.innerHTML = SECTIONS.map(function (kind) {
        return sectionHtml(kind, buckets[kind], current.groupBy);
      }).join("") +
        '<section class="vault-review-section" data-vault-review-section="completed">' +
        "<h3><span>" + esc(t("vault-review-section-completed", "Completed")) +
        '</span> <span class="vault-review-count" data-vault-review-section-count="completed">' +
        buckets.completed.length + "</span></h3>" +
        listHtml(buckets.completed, current.groupBy) + "</section>";
    }
    if (state().reviewPending) setRetry(true);
  }

  function selectWorkspace(next) {
    var current = view();
    current.byWorkspace[current.workspace || ""] = { groupBy: current.groupBy };
    current.workspace = String(next || "");
    var saved = current.byWorkspace[current.workspace];
    current.groupBy = saved && saved.groupBy ? saved.groupBy : "owner";
    var group = document.getElementById("vault-review-group");
    if (group) group.value = current.groupBy;
    renderAgenda();
  }

  function bind() {
    var toggle = document.getElementById("vault-review-open");
    if (toggle) {
      toggle.addEventListener("click", function () {
        var current = view();
        current.open = !current.open;
        renderAgenda();
        if (current.open) announce(t("vault-review-title", "Upcoming reviews"));
      });
    }
    var group = document.getElementById("vault-review-group");
    if (group) {
      group.addEventListener("change", function () {
        var current = view();
        current.groupBy = group.value === "week" ? "week" : "owner";
        current.byWorkspace[current.workspace || ""] = { groupBy: current.groupBy };
        renderAgenda();
      });
    }
    var workspace = document.getElementById("vault-review-workspace");
    if (workspace) {
      workspace.addEventListener("change", function () { selectWorkspace(workspace.value); });
    }
    var agenda = document.getElementById("vault-review-agenda");
    if (agenda) {
      agenda.addEventListener("input", function (event) {
        var input = event.target.closest ? event.target.closest("[data-vault-review-date]") : null;
        if (!input) return;
        var rowNode = input.closest("[data-vault-review-key]");
        var preview = rowNode ? rowNode.querySelector("[data-vault-review-preview]") : null;
        if (!preview) return;
        var value = String(input.value || "").trim();
        if (!planner.parseDay(value)) {
          preview.hidden = true;
          preview.textContent = "";
          return;
        }
        var expiry = rowNode.getAttribute("data-vault-review-expiry");
        preview.hidden = false;
        preview.textContent = t("vault-review-preview",
          "Review date will become { $date }. Expiry stays { $expiry }.", {
            date: planner.formatDay(value),
            expiry: expiry ? Vault.formatDate(expiry) : t("vault-review-no-expiry", "No expiry")
          });
      });
      agenda.addEventListener("click", function (event) {
        var action = event.target.closest ? event.target.closest("[data-vault-review-action]") : null;
        if (!action) return;
        var key = action.getAttribute("data-key");
        var kind = action.getAttribute("data-vault-review-action");
        if (kind === "complete") {
          completeReview(key);
        } else if (kind === "reschedule") {
          var rowNode = action.closest("[data-vault-review-key]");
          var input = rowNode ? rowNode.querySelector("[data-vault-review-date]") : null;
          rescheduleReview(key, input ? input.value : "");
        }
      });
    }
    var retryButton = document.getElementById("vault-review-retry");
    if (retryButton) retryButton.addEventListener("click", retry);
    var baseRenderList = Vault.renderList;
    Vault.renderList = function () {
      if (typeof baseRenderList === "function") baseRenderList();
      renderAgenda();
    };
    clearError();
    renderAgenda();
  }

  Vault.reviewPlanner.complete = completeReview;
  Vault.reviewPlanner.reschedule = rescheduleReview;
  Vault.reviewPlanner.render = renderAgenda;
  Vault.reviewPlanner.retry = retry;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window);
