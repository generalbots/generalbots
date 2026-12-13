"use strict";
/* #3605 — markup and panel chrome for the desktop activity view. */
(function (window) {
  var A = window.GBActivity = window.GBActivity || {};
  var esc = A.esc;

  A.progressHtml = function (item) {
    var progress = item.progress || {};
    var label = progress.label ? '<span class="gba2-progress-label">' + esc(progress.label) + "</span>" : "";
    if (progress.known && progress.percent !== null) {
      var percent = Math.max(0, Math.min(100, Number(progress.percent) || 0));
      return '<div class="gba2-progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="' +
        percent + '" aria-label="' + esc(A.T("activity-progress-confirmed", "Confirmed progress")) +
        '"><span style="width:' + percent + '%"></span></div>' + label;
    }
    return '<div class="gba2-progress gba2-indeterminate" role="progressbar" aria-label="' +
      esc(A.T("activity-progress-unknown", "Progress not reported yet")) + '"><span></span></div>' + label;
  };

  A.actionsHtml = function (item) {
    var html = "";
    if (item.cancelRequested) {
      html += '<button type="button" class="gba2-act" disabled>' +
        esc(A.T("activity-cancel-requested", "Cancellation requested")) + "</button>";
    }
    item.actions.forEach(function (entry) {
      if (entry.id === "open") {
        html += '<button type="button" class="gba2-act" data-open="' + esc(item.key) + '">' +
          esc(A.T("activity-open", "Open")) + "</button>";
        return;
      }
      if (entry.id === "cancel" && item.cancelRequested) return;
      var label = entry.id === "retry" ? A.T("action-retry", "Retry")
        : entry.id === "resume" ? A.T("activity-resume", "Continue")
          : A.T("activity-cancel", "Cancel");
      html += '<button type="button" class="gba2-act" data-act="' + esc(entry.id) +
        '" data-key="' + esc(item.key) + '">' + esc(label) + "</button>";
    });
    return html;
  };

  A.rowHtml = function (item) {
    return '<article class="gba2-row" data-key="' + esc(item.key) + '">' +
      '<div class="gba2-head"><span class="gba2-app">' + esc(A.sourceLabel(item.source)) + "</span>" +
      '<span class="gba2-stage gba2-status-' + esc(item.status) + '">' + esc(item.stage) + "</span></div>" +
      '<div class="gba2-title">' + esc(item.title) + "</div>" +
      A.progressHtml(item) +
      '<div class="gba2-meta"><span>' + esc(A.closeNote(item)) + "</span>" +
      (item.updatedAt ? '<time datetime="' + esc(item.updatedAt) + '">' + esc(A.timeText(item.updatedAt)) + "</time>" : "") +
      "</div>" +
      '<div class="gba2-actions">' + A.actionsHtml(item) + "</div>" +
      "</article>";
  };

  A.ensurePanel = function () {
    if (typeof document === "undefined" || !document.body) return null;
    var panel = document.getElementById(A.PANEL_ID);
    if (panel) return panel;
    panel = document.createElement("section");
    panel.id = A.PANEL_ID;
    panel.className = "gba2-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-modal", "false");
    panel.setAttribute("aria-label", A.T("activity-title", "Activity"));
    panel.innerHTML =
      '<header class="gba2-header"><h2 class="gba2-title">' + esc(A.T("activity-title", "Activity")) + "</h2>" +
      '<label class="gba2-filter"><span class="sr-only">' + esc(A.T("activity-filter", "Source")) + "</span>" +
      '<select class="gba2-filter-select" aria-label="' + esc(A.T("activity-filter", "Source")) + '">' +
      '<option value="all">' + esc(A.T("activity-filter-all", "All sources")) + "</option>" +
      A.ADAPTERS.map(function (adapter) {
        return '<option value="' + esc(adapter.id) + '">' + esc(A.T(adapter.labelKey, adapter.label)) + "</option>";
      }).join("") + "</select></label>" +
      '<button type="button" class="gba2-close" aria-label="' + esc(A.T("action-close", "Close")) + '">×</button></header>' +
      '<div class="gba2-summary" role="status" aria-live="polite" aria-atomic="true"></div>' +
      '<div class="gba2-list"></div>';
    document.body.appendChild(panel);
    panel.querySelector(".gba2-close").addEventListener("click", A.close);
    panel.querySelector(".gba2-filter-select").addEventListener("change", function (event) {
      A.state.filter = event.target.value || "all";
      try { sessionStorage.setItem(A.FILTER_KEY, A.state.filter); } catch (e) { /* private mode */ }
      A.render();
    });
    panel.querySelector(".gba2-list").addEventListener("click", A.onListClick);
    panel.addEventListener("keydown", A.onKeyDown);
    return panel;
  };

  A.findJob = function (key) {
    return A.state.jobs.filter(function (item) { return item.key === key; })[0] || null;
  };

  A.onListClick = function (event) {
    var openBtn = event.target.closest ? event.target.closest("[data-open]") : null;
    if (openBtn) {
      var opened = A.findJob(openBtn.getAttribute("data-open"));
      if (opened) A.openJob(opened);
      return;
    }
    var button = event.target.closest ? event.target.closest("[data-act]") : null;
    if (!button) return;
    var item = A.findJob(button.getAttribute("data-key"));
    var entry = item && item.actions.filter(function (candidate) {
      return candidate.id === button.getAttribute("data-act");
    })[0];
    if (!entry) return;
    button.disabled = true;
    A.runAction(item, entry).catch(function () { button.disabled = false; });
  };

  A.onKeyDown = function (event) {
    if (event.key === "Escape") { A.close(); return; }
    if (event.key !== "Tab") return;
    var panel = document.getElementById(A.PANEL_ID);
    if (!panel) return;
    var focusable = panel.querySelectorAll("button:not([disabled]),select,[tabindex]:not([tabindex='-1'])");
    if (!focusable.length) return;
    var first = focusable[0];
    var last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
    else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
  };

  A.render = function () {
    var panel = A.ensurePanel();
    if (!panel) return;
    var select = panel.querySelector(".gba2-filter-select");
    if (select && select.value !== A.state.filter) select.value = A.state.filter;
    var shown = A.filterJobs(A.state.jobs, A.state.filter);
    var active = shown.filter(A.activeJob).length;
    var summary = active
      ? A.T("activity-summary-active", "{count} in progress", { count: active })
      : A.T("activity-summary-idle", "No work in progress");
    var summaryEl = panel.querySelector(".gba2-summary");
    if (summaryEl.textContent !== summary) summaryEl.textContent = summary;
    var list = panel.querySelector(".gba2-list");
    if (!shown.length) {
      list.innerHTML = '<div class="gba2-empty">' + esc(A.T("activity-empty", "No background work yet")) + "</div>";
      return;
    }
    list.innerHTML = shown.map(A.rowHtml).join("");
  };

  A.updateBadge = function () {
    var badge = document.getElementById("trayActivityBadge");
    if (!badge) return;
    var active = A.state.jobs.filter(A.activeJob).length;
    if (active > 0) {
      badge.textContent = active > 9 ? "9+" : String(active);
      badge.style.display = "inline-flex";
    } else {
      badge.style.display = "none";
    }
  };
})(window);
