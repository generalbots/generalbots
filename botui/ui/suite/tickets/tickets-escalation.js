"use strict";

// #4112 — SLA escalation preview drawer. The server renders the policy facts
// (`escalation_preview.rs`); this module owns the visible episode: a request,
// an acceptance, a timeout and a supersede are all shown before anything is
// transferred. Queue filters, focus and unsent reply text are left untouched.
(function (window) {
  if (window.GBTicketsEscalation) return;
  var model = window.GBTicketsEscalationModel;
  if (!model) return;

  var clock = null;
  var mounted = false;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function nowMs() {
    var value = typeof clock === "function" ? clock() : Date.now();
    var number = Number(value);
    return isFinite(number) ? number : 0;
  }

  function iso(value) {
    return value === null || value === undefined ? "" : new Date(value).toISOString();
  }

  function fmt(value) {
    if (value === null || value === undefined) return "";
    if (typeof window.gbFormatDateTime === "function") {
      var label = window.gbFormatDateTime(new Date(value), {
        year: "numeric", month: "short", day: "numeric",
        hour: "2-digit", minute: "2-digit", second: "2-digit", timeZoneName: "short"
      });
      if (label) return label;
    }
    return new Date(value).toISOString();
  }

  function triggerKey(trigger) {
    return trigger === "resolution_at_risk"
      ? "tickets-escalation-trigger-resolution"
      : "tickets-escalation-trigger-first-response";
  }

  function triggerFallback(trigger) {
    return trigger === "resolution_at_risk" ? "Resolution at risk" : "First response at risk";
  }

  function obligationKey(obligation) {
    return obligation === "resolution"
      ? "tickets-escalation-obligation-resolution"
      : "tickets-escalation-obligation-first-response";
  }

  function obligationFallback(obligation) {
    return obligation === "resolution" ? "Resolution" : "First response";
  }

  function eventKey(event) {
    return "tickets-escalation-event-" + String(event || "requested");
  }

  function eventFallback(event) {
    var names = {
      requested: "Escalation requested",
      accepted: "Escalation accepted",
      expired: "Acknowledgment expired",
      superseded: "Escalation superseded",
      resolved: "Obligation resolved",
      reopened: "Case reopened"
    };
    return names[event] || "Escalation updated";
  }

  function preview(episode, at) {
    var view = model.preview(episode, at);
    view.message = t(view.messageKey, model.messageFallback(episode, view.overdue));
    return view;
  }

  function ownerText(owner) {
    return owner ? esc(owner) : esc(t("tickets-escalation-unassigned", "Unassigned"));
  }

  function timeHtml(value) {
    if (value === null || value === undefined) {
      return "<span>" + esc(t("tickets-context-none", "Not set")) + "</span>";
    }
    return '<time datetime="' + esc(iso(value)) + '">' + esc(fmt(value)) + "</time>";
  }

  function fact(labelKey, label, valueKey, valueText) {
    var labelHtml = '<dt data-i18n="' + esc(labelKey) + '">' + esc(label) + "</dt>";
    var valueHtml = valueKey
      ? '<dd data-i18n="' + esc(valueKey) + '">' + esc(valueText) + "</dd>"
      : '<dd data-escalation-value="' + esc(labelKey) + '">' + valueText + "</dd>";
    return '<div class="ticket-escalation-fact">' + labelHtml + valueHtml + "</div>";
  }

  function actionButton(action, labelKey, label, disabled) {
    return '<button type="button" class="btn btn-secondary" data-escalation-action="' +
      esc(action) + '" data-i18n="' + esc(labelKey) + '"' +
      (disabled ? " disabled" : "") + ">" + esc(label) + "</button>";
  }

  function render(host, episode, at) {
    if (!host) return null;
    var view = preview(episode, at);
    host.hidden = false;
    host.setAttribute("data-escalation-state", view.state);
    var facts = [
      fact("tickets-escalation-trigger", "Policy trigger", triggerKey(episode.trigger),
        triggerFallback(episode.trigger)),
      fact("tickets-escalation-obligation", "Active obligation", obligationKey(episode.obligation),
        obligationFallback(episode.obligation)),
      fact("tickets-escalation-owner", "Responsible until acceptance", null,
        ownerText(view.ownerUntilAcceptance)),
      fact("tickets-escalation-next-owner", "Next owner", null, ownerText(view.nextOwner)),
      fact("tickets-escalation-next-team", "Next eligible team", null, esc(view.nextTeam)),
      fact("tickets-escalation-ack-deadline", "Acknowledgment deadline", null,
        timeHtml(view.ackDueAt)),
      fact("tickets-escalation-customer-deadline", "Customer deadline (unchanged)", null,
        timeHtml(view.customerDeadline)),
      fact("tickets-escalation-fallback", "Fallback", null, esc(view.fallbackTeam))
    ].join("");
    var timeline = view.history.map(function (item) {
      return '<li class="ticket-escalation-event" data-event="' + esc(item.event) + '">' +
        '<span class="ticket-escalation-event-label">' +
        esc(t(eventKey(item.event), eventFallback(item.event))) + "</span> " +
        timeHtml(item.at) +
        (item.detail ? ' <span class="ticket-escalation-event-detail">' +
          esc(item.detail) + "</span>" : "") + "</li>";
    }).join("");
    var actions = actionButton("request", "tickets-escalation-request", "Request escalation",
      view.pending || view.accepted) +
      actionButton("acknowledge", "tickets-escalation-acknowledge", "Acknowledge", !view.pending) +
      actionButton("refresh", "tickets-escalation-refresh", "Check deadline", false) +
      actionButton("close", "tickets-escalation-close", "Close preview", false);

    host.innerHTML =
      '<section class="ticket-escalation" id="ticket-escalation" role="group" ' +
      'aria-label="' + esc(t("tickets-escalation-label", "Escalation preview")) + '" ' +
      'data-i18n-aria-label="tickets-escalation-label" ' +
      'data-escalation-case="' + esc(episode.caseId) + '" ' +
      'data-escalation-obligation="' + esc(episode.obligation) + '" ' +
      'data-escalation-policy-revision="' + esc(episode.policyRevision) + '" ' +
      'data-escalation-trigger="' + esc(episode.trigger) + '" ' +
      'data-escalation-owner="' + esc(episode.owner) + '" ' +
      'data-escalation-next-team="' + esc(episode.nextTeam) + '" ' +
      'data-escalation-fallback-team="' + esc(episode.fallbackTeam) + '" ' +
      'data-escalation-ack-minutes="' + esc(episode.ackMinutes) + '" ' +
      'data-escalation-ack-due-at="' + esc(iso(episode.ackDueAt)) + '" ' +
      'data-escalation-customer-deadline="' + esc(iso(episode.customerDeadline)) + '" ' +
      'data-escalation-coverage="unavailable" data-escalation-state="' + esc(view.state) + '">' +
      '<header class="ticket-escalation-head">' +
      '<h3 data-i18n="tickets-escalation-title">' +
      esc(t("tickets-escalation-title", "Escalation preview")) + "</h3>" +
      '<button type="button" class="btn btn-sm ticket-escalation-close" ' +
      'data-escalation-action="close" data-i18n="tickets-escalation-close">' +
      esc(t("tickets-escalation-close", "Close preview")) + "</button></header>" +
      '<p class="ticket-escalation-state" data-state="' + esc(view.state) +
      '" role="status" aria-live="polite">' + esc(view.message) + "</p>" +
      '<dl class="ticket-escalation-facts">' + facts + "</dl>" +
      '<p class="ticket-escalation-coverage" data-coverage="unavailable">' +
      '<strong data-i18n="tickets-escalation-coverage">' +
      esc(t("tickets-escalation-coverage", "Coverage")) + "</strong> " +
      '<span data-i18n="tickets-escalation-coverage-unavailable">' +
      esc(t("tickets-escalation-coverage-unavailable",
        "No second-line coverage is available in this window.")) + "</span></p>" +
      '<p class="ticket-escalation-fallback-note" ' +
      'data-i18n="tickets-escalation-fallback-note">' +
      esc(t("tickets-escalation-fallback-note",
        "If nobody accepts in time, the fallback team receives the case.")) + "</p>" +
      '<div class="ticket-escalation-actions">' + actions + "</div>" +
      '<ol class="ticket-escalation-timeline" aria-label="' +
      esc(t("tickets-escalation-timeline", "Case timeline")) + '">' + timeline + "</ol>" +
      '<p class="ticket-escalation-status" role="status" aria-live="polite"></p>' +
      "</section>";
    var section = host.querySelector(".ticket-escalation");
    if (section) {
      section.setAttribute("data-escalation-case", episode.caseId);
      section.setAttribute("data-escalation-owner", episode.owner);
      section.setAttribute("data-escalation-state", view.state);
    }
    return view;
  }

  function readPlan(node) {
    var data = (node && node.dataset) || {};
    return {
      caseId: data.escalationCase || "",
      obligation: data.escalationObligation || "first_response",
      policyRevision: data.escalationPolicyRevision || "default",
      trigger: data.escalationTrigger || "first_response_at_risk",
      owner: data.escalationOwner || "",
      nextTeam: data.escalationNextTeam || "tier-1",
      fallbackTeam: data.escalationFallbackTeam || "tier-2",
      ackMinutes: Number(data.escalationAckMinutes || model.ACK_FALLBACK_MINUTES),
      ackDueAt: model.toMs(data.escalationAckDueAt),
      customerDeadline: model.toMs(data.escalationCustomerDeadline)
    };
  }

  function sectionOf(host) {
    if (!host) return null;
    if (host.matches && host.matches(".ticket-escalation")) return host;
    return host.querySelector ? host.querySelector(".ticket-escalation") : null;
  }

  function enhance(host, at) {
    var section = sectionOf(host);
    if (!section) return null;
    var plan = readPlan(section);
    if (!plan.caseId) return null;
    var when = model.toMs(at);
    if (when === null) when = nowMs();
    var key = model.episodeKey(plan.caseId, plan.obligation, plan.policyRevision);
    var episode = api.episodes[key] || model.createEpisode(plan);
    episode = model.transition(episode, "refresh", when);
    api.episodes[key] = episode;
    render(host, episode, when);
    return episode;
  }

  function currentActor() {
    var user = window.gbCurrentUser || {};
    return {
      owner: String(user.email || user.name || ""),
      team: String(user.team || "")
    };
  }

  function ensureHost() {
    var host = document.getElementById("ticket-escalation-host");
    if (host) return host;
    host = document.createElement("aside");
    host.id = "ticket-escalation-host";
    host.className = "ticket-escalation-host";
    host.setAttribute("role", "dialog");
    host.setAttribute("aria-live", "polite");
    host.setAttribute("aria-label", t("tickets-escalation-label", "Escalation preview"));
    host.hidden = true;
    var app = document.querySelector('[data-gb-app="tickets"]') || document.body;
    app.appendChild(host);
    return host;
  }

  function currentCaseId() {
    var form = document.querySelector("#ticket-detail .comment-form");
    if (form && form.dataset && form.dataset.ticketId) return form.dataset.ticketId;
    var selected = document.querySelector(".ticket-card.selected") ||
      document.querySelector('.ticket-card[aria-current="true"]') ||
      document.querySelector(".sla-queue-item.selected");
    return selected && selected.dataset ? selected.dataset.id || "" : "";
  }

  function openPreview(caseId) {
    var id = caseId || currentCaseId();
    if (!id) return null;
    var host = ensureHost();
    var url = "/api/ui/tickets/" + encodeURIComponent(id) + "/escalation";
    if (window.htmx) {
      window.htmx.ajax("GET", url, { target: host, swap: "innerHTML" });
      return host;
    }
    if (typeof window.fetch === "function") {
      window.fetch(url, { credentials: "same-origin" })
        .then(function (response) {
          if (!response.ok) throw new Error("HTTP " + response.status);
          return response.text();
        })
        .then(function (html) {
          host.innerHTML = html;
          enhance(host, nowMs());
        })
        .catch(function (error) {
          if (window.gbLogError) window.gbLogError(error, "openEscalationPreview");
          else console.error("openEscalationPreview", error);
        });
    }
    return host;
  }

  function close(host) {
    var panel = host || document.getElementById("ticket-escalation-host");
    if (!panel) return;
    panel.hidden = true;
    panel.innerHTML = "";
    var opener = document.querySelector("[data-escalation-open]");
    if (opener && typeof opener.focus === "function") opener.focus();
  }

  function applyAction(host, action, at) {
    var section = sectionOf(host);
    if (!section) return null;
    var plan = readPlan(section);
    var key = model.episodeKey(plan.caseId, plan.obligation, plan.policyRevision);
    var episode = api.episodes[key] || model.createEpisode(plan);
    var event = action === "respond-public"
      ? { type: "respond", internal: false }
      : action;
    episode = model.transition(episode, event, at, currentActor());
    api.episodes[key] = episode;
    if (action === "close") {
      close(host);
      return episode;
    }
    render(host, episode, at);
    var control = host.querySelector('[data-escalation-action="' + action + '"]');
    if (!control || control.disabled) {
      control = host.querySelector('[data-escalation-action="refresh"]');
    }
    if (control && typeof control.focus === "function") control.focus();
    return episode;
  }

  function injectLauncher() {
    var detail = document.querySelector("#ticket-detail .ticket-detail");
    if (!detail || !detail.querySelector) return;
    if (detail.querySelector("[data-escalation-open]")) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn btn-sm ticket-escalation-open";
    button.setAttribute("data-escalation-open", "");
    button.setAttribute("data-i18n", "tickets-escalation-open");
    button.textContent = t("tickets-escalation-open", "Preview escalation");
    var strip = detail.querySelector(".ticket-pane-context");
    if (strip && typeof strip.appendChild === "function") strip.appendChild(button);
    else detail.insertBefore(button, detail.firstChild);
  }

  function onClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var action = target.closest("[data-escalation-action]");
    if (action) {
      var host = action.closest(".ticket-escalation-host") ||
        document.getElementById("ticket-escalation-host");
      if (!host) return;
      event.preventDefault();
      applyAction(host, action.getAttribute("data-escalation-action"), nowMs());
      return;
    }
    var opener = target.closest("[data-escalation-open]");
    if (!opener) return;
    event.preventDefault();
    openPreview();
  }

  function onSwap(event) {
    var target = event && event.detail && event.detail.target;
    if (!target) return;
    if (target.id === "ticket-detail") {
      injectLauncher();
      return;
    }
    if (target.id === "ticket-escalation-host" || sectionOf(target)) {
      enhance(target, nowMs());
    }
  }

  function onAfterRequest(event) {
    var detail = event && event.detail;
    var elt = detail && detail.elt;
    if (!elt || !elt.getAttribute) return;
    var match = /^\/api\/tickets\/([^/?#]+)\/(resolve|close|reopen)$/.exec(
      String(elt.getAttribute("hx-put") || ""));
    if (!match) return;
    var ok = detail.successful === true ||
      (detail.xhr && detail.xhr.status >= 200 && detail.xhr.status < 400);
    if (!ok) return;
    var host = document.getElementById("ticket-escalation-host");
    var section = sectionOf(host);
    if (!section) return;
    var plan = readPlan(section);
    if (plan.caseId !== match[1]) return;
    var key = model.episodeKey(plan.caseId, plan.obligation, plan.policyRevision);
    var episode = api.episodes[key];
    if (!episode) return;
    var action = match[2] === "reopen" ? "reopen" : "resolve";
    api.episodes[key] = model.transition(episode, action, nowMs(), currentActor());
    render(host, api.episodes[key], nowMs());
  }

  function onPreviewEvent(event) {
    var detail = (event && event.detail) || {};
    var host = ensureHost();
    var episode = detail.episode || model.createEpisode(detail.ticket || {});
    api.episodes[model.episodeKey(episode.caseId, episode.obligation,
      episode.policyRevision)] = episode;
    render(host, episode, nowMs());
  }

  function mount() {
    if (mounted) return;
    mounted = true;
    document.addEventListener("click", onClick);
    document.body.addEventListener("htmx:afterSwap", onSwap);
    document.body.addEventListener("htmx:afterRequest", onAfterRequest);
    window.addEventListener("escalation:preview", onPreviewEvent);
    injectLauncher();
  }

  var api = {
    episodes: Object.create(null),
    mount: mount,
    open: openPreview,
    close: close,
    enhance: enhance,
    render: render,
    readPlan: readPlan,
    preview: preview,
    createEpisode: model.createEpisode,
    transition: model.transition,
    episodeKey: model.episodeKey,
    setClock: function (fn) { clock = typeof fn === "function" ? fn : null; },
    now: nowMs,
    reset: function () { api.episodes = Object.create(null); }
  };
  window.GBTicketsEscalation = api;

  mount();
})(window);
