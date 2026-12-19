"use strict";

// #3515 — SLA queue triage: filter locally, open a case in the focused pane,
// and keep the queue in sync after a status change or reply.
(function (window) {
  var currentScope = "all";

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function queueBody() {
    return document.getElementById("sla-queue-body");
  }

  function applyFilter(scope) {
    currentScope = scope || "all";
    var body = queueBody();
    if (!body) return;
    body.querySelectorAll("[data-scope]").forEach(function (button) {
      button.setAttribute("aria-pressed", String(button.dataset.scope === currentScope));
    });
    var root = body.querySelector ? body.querySelector(".sla-queue") : null;
    if (!root && body.classList && body.classList.contains && body.classList.contains("sla-queue")) {
      root = body;
    }
    if (root) root.setAttribute("data-active-scope", currentScope);
    var selectedId = typeof window.getSelectedTicketId === "function"
      ? window.getSelectedTicketId()
      : "";
    var hasVisible = false;
    body.querySelectorAll(".sla-queue-item").forEach(function (item) {
      item.hidden = currentScope !== "all" && item.dataset.state !== currentScope;
      if (selectedId && item.dataset.id === selectedId) {
        item.classList.add("selected");
        item.setAttribute("aria-current", "true");
      }
      if (!item.hidden) hasVisible = true;
    });
    var empty = body.querySelector(".sla-queue-empty");
    if (empty) empty.hidden = hasVisible;
  }

  function formatDeadlines(body) {
    if (!body || typeof window.gbFormatDateTime !== "function") return;
    body.querySelectorAll(".sla-queue-meta time[datetime]").forEach(function (deadline) {
      var label = window.gbFormatDateTime(deadline.dateTime, {
        year: "numeric", month: "short", day: "numeric",
        hour: "2-digit", minute: "2-digit", second: "2-digit", timeZoneName: "short"
      });
      if (label) deadline.textContent = label;
    });
  }

  function scopeFor(event) {
    var button = event.target.closest ? event.target.closest("#sla-queue-body [data-scope]") : null;
    return button ? button.dataset.scope : null;
  }

  window.refreshSlaQueue = function () {
    var body = queueBody();
    if (!body || !window.htmx) return;
    var url = "/api/ui/tickets/sla/queue";
    if (currentScope && currentScope !== "all") {
      url += "?scope=" + encodeURIComponent(currentScope);
    }
    window.htmx.ajax("GET", url, {
      target: "#sla-queue-body",
      swap: "innerHTML"
    });
  };

  document.addEventListener("click", function (event) {
    var scope = scopeFor(event);
    if (scope) {
      event.preventDefault();
      applyFilter(scope);
      return;
    }

    var refresh = event.target.closest ? event.target.closest("#slaQueueRefresh") : null;
    if (refresh) {
      event.preventDefault();
      window.refreshSlaQueue();
      return;
    }

    var opener = event.target.closest ? event.target.closest(".sla-queue-open") : null;
    if (!opener || !opener.dataset.ticketId) return;
    event.preventDefault();
    if (typeof window.selectTicket === "function") {
      window.selectTicket(opener.dataset.ticketId);
    }
    var pane = document.getElementById("ticket-detail");
    if (pane && pane.scrollIntoView) pane.scrollIntoView({ block: "start", behavior: "smooth" });
  });

  document.body.addEventListener("htmx:afterSwap", function (event) {
    var target = event && event.detail && event.detail.target;
    if (!target || target.id !== "sla-queue-body") return;
    applyFilter(currentScope);
    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
    formatDeadlines(target);
  });

  window.addEventListener("localeChanged", function () {
    formatDeadlines(queueBody());
  });

  window.GBTicketsQueue = {
    filter: applyFilter,
    refresh: window.refreshSlaQueue,
    label: function () { return t("tickets-sla-queue", "SLA queue"); }
  };
})(window);
