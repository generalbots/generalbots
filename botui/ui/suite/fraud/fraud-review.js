"use strict";

// #3522 — review queue and restricted decision pane for flagged transactions.
// #4743 — decisions persist through POST /api/fraud/events/:id/review with an
// optimistic revision check; the browser cache only mirrors confirmed replies.
(function (window) {
  if (window.GBFraudReview) return;

  var states = window.GBFraudStates || null;
  var U = window.GBFraudReviewUtils || {};
  var CONSEQUENCES = U.CONSEQUENCES || {};
  var t = U.t || function (key, fallback) { return fallback; };
  var esc = U.esc || function (value) { return String(value == null ? "" : value); };
  var isReadOnly = U.isReadOnly || function () { return false; };
  var decisionLabel = U.decisionLabel || function (decision) { return String(decision || ""); };
  var riskLabel = U.riskLabel || function (event) { return String(event.risk_score == null ? "" : event.risk_score); };
  var ageLabel = U.ageLabel || function (dateStr) { return dateStr ? String(dateStr) : ""; };
  var JOURNAL_KEY = "gb-fraud-review-cache-v2";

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
    catch (error) { /* storage is only a conflict cache; server remains authoritative */ }
  }

  function isQueued(event) {
    if (!event || typeof event !== "object") return false;
    var decision = String(event.review_decision || "");
    if (decision === "approve" || decision === "dismiss") return false;
    if (decision === "block") return true;
    var action = String(event.action_taken || "").toLowerCase();
    var legacyFlagged = event.risk_score != null || event.action_taken === "review";
    if (legacyFlagged) return action === "flag" || action === "review" || action === "block";
    return action === "flag" || action === "block";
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

  function mount(host, options) {
    var queueEl = document.getElementById("fraudQueue");
    var detailEl = document.getElementById("fraudDetail");
    var countEl = document.getElementById("fraudQueueCount");
    if (!host || !queueEl || !detailEl) return null;
    var ctx = options || {};
    var apiBase = ctx.apiBase || "/api/fraud";
    var request = typeof ctx.apiFetch === "function" ? ctx.apiFetch
      : function (path, init) { return window.fetch(path, init); };

    var events = [];
    var selectedId = null;
    var loadError = "";
    var retryAction = null;
    var saving = false;

    function loading() {
      var host = document.getElementById("fraudQueue");
      var count = document.getElementById("fraudQueueCount");
      if (count) count.textContent = "";
      if (!host) return;
      if (states) states.loading(host, "list");
      else host.innerHTML = '<div class="loading" role="status" aria-live="polite">' +
        esc(t("gb-state-loading", "Loading…")) + "</div>";
    }

    function stateLabel(event) {
      return decisionLabel(event.review_decision);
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
      if (!entry || !entry.decision) return "";
      return '<div class="fraud-history"><h4>' + esc(t("fraud-history-heading", "Decision history")) + "</h4><ol>" +
        "<li><strong>" + esc(decisionLabel(entry.decision)) + "</strong>" +
          (entry.at ? " · " + esc(entry.at) : "") +
          (entry.reason ? " · " + esc(entry.reason) : "") + "</li>" +
        "</ol></div>";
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
      var entry = event.review_decision ? {
        decision: event.review_decision,
        reason: event.review_reason || "",
        at: event.reviewed_at || ""
      } : null;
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

    function setSavingState(on) {
      detailEl.querySelectorAll("[data-decision]").forEach(function (button) {
        button.disabled = on;
        if (on) button.setAttribute("aria-busy", "true");
        else button.removeAttribute("aria-busy");
      });
      var reasonNode = document.getElementById("fraudDecisionReason");
      if (reasonNode) reasonNode.disabled = on;
    }
    async function confirmDecision(event, decision) {
      if (isReadOnly() || saving) return;
      var reasonNode = document.getElementById("fraudDecisionReason");
      var conflict = document.getElementById("fraudConflict");
      var reason = reasonNode ? reasonNode.value.trim() : "";
      if (!reason) {
        if (conflict) conflict.textContent = t("fraud-reason-required", "Record a reason before confirming a disposition.");
        if (reasonNode) reasonNode.focus();
        return;
      }
      var baseRevision = Number(event.review_revision || 0);
      var journal = readJournal();
      var key = String(event.id);
      var existing = journal[key] || null;
      if (existing && Number(existing.revision || 0) > baseRevision) {
        if (conflict) conflict.textContent = t("fraud-conflict",
          "Another reviewer changed this decision. Reload before acting again.");
        return;
      }
      saving = true;
      setSavingState(true);
      if (conflict) conflict.textContent = t("fraud-review-saving", "Saving decision…");
      try {
        var resp = await request(apiBase + "/events/" + encodeURIComponent(event.id) + "/review", {
          method: "POST",
          headers: { "Content-Type": "application/json", "Accept": "application/json" },
          body: JSON.stringify({ decision: decision, reason: reason, base_revision: baseRevision })
        });
        if (!resp.ok) {
          var code = "";
          try {
            var body = await resp.json();
            if (body && typeof body.error === "string") code = body.error;
          } catch (_) {}
          if (resp.status === 409 || code === "review_conflict") {
            throw new Error(t("fraud-conflict", "Another reviewer changed this decision. Reload before acting again."));
          }
          if (resp.status === 401) throw new Error(t("fraud-error-unauthorized", "Sign in again to continue."));
          if (resp.status === 403 || code === "permission_denied") {
            throw new Error(t("fraud-error-permission", "You do not have permission to change fraud data."));
          }
          throw new Error(t("fraud-error-review-save", "Could not save the review decision."));
        }
        var updated = null;
        try { updated = await resp.json(); } catch (_) {}
        var revision = updated && Number.isInteger(updated.review_revision)
          ? updated.review_revision : baseRevision + 1;
        var at = new Date().toISOString();
        journal[key] = {
          decision: decision, reason: reason, at: at, revision: revision,
          history: ((existing && existing.history) || []).concat([{ decision: decision, reason: reason, at: at }])
        };
        writeJournal(journal);
        saving = false;
        setSavingState(false);
        if (typeof ctx.onChanged === "function") {
          await ctx.onChanged();
        } else {
          event.review_decision = decision;
          event.review_reason = reason;
          event.review_revision = revision;
          renderQueue();
          renderDetail();
        }
      } catch (error) {
        saving = false;
        setSavingState(false);
        var node = document.getElementById("fraudConflict");
        if (node) node.textContent = error && error.message ? error.message
          : t("fraud-error-review-save", "Could not save the review decision.");
      }
    }

    queueEl.addEventListener("click", function (event) {
      var retry = event.target.closest && event.target.closest("[data-retry-events]");
      if (retry) {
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
      events = Array.isArray(nextEvents) ? nextEvents.filter(isQueued) : [];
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
    isQueued: isQueued,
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
