"use strict";
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var t = A.t;

  var LIVE = { in_review: true, awaiting_signature: true };

  function quorum(step) {
    var approvers = Array.isArray(step.approvers) ? step.approvers.length : 0;
    var need = Number(step.quorum) || 0;
    var total = Math.max(approvers, 1);
    if (step.mode === "parallel") {
      return need === 0 ? total : Math.min(need, total);
    }
    return 1;
  }

  function stepState(record, index) {
    var step = record.route[index];
    var done = index < record.current_step ||
      ["approved", "signed", "published"].indexOf(record.status) >= 0;
    var current = index === record.current_step && LIVE[record.status] === true;
    var decisions = (record.decisions || []).filter(function (decision) {
      return decision.step_id === step.id;
    });
    return {
      step: step,
      done: done && !current,
      current: current,
      decisions: decisions,
      need: quorum(step)
    };
  }

  function approvers(step) {
    var names = Array.isArray(step.approvers) ? step.approvers.slice() : [];
    (Array.isArray(step.groups) ? step.groups : []).forEach(function (group) {
      if (names.indexOf(group) < 0) names.push(group);
    });
    return names;
  }

  function render(record) {
    var host = document.getElementById("apprRoute");
    if (!host) return;
    if (!record) {
      host.innerHTML = '<p class="gb-appr-empty">' + A.esc(t("approvals-no-selection")) + "</p>";
      return;
    }
    var route = Array.isArray(record.route) ? record.route : [];
    if (!route.length) {
      host.innerHTML = '<p class="gb-appr-empty">' +
        A.esc(t("approvals-route-empty", "This approval has no route yet.")) + "</p>";
      return;
    }
    host.innerHTML = '<ol class="gb-appr-route">' + route.map(function (step, index) {
      var state = stepState(record, index);
      var names = approvers(step).map(A.esc).join(", ");
      var chip = "";
      if (state.current) {
        chip = '<span class="gb-appr-route-chip current">' +
          A.esc(t("approvals-label-step")) + "</span>";
      } else if (state.done) {
        chip = '<span class="gb-appr-route-chip done">' +
          A.esc(A.statusLabel("approved")) + "</span>";
      }
      return '<li class="gb-appr-route-step' + (state.current ? " current" : "") +
        (state.done ? " done" : "") + '"' +
        (state.current ? ' aria-current="step"' : "") + ">" +
        '<span class="gb-appr-route-index">' + (index + 1) + "</span>" +
        '<div class="gb-appr-route-body">' +
        '<div class="gb-appr-route-title"><strong>' +
        A.esc(step.title || step.id || "—") + "</strong>" + chip + "</div>" +
        (names ? '<div class="gb-appr-route-names">' + names + "</div>" : "") +
        '<div class="gb-appr-route-count">' + state.decisions.length + " / " +
        state.need + "</div></div></li>";
    }).join("") + "</ol>";
  }

  // Impact previews and visible keyboard equivalents. The same labels the
  // buttons already carry are used, so the action and its consequence never
  // disagree.
  var IMPACT_ACTIONS = {
    approve: "approvals-action-approve",
    changes: "approvals-action-request-changes",
    reject: "approvals-action-reject",
    sign: "approvals-action-sign",
    publish: "approvals-action-publish"
  };
  var SHORTCUTS = {
    approve: "Alt+A",
    changes: "Alt+R",
    reject: "Alt+Shift+R",
    sign: "Alt+S",
    publish: "Alt+P"
  };

  var lastAction = null;
  document.addEventListener("focusin", function (event) {
    var button = event.target && event.target.closest
      ? event.target.closest("#apprActions [data-action]") : null;
    if (button) lastAction = button.getAttribute("data-action");
  });

  function restoreFocus() {
    if (!lastAction) return;
    var current = document.activeElement;
    if (current && current.closest && current.closest("#apprActions")) return;
    var button = document.querySelector('#apprActions [data-action="' + lastAction + '"]');
    if (button && !button.disabled) button.focus({ preventScroll: true });
  }

  var ICONS = {
    approve: "M20 6 9 17l-5-5",
    changes: "M9 14 4 9l5-5 M4 9h11a5 5 0 0 1 0 10h-3",
    reject: "M6 6l12 12 M18 6 6 18",
    sign: "M12 20h9 M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z",
    publish: "M12 16V4 M7 9l5-5 5 5 M4 20h16"
  };

  function addIcon(button, action) {
    if (!ICONS[action] || button.querySelector(".gb-appr-icon")) return;
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("class", "gb-appr-icon");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("focusable", "false");
    var path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", ICONS[action]);
    path.setAttribute("fill", "none");
    path.setAttribute("stroke", "currentColor");
    path.setAttribute("stroke-width", "2");
    path.setAttribute("stroke-linecap", "round");
    path.setAttribute("stroke-linejoin", "round");
    svg.appendChild(path);
    button.insertBefore(svg, button.firstChild);
  }

  function decorateActions() {
    var impact = t("approvals-impact");
    document.querySelectorAll("#apprActions [data-action]").forEach(function (button) {
      var action = button.getAttribute("data-action");
      var label = IMPACT_ACTIONS[action];
      if (label) button.title = t(label) + " — " + impact;
      if (SHORTCUTS[action]) button.setAttribute("aria-keyshortcuts", SHORTCUTS[action]);
      addIcon(button, action);
    });
    var delegate = document.getElementById("apprDelegateSubmit");
    if (delegate) delegate.title = impact;
    var delegateTo = document.getElementById("apprDelegateTo");
    if (delegateTo) delegateTo.setAttribute("aria-keyshortcuts", "Alt+D");
    restoreFocus();
  }

  function isTyping(target) {
    return target && /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName || "");
  }

  function onKeydown(event) {
    if (isTyping(event.target)) return;
    if (!event.altKey || event.ctrlKey || event.metaKey) return;
    var key = String(event.key || "").toLowerCase();
    var action = null;
    if (key === "a") action = "approve";
    if (key === "r" && !event.shiftKey) action = "changes";
    if (key === "r" && event.shiftKey) action = "reject";
    if (key === "s") action = "sign";
    if (key === "p") action = "publish";
    if (key === "d") {
      var delegate = document.getElementById("apprDelegateTo");
      if (delegate) { event.preventDefault(); delegate.focus(); }
      return;
    }
    if (!action) return;
    var button = document.querySelector('#apprActions [data-action="' + action + '"]');
    if (button && !button.disabled) {
      event.preventDefault();
      button.click();
    }
  }

  window.addEventListener("gb:approvals:selected", function (event) {
    render(event.detail);
    decorateActions();
  });
  document.addEventListener("keydown", onKeydown);

  A.route = { render: render, decorateActions: decorateActions };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { render(A.state.record); });
  } else {
    render(A.state.record);
  }
})();
