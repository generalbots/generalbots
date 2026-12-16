"use strict";

// #3522 — review queue and restricted decision pane for flagged transactions.
//
// The pane explains which documented rule triggered the review, its version
// and time, and keeps the decision reason and consequences visible before an
// authorized reviewer confirms. Decisions are journaled with a revision so a
// second reviewer gets a conflict instead of overwriting the first decision.
(function (window) {
  if (window.GBFraudReview) return;

  var JOURNAL_KEY = "gb-fraud-review-v1";
  var CONSEQUENCES = {
    approve: "Releases the transaction; it leaves the review queue.",
    block: "Blocks the transaction and keeps it in the queue for audit.",
    dismiss: "Closes the review as a false positive and records the reason."
  };
  var states = window.GBFraudStates || null;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function readJournal() {
    try {
      var raw = localStorage.getItem(JOURNAL_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (error) {
      return {};
    }
  }

  function writeJournal(journal) {
    try { localStorage.setItem(JOURNAL_KEY, JSON.stringify(journal)); }
    catch (error) { /* blocked storage keeps the pane honest: no fake save */ }
  }

  function isReadOnly() {
    if (window.__GB_READ_ONLY__ === true) return true;
    var user = window.gbCurrentUser || {};
    var role = String(user.role || user.user_role || "").toLowerCase();
    return role === "viewer" || role === "read_only" || role === "readonly" || role === "guest";
  }

  function eventVersion(event) {
    var rules = Array.isArray(event.triggered_rules) ? event.triggered_rules : [];
    return [event.created_at || "", event.risk_score == null ? "" : event.risk_score,
      event.action_taken || "", String(rules.length)].join("|");
  }

  function riskLabel(event) {
    if (event.risk_score == null || event.risk_score === "") {
      return t("fraud-evidence-unavailable", "Unavailable");
    }
    return String(event.risk_score);
  }

  function ageLabel(dateStr) {
    if (!dateStr) return t("fraud-evidence-unavailable", "Unavailable");
    var date = new Date(dateStr);
    if (isNaN(date.getTime())) return String(dateStr);
    var minutes = Math.max(0, Math.floor((Date.now() - date.getTime()) / 60000));
    if (minutes < 60) return t("fraud-age-minutes", "{count} min", { count: String(minutes) });
    var hours = Math.floor(minutes / 60);
    if (hours < 24) return t("fraud-age-hours", "{count} h", { count: String(hours) });
    return t("fraud-age-days", "{count} d", { count: String(Math.floor(hours / 24)) });
  }

  function triggerText(event) {
    var rules = Array.isArray(event.triggered_rules) ? event.triggered_rules : [];
    if (!rules.length) return "";
    return rules.map(function (rule) {
      if (rule == null) return "";
      if (typeof rule === "string") return rule;
      var name = rule.name || rule.rule_name || rule.id || rule.rule_id || "";
      var version = rule.version || rule.rule_version || "";
      return version ? name + " v" + version : String(name);
    }).filter(Boolean).join(", ");
  }

  function mount(host) {
    var queueEl = document.getElementById("fraudQueue");
    var detailEl = document.getElementById("fraudDetail");
    var countEl = document.getElementById("fraudQueueCount");
    if (!host || !queueEl || !detailEl) return null;

    var events = [];
    var selectedId = null;
    var baseRevision = 0;
    var loadError = "";
    var retryAction = null;

    function loading() {
      var host = document.getElementById("fraudQueue");
      var count = document.getElementById("fraudQueueCount");
      if (count) count.textContent = "";
      if (!host) return;
      if (states) states.loading(host, "list");
      else host.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
        esc(t("gb-state-loading", "Loading…")) + "</div>";
    }

    function currentEntry(id) {
      var journal = readJournal();
      return journal[id] || null;
    }

    function stateLabel(event) {
      var entry = currentEntry(String(event.id));
      if (!entry) return t("fraud-review-state-pending", "Pending review");
      return entry.decision === "approve" ? t("fraud-review-state-approved", "Approved")
        : entry.decision === "block" ? t("fraud-review-state-blocked", "Blocked")
          : t("fraud-review-state-dismissed", "Dismissed");
    }

    var HISTORY_KEY = "gbFraudEventId";

    function historyStateFor(id, current) {
      var next = {};
      if (current && typeof current === "object") {
        Object.keys(current).forEach(function (key) { next[key] = current[key]; });
      }
      if (id) next[HISTORY_KEY] = String(id);
      else delete next[HISTORY_KEY];
      return next;
    }

    function readHistoryId(state) {
      return state && typeof state === "object" && state[HISTORY_KEY] != null
        ? String(state[HISTORY_KEY]) : null;
    }

    function rememberSelection(id, push) {
      var history = window.history;
      if (!history) return;
      try {
        var current = history.state;
        var next = historyStateFor(id, current);
        var url = window.location && typeof window.location.href === "string"
          ? window.location.href : undefined;
        if (push && typeof history.pushState === "function") {
          if (readHistoryId(current) === (id ? String(id) : null)) return;
          if (url) history.pushState(next, "", url);
          else history.pushState(next, "");
        } else if (typeof history.replaceState === "function") {
          if (url) history.replaceState(next, "", url);
          else history.replaceState(next, "");
        }
      } catch (error) { /* sandboxed frames may not expose session history */ }
    }

    function renderQueue() {
      if (loadError) {
        countEl.textContent = t("fraud-queue-error-count", "Signals unavailable");
        var bannerHtml = '<div class="empty-state gb-state-error" role="alert" aria-live="assertive">' +
          '<span>' + esc(loadError) + "</span>" +
          '<button type="button" class="btn btn-secondary btn-sm" data-retry-events>' +
            esc(t("action-retry", "Try again")) + "</button></div>";
        if (!events.length) {
          if (states) {
            var block = states.error(queueEl, retryAction || function () {}, "list", {
              errorTitleKey: "fraud-queue-error",
              errorTitleFallback: loadError,
            });
            var retry = block && block.querySelector(".empty-state-action");
            if (retry) retry.setAttribute("data-retry-events", "1");
            return;
          }
          if (queueEl.removeAttribute) queueEl.removeAttribute("aria-busy");
          queueEl.innerHTML = bannerHtml;
          return;
        }
        if (queueEl.removeAttribute) queueEl.removeAttribute("aria-busy");
        queueEl.innerHTML = bannerHtml + queueHtml();
        return;
      }
      countEl.textContent = events.length
        ? t("fraud-queue-count", "{count} awaiting review", { count: String(events.length) })
        : t("fraud-queue-empty-count", "Nothing awaiting review");
      if (!events.length) {
        if (states) {
          states.empty(queueEl, {
            titleKey: "fraud-queue-empty",
            titleFallback: "No flagged transactions.",
          });
          return;
        }
        if (queueEl.removeAttribute) queueEl.removeAttribute("aria-busy");
        queueEl.innerHTML = '<div class="empty-state">' + esc(t("fraud-queue-empty", "No flagged transactions.")) + "</div>";
        return;
      }
      if (queueEl.removeAttribute) queueEl.removeAttribute("aria-busy");
      queueEl.innerHTML = queueHtml();
    }

    function queueHtml() {
      return events.map(function (event) {
        var active = String(event.id) === String(selectedId);
        return '<button type="button" class="fraud-queue-item' + (active ? " is-selected" : "") + '" ' +
          'data-event-id="' + esc(event.id) + '" aria-pressed="' + String(active) + '">' +
          '<span class="fraud-queue-type">' + esc(event.event_type || t("fraud-transaction", "Transaction")) + "</span>" +
          '<span class="fraud-queue-age">' + esc(ageLabel(event.created_at)) + "</span>" +
          '<span class="fraud-queue-state">' + esc(stateLabel(event)) + "</span>" +
          "</button>";
      }).join("");
    }

    function renderHistory(entry) {
      if (!entry || !Array.isArray(entry.history) || !entry.history.length) return "";
      return '<div class="fraud-history"><h4>' + esc(t("fraud-history-heading", "Decision history")) + "</h4><ol>" +
        entry.history.map(function (item) {
          return "<li><strong>" + esc(item.decision) + "</strong> · " + esc(item.at) +
            (item.reason ? " · " + esc(item.reason) : "") + "</li>";
        }).join("") + "</ol></div>";
    }

    function renderDetail() {
      if (!selectedId) {
        if (states) {
          states.empty(detailEl, {
            titleKey: "fraud-select-flagged",
            titleFallback: "Select a flagged transaction to review its reason and history.",
            descKey: "gb-state-empty-desc",
            descFallback: "There is nothing to show here yet.",
          });
          return;
        }
        detailEl.innerHTML = '<div class="empty-state">' +
          esc(t("fraud-select-flagged", "Select a flagged transaction to review its reason and history.")) + "</div>";
        return;
      }
      var event = events.find(function (item) { return String(item.id) === String(selectedId); });
      if (!event || typeof event !== "object") {
        if (states) {
          states.empty(detailEl, {
            titleKey: "fraud-event-missing",
            titleFallback: "This review is no longer available.",
          });
          return;
        }
        detailEl.innerHTML = '<div class="empty-state">' + esc(t("fraud-event-missing", "This review is no longer available.")) + "</div>";
        return;
      }
      var entry = currentEntry(String(event.id));
      baseRevision = entry ? Number(entry.revision || 0) : 0;
      var rules = triggerText(event);
      var score = riskLabel(event);
      var readonly = isReadOnly();
      detailEl.innerHTML =
        '<div class="fraud-detail-head"><h3>' + esc(t("fraud-review-detail-heading", "Flagged transaction")) + "</h3>" +
          '<span class="fraud-state-badge">' + esc(stateLabel(event)) + "</span></div>" +
        '<dl class="fraud-detail-grid">' +
          '<dt>' + esc(t("fraud-rule-triggered", "Rule triggered")) + "</dt><dd>" +
            (rules ? esc(rules) : esc(t("fraud-evidence-unavailable", "Unavailable"))) + "</dd>" +
          '<dt>' + esc(t("fraud-rule-version", "Rule version")) + "</dt><dd>" +
            esc(String(event.rule_version || event.rules_version || t("fraud-evidence-unavailable", "Unavailable"))) + "</dd>" +
          '<dt>' + esc(t("fraud-flagged-at", "Flagged at")) + "</dt><dd>" +
            esc(event.created_at ? gbFormatDateTime(new Date(event.created_at)) : t("fraud-evidence-unavailable", "Unavailable")) + "</dd>" +
          '<dt>' + esc(t("fraud-risk-score", "Risk score")) + "</dt><dd>" + esc(score) + "</dd>" +
          '<dt>' + esc(t("fraud-action-taken", "Action taken")) + "</dt><dd>" +
            esc(event.action_taken || t("fraud-evidence-unavailable", "Unavailable")) + "</dd>" +
        "</dl>" +
        (entry && entry.reason ? '<p class="fraud-decision-reason"><strong>' +
          esc(t("fraud-decision-reason-label", "Decision reason")) + ":</strong> " + esc(entry.reason) + "</p>" : "") +
        renderHistory(entry) +
        (readonly
          ? '<p class="fraud-readonly" role="status">' + esc(t("fraud-readonly-notice", "This review is read-only for your role.")) + "</p>"
          : '<div class="fraud-decision">' +
              '<label for="fraudDecisionReason">' + esc(t("fraud-decision-reason-label", "Decision reason")) + "</label>" +
              '<textarea id="fraudDecisionReason" rows="2" data-i18n-placeholder="fraud-decision-reason-placeholder" ' +
                'placeholder="Why is this the right disposition?"></textarea>' +
              '<div class="fraud-decision-actions">' +
                '<button type="button" class="btn btn-success btn-sm" data-decision="approve">' +
                  esc(t("fraud-decision-approve", "Approve")) + "</button>" +
                '<button type="button" class="btn btn-danger btn-sm" data-decision="block">' +
                  esc(t("fraud-decision-block", "Block")) + "</button>" +
                '<button type="button" class="btn btn-secondary btn-sm" data-decision="dismiss">' +
                  esc(t("fraud-decision-dismiss", "Dismiss")) + "</button>" +
              "</div>" +
              '<p class="fraud-consequence" id="fraudConsequence">' +
                esc(t("fraud-consequence-hint", "Choose a disposition to see its consequence.")) + "</p>" +
              '<p class="fraud-conflict" id="fraudConflict" role="status" aria-live="polite"></p>' +
            "</div>") +
        '<p class="fraud-restricted">' + esc(t("fraud-restricted-note",
          "Only the documented rule and decision context are shown here. Personal and financial details stay in the transaction record.")) + "</p>";

      detailEl.querySelectorAll("[data-decision]").forEach(function (button) {
        button.addEventListener("focus", function () { showConsequence(button.dataset.decision); });
        // #3613 — pointerenter also fires for a pen/touch tap, so the hint has
        // a touch path; the former hover-only listener ignored touch.
        button.addEventListener("pointerenter", function () { showConsequence(button.dataset.decision); });
        button.addEventListener("click", function () { confirmDecision(event, button.dataset.decision); });
      });
    }

    function showConsequence(decision) {
      var node = document.getElementById("fraudConsequence");
      if (!node) return;
      node.textContent = t("fraud-consequence-" + decision, CONSEQUENCES[decision] || "");
    }

    function confirmDecision(event, decision) {
      if (isReadOnly()) return;
      var reasonNode = document.getElementById("fraudDecisionReason");
      var reason = reasonNode ? reasonNode.value.trim() : "";
      if (!reason) {
        var conflict = document.getElementById("fraudConflict");
        if (conflict) conflict.textContent = t("fraud-reason-required", "Record a reason before confirming a disposition.");
        if (reasonNode) reasonNode.focus();
        return;
      }
      var journal = readJournal();
      var key = String(event.id);
      var existing = journal[key] || null;
      if (existing && Number(existing.revision || 0) > baseRevision) {
        var conflictNode = document.getElementById("fraudConflict");
        if (conflictNode) conflictNode.textContent = t("fraud-conflict",
          "Another reviewer changed this decision. Reload before acting again.");
        return;
      }
      var revision = (existing ? Number(existing.revision || 0) : 0) + 1;
      var at = new Date().toISOString();
      journal[key] = {
        decision: decision,
        reason: reason,
        at: at,
        revision: revision,
        baseVersion: eventVersion(event),
        history: ((existing && existing.history) || []).concat([{ decision: decision, reason: reason, at: at }])
      };
      writeJournal(journal);
      baseRevision = revision;
      renderQueue();
      renderDetail();
    }

    queueEl.addEventListener("click", function (event) {
      var retry = event.target.closest && event.target.closest("[data-retry-events]");
      if (retry) {
        // The shared renderer already wires Try again to the retry callback; the
        // data attribute stays for compatibility with older callers.
        if (retry.closest("[data-gb-states-block]")) return;
        if (typeof retryAction === "function") {
          retry.disabled = true;
          retryAction();
        }
        return;
      }
      var item = event.target.closest("[data-event-id]");
      if (!item) return;
      selectedId = item.getAttribute("data-event-id");
      rememberSelection(selectedId, true);
      renderQueue();
      renderDetail();
    });

    function reload(nextEvents, options) {
      options = options || {};
      loadError = options.error ? String(options.error) : "";
      if (typeof options.retry === "function") retryAction = options.retry;
      events = Array.isArray(nextEvents) ? nextEvents.filter(function (event) {
        return event && (event.risk_score != null || event.action_taken === "review" ||
          (Array.isArray(event.triggered_rules) && event.triggered_rules.length));
      }) : [];
      if (!selectedId) {
        var restored = readHistoryId(window.history && window.history.state);
        if (restored && events.some(function (event) { return String(event.id) === restored; })) {
          selectedId = restored;
        }
      }
      if (selectedId && !events.some(function (event) { return String(event.id) === String(selectedId); })) {
        selectedId = null;
      }
      renderQueue();
      renderDetail();
    }

    function applyHistorySelection(id) {
      selectedId = id && events.some(function (event) {
        return String(event.id) === String(id);
      }) ? id : null;
      renderQueue();
      renderDetail();
    }

    if (window.addEventListener && typeof window.addEventListener === "function") {
      window.addEventListener("popstate", function (event) {
        var state = event && event.state !== undefined
          ? event.state : (window.history && window.history.state);
        applyHistorySelection(readHistoryId(state));
      });
    }

    window.__fraudReviewMounted = { reload: reload, loading: loading, select: function (id) {
      if (!events.some(function (event) { return String(event.id) === String(id); })) return;
      selectedId = String(id);
      rememberSelection(selectedId, true);
      renderQueue();
      renderDetail();
    } };
    loading();
    reload(pendingEvents, pendingOptions);
    var initialHistoryId = readHistoryId(window.history && window.history.state);
    if (initialHistoryId) applyHistorySelection(initialHistoryId);
    return window.__fraudReviewMounted;
  }

  var pendingEvents = [];
  var pendingOptions = {};
  var api = {
    mount: mount,
    loading: function () {
      if (window.__fraudReviewMounted && typeof window.__fraudReviewMounted.loading === "function") {
        window.__fraudReviewMounted.loading();
      }
    },
    reload: function (events, options) {
      if (window.__fraudReviewMounted && typeof window.__fraudReviewMounted.reload === "function") {
        window.__fraudReviewMounted.reload(events, options);
        return;
      }
      pendingEvents = Array.isArray(events) ? events : [];
      pendingOptions = options || {};
    }
  };
  window.GBFraudReview = api;
})(window);
