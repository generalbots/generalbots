"use strict";

/* #4743 — report-list rendering split out so fraud.js stays under 450 lines. */
(function (window) {
  function render(data, ctx) {
    var container = ctx.root.querySelector("#reportsContainer");
    if (!container) return;
    var t = ctx.t;
    function escapeHtml(value) {
      return typeof window.escapeHtml === "function" ? window.escapeHtml(value)
        : String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
          .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }
    var generateButton = ctx.root.querySelector("#btnGerarRelatorio");
    if (generateButton) {
      generateButton.disabled = !ctx.reportsAvailable || !!ctx.errors.reports;
      generateButton.setAttribute("aria-disabled", String(generateButton.disabled));
      generateButton.title = ctx.reportsAvailable
        ? ""
        : t("fraud-reports-unavailable", "Report generation is unavailable in this build");
    }
    if (!data.length && ctx.tableFailure(container, "reports", ctx.loadReports, "table")) return;
    if (!ctx.reportsAvailable) {
      if (ctx.states) {
        ctx.states.empty(container, {
          titleKey: "fraud-reports-unavailable",
          titleFallback: "Report generation is unavailable in this build"
        });
      } else {
        container.innerHTML = '<div class="empty-state" role="status"><span>' +
          escapeHtml(t("fraud-reports-unavailable", "Report generation is unavailable in this build")) +
          "</span></div>";
      }
      return;
    }
    if (!data.length) {
      ctx.emptyTable(container, "fraud-empty-reports", ctx.emptyFallback || "No reports generated");
      return;
    }
    var staleBanner = ctx.errors.reports
      ? '<div class="empty-state" role="status"><span>' +
        escapeHtml(t("fraud-error-refresh-reports", "Reports could not be refreshed; showing the last loaded report list")) +
        "</span></div>"
      : "";
    container.innerHTML = staleBanner + ctx.tables.tableHtml(
      [t("fraud-col-period", "Period"), t("fraud-col-transactions", "Transactions"), t("fraud-col-blocked", "Blocked"),
        t("fraud-col-review", "Review"), t("fraud-col-false-positive", "False Positive"), t("fraud-col-actions", "Actions")],
      data.map(function (report) {
        return "<tr>"
          + "<td>" + escapeHtml(String(report.period ?? report.periodo)) + "</td>"
          + "<td>" + escapeHtml(String(report.total_transactions ?? report.total)) + "</td>"
          + "<td>" + escapeHtml(String(report.blocked ?? report.bloqueadas ?? "—")) + "</td>"
          + "<td>" + escapeHtml(String(report.review ?? report.revisao ?? "—")) + "</td>"
          + "<td>" + escapeHtml(String(report.false_positive_rate ?? report.falso_positivo ?? "—")) + "</td>"
          + '<td><button class="btn btn-secondary btn-sm" data-download-report="' + escapeHtml(String(report.id)) + '">'
          + escapeHtml(t("action-download", "Download")) + "</button></td></tr>";
      })
    );
    container.querySelectorAll("[data-download-report]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        if (ctx.reportActions && typeof ctx.reportActions.downloadReport === "function") {
          ctx.reportActions.downloadReport(btn.dataset.downloadReport, btn);
        }
      });
    });
  }

  window.GBFraudReports = { render: render };
})(window);
