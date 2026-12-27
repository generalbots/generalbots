"use strict";
(function () {
  var A = window.GBApprovals;
  var api = A.api;
  var t = A.t;

  function value(id) {
    var el = document.getElementById(id);
    return el ? el.value.trim() : "";
  }

  // #3363 — the list had only two outcomes: rows or a stale panel. Loading,
  // empty, denied and unavailable are now explicit states, and a failed list
  // clears the previous rows instead of leaving them looking current.
  function setListState(state) {
    A.state.listState = state;
    if (state === "loading") {
      A.state.records = [];
      A.state.selectedId = null;
      A.state.record = null;
      if (A.review) A.review.load(null);
      if (A.route && typeof A.route.render === "function") A.route.render(null);
    }
    A.render.renderAll();
  }

  function beforeLeave() {
    if (A.review && typeof A.review.beforeLeave === "function") {
      return A.review.beforeLeave();
    }
    return Promise.resolve(true);
  }

  function announce(record) {
    try {
      window.dispatchEvent(new CustomEvent("gb:approvals:selected", { detail: record }));
    } catch (error) {
      console.warn("Approvals: selection event unavailable", error);
    }
  }

  function commit(turn, record, focusId, restored) {
    if (!A.navigation.settle(turn)) return null;
    A.state.selectedId = record.id;
    A.state.record = record;
    A.rememberSelection(record.id);
    A.render.renderAll();
    announce(record);
    if (A.revision) A.revision.load(record);
    if (A.review) A.review.load(record, restored ? { restored: true } : undefined);
    if (focusId) A.render.focusSelection(focusId);
    return record;
  }

  function refresh() {
    var turn = A.navigation.begin();
    return beforeLeave().then(function (ok) {
      if (!ok || !A.navigation.isCurrent(turn)) {
        if (A.navigation.settle(turn)) A.render.renderActions(A.state.record);
        return null;
      }
      return refreshNow(turn);
    });
  }

  function refreshNow(turn) {
    var recovering = A.state.listState === "denied" || A.state.listState === "unavailable";
    setListState("loading");
    if (recovering) A.setStatus("", false);
    return api.listApprovals().then(function (payload) {
      if (!A.navigation.isCurrent(turn)) return null;
      A.state.listState = "ready";
      A.state.records = payload.approvals || [];
      var keep = A.state.selectedId || A.recallSelection();
      var found = keep && A.state.records.some(function (r) { return r.id === keep; });
      var target = found ? keep : (A.state.records.length ? A.state.records[0].id : null);
      if (!target) {
        A.navigation.settle(turn);
        A.state.selectedId = null; A.state.record = null;
        A.forgetSelection();
        A.render.renderAll();
        return null;
      }
      return api.getApproval(target).then(function (detail) {
        if (!A.navigation.isCurrent(turn)) return null;
        if (!detail || !detail.approval) { A.navigation.settle(turn); return null; }
        return commit(turn, detail.approval, null, true);
      }).catch(function (err) {
        // The list answered; only the detail read failed. Keep the list usable
        // and say why the selected approval could not be opened.
        if (!A.navigation.isCurrent(turn)) return null;
        A.navigation.settle(turn);
        A.state.selectedId = null; A.state.record = null;
        A.render.renderAll();
        A.setStatus(err.message, true);
        return null;
      });
    }, function (err) {
      if (!A.navigation.isCurrent(turn)) return null;
      A.navigation.settle(turn);
      var status = err && err.status;
      var denied = status === 401 || status === 403;
      A.state.listState = denied ? "denied" : "unavailable";
      A.state.records = [];
      A.state.selectedId = null; A.state.record = null;
      A.render.renderAll();
      A.setStatus(denied
        ? t("error-permission-denied", "You don't have permission to perform this action.")
        : t("app-service-unavailable", "Service unavailable"), true);
      return null;
    });
  }

  function select(id) {
    var turn = A.navigation.begin();
    A.render.renderActions(A.state.record);
    return beforeLeave().then(function (ok) {
      if (!ok || !A.navigation.isCurrent(turn)) {
        if (A.navigation.settle(turn)) A.render.renderActions(A.state.record);
        return null;
      }
      // #3612 — never leave the previous case's private text on screen while
      // the next case is loading.
      if (A.review) A.review.load(null);
      return api.getApproval(id).then(function (payload) {
        if (!A.navigation.isCurrent(turn)) return null;
        if (!payload || !payload.approval || payload.approval.id !== id) {
          A.navigation.settle(turn); A.render.renderActions(A.state.record);
          return null;
        }
        return commit(turn, payload.approval, id, false);
      }).catch(function (err) {
        // A failure from the case the reviewer already left must stay silent.
        if (!A.navigation.isCurrent(turn)) return null;
        A.navigation.settle(turn); A.render.renderActions(A.state.record);
        A.setStatus(err.message, true);
        return null;
      });
    });
  }

  function routeStep(id, title, mode, kind, approvers, sla, escalateTo) {
    return {
      id: id, title: title, mode: mode, kind: kind, approvers: approvers,
      groups: [], sla_secs: sla, escalate_to: escalateTo, quorum: 0
    };
  }

  function buildRoute() {
    var reviewers = value("apprReviewers").split(",").map(function (s) { return s.trim(); })
      .filter(function (s) { return s.length > 0; });
    var approver = value("apprCfo");
    var signer = value("apprSigner");
    var sla = parseInt(value("apprSla"), 10);
    if (!isFinite(sla) || sla < 1) sla = 3600;
    var steps = [];
    if (reviewers.length) steps.push(routeStep("reviewers", t("approvals-step-reviewers", "Parallel reviewers"), "parallel", "review", reviewers, sla, approver || "chief-of-staff"));
    if (approver) steps.push(routeStep("approver", t("approvals-step-approver", "Authorized approver"), "sequential", "approval", [approver], 0, null));
    if (signer) steps.push(routeStep("esign", t("approvals-step-signature", "Electronic signature"), "sequential", "signature", [signer], 0, null));
    return steps;
  }

  function create(event) {
    event.preventDefault();
    var input = {
      doc_id: value("apprDocId"),
      doc_class: value("apprDocClass") || "contract",
      title: value("apprDocTitle"),
      owner: value("apprOwner"),
      content: value("apprContent")
    };
    if (!input.doc_id || !input.owner || !input.content) {
      A.setStatus(A.format("approvals-status-decision-error", {
        error: t("approvals-error-required", "Required fields are missing")
      }), true);
      return Promise.resolve(null);
    }
    var steps = buildRoute();
    if (!steps.length) {
      A.setStatus(t("approvals-error-route",
        "Add at least one reviewer, approver or signer before routing."), true);
      return Promise.resolve(null);
    }
    return api.createApproval(input).then(function (payload) {
      var id = payload.approval.id;
      return api.routeApproval(id, {
        steps: steps,
        message: value("apprDocTitle"),
        due_at: null
      }).then(function (routed) {
        A.state.selectedId = id;
        A.state.record = routed.approval;
        A.setStatus(A.format("approvals-status-routed", { count: routed.approval.route.length }));
        return refresh();
      });
    }).catch(function (err) {
      A.setStatus(A.format("approvals-status-decision-error", { error: err.message }), true);
      return null;
    });
  }

  // #3363 — a denied sign/approve must leave the record in its pending state
  // and say so. The buttons are locked for the duration of the request (no
  // double decisions) and the panel is re-rendered from the unchanged record
  // on failure, so a rejected attempt never looks like a completed one.
  var inFlight = false;
  var lockTimer = null;

  // #3612 — a lock must expire instead of leaving the review point frozen when
  // a request never answers. The server still refuses a duplicate decision, so
  // an expired lock cannot turn into a second signed decision.
  function lock(button) {
    if (inFlight) return false;
    inFlight = true;
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    lockTimer = window.setTimeout(function () {
      inFlight = false;
      lockTimer = null;
      A.setStatus(t("approvals-review-lock-expired",
        "The review lock expired before the server answered. Reload the case and review the current revision before deciding again."), true);
    }, 20000);
    return true;
  }

  function unlock() {
    inFlight = false;
    if (lockTimer) {
      window.clearTimeout(lockTimer);
      lockTimer = null;
    }
    document.querySelectorAll("#apprActions [data-action]").forEach(function (btn) {
      btn.disabled = false;
      btn.removeAttribute("aria-busy");
    });
  }

  function snapshotDraft() {
    return {
      actor: value("apprActor"),
      reason: value("apprReason"),
      comment: value("apprComment"),
      hash: value("apprHash")
    };
  }

  function restoreDraft(draft) {
    if (!draft) return;
    var fields = { apprActor: draft.actor, apprReason: draft.reason,
      apprComment: draft.comment, apprHash: draft.hash };
    Object.keys(fields).forEach(function (id) {
      var el = document.getElementById(id);
      if (el && fields[id] !== undefined) el.value = fields[id];
    });
  }

  function reportFailure(err) {
    // A denied or failed decision must not erase what the reviewer typed.
    var draft = snapshotDraft();
    unlock();
    A.render.renderAll();
    restoreDraft(draft);
    var denied = err && (err.status === 401 || err.status === 403);
    var staleReview = err && err.message === "review_required";
    var template = denied
      ? A.format("approvals-status-denied", { error: err.message })
      : staleReview
        ? t("approvals-review-requires",
          "Another reviewer acted or the case changed. Your note is preserved. Review the current revision before deciding.")
        : A.format("approvals-status-decision-error", { error: err.message });
    A.setStatus(template, true);
    // #3612 — a stale review acknowledgement means a peer acted after this
    // panel was loaded. Reload the comparison and keep the private note.
    if (err && err.status === 409 && A.review && A.state.record) {
      A.review.load(A.state.record, { restored: true });
    }
    return null;
  }

  function staleBlocked() {
    return Boolean(A.revision && A.revision.blocked && A.revision.blocked());
  }

  function decide(kind, button) {
    var record = A.state.record;
    if (!record) return Promise.resolve(null);
    // Approving re-reads the live revision first: an external edit between
    // page load and this click must block the stale decision immediately,
    // without asking the reviewer to press Refresh.
    if (kind === "approve" && A.revision && typeof A.revision.refresh === "function") {
      return A.revision.refresh().then(function () {
        var fresh = document.querySelector('#apprActions [data-action="approve"]');
        return deliverDecision(kind, fresh, record);
      });
    }
    return deliverDecision(kind, button, record);
  }

  function deliverDecision(kind, button, record) {
    if ((kind === "approve") && staleBlocked()) {
      A.setStatus(t("approvals-stale-blocked",
        "The document revision changed. Compare the fresh revision before approving."), true);
      return Promise.resolve(null);
    }
    if (!lock(button)) return Promise.resolve(null);
    var observed = kind === "approve" && A.revision && A.revision.observedHash
      ? A.revision.observedHash() : "";
    return api.decide(record.id, {
      actor: value("apprActor"),
      decision: kind,
      reason: value("apprReason"),
      comment: value("apprComment"),
      version_hash: observed || value("apprHash")
    }).then(function () {
      unlock();
      A.setStatus(t("approvals-status-decision-ok"));
      return refresh();
    }).catch(reportFailure);
  }

  function sign(button) {
    var record = A.state.record;
    if (!record) return Promise.resolve(null);
    if (staleBlocked()) {
      A.setStatus(t("approvals-stale-blocked",
        "The document revision changed. Compare the fresh revision before signing."), true);
      return Promise.resolve(null);
    }
    if (!lock(button)) return Promise.resolve(null);
    return api.sign(record.id, { actor: value("apprActor"), comment: value("apprComment") })
      .then(function () {
        unlock();
        A.setStatus(t("approvals-msg-signed"));
        return refresh();
      })
      .catch(reportFailure);
  }

  function publish() {
    var record = A.state.record;
    if (!record) return Promise.resolve(null);
    if (staleBlocked()) {
      A.setStatus(t("approvals-stale-blocked",
        "The document revision changed. Compare the fresh revision before publishing."), true);
      return Promise.resolve(null);
    }
    return api.publish(record.id).then(function (payload) {
      A.setStatus(A.format("approvals-msg-published", { entry: payload.artifact.records_entry }));
      return refresh();
    }).catch(function (err) {
      A.setStatus(A.format("approvals-status-decision-error", { error: err.message }), true);
      return null;
    });
  }

  function verify() {
    var record = A.state.record;
    if (!record) return Promise.resolve(null);
    return api.verify(record.id).then(function (payload) {
      A.setStatus(A.format("approvals-status-verified", { value: payload.verified }));
    }).catch(function (err) { A.setStatus(err.message, true); });
  }

  // #3975 — Edit content opens the dedicated editor bound to the selected
  // record and revision. Nothing is submitted until the editor saves, so the
  // New approval draft and a generated hash can never reach update-content.
  function edit(button) {
    if (A.edit && typeof A.edit.open === "function") return A.edit.open(button);
    return Promise.resolve(null);
  }

  function delegate(event) {
    event.preventDefault();
    var record = A.state.record;
    var status = document.getElementById("apprDelegateStatus");
    function result(message, isError) {
      if (!status) return;
      status.textContent = message;
      status.className = "gb-appr-status" + (isError ? " gb-appr-error" : "");
    }
    if (!record) return Promise.resolve(null);
    var to = value("apprDelegateTo");
    if (!to) {
      result(t("approvals-error-required"), true);
      return Promise.resolve(null);
    }
    var from = value("apprActor") || record.owner || "";
    var reason = value("apprDelegateReason");
    return api.delegate(record.id, { from: from, to: to, reason: reason })
      .then(function (payload) {
        var updated = payload && payload.approval;
        if (updated) A.state.record = updated;
        var delegations = updated && updated.delegations;
        var last = delegations && delegations.length ? delegations[delegations.length - 1] : null;
        var message = last
          ? A.format("approvals-delegate-done", {
            to: last.to,
            status: A.statusLabel(updated.status)
          })
          : A.statusLabel(updated ? updated.status : record.status);
        result(message, false);
        return payload;
      })
      .catch(function (err) {
        result(err.message, true);
        return null;
      });
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest("[data-action]") : null;
    if (!target) return;
    var action = target.getAttribute("data-action");
    var id = target.getAttribute("data-id");
    if (action === "view") return select(id);
    if (action === "retry") return refresh();
    if (action === "approve") return decide("approve", target);
    if (action === "reject") return decide("reject", target);
    if (action === "changes") return decide("request_changes", target);
    if (action === "sign") return sign(target);
    if (action === "publish") return publish();
    if (action === "verify") return verify();
    if (action === "breach") return A.sla ? A.sla.breach(A.state.record) : null;
    if (action === "edit") return edit(target);
    return null;
  }

  function bind() {
    // Other desktop windows use the same data-action names, including edit.
    var root = document.querySelector('[data-gb-app="approvals"]');
    if (!root || root.dataset.approvalsBound) return;
    root.dataset.approvalsBound = "1";
    root.addEventListener("click", onClick);
    var form = document.getElementById("apprForm");
    if (form) form.addEventListener("submit", create);
    var delegateForm = document.getElementById("apprDelegateForm");
    if (delegateForm) delegateForm.addEventListener("submit", delegate);
    var refreshBtn = document.getElementById("apprRefresh");
    if (refreshBtn) refreshBtn.addEventListener("click", refresh);
    var sweepBtn = document.getElementById("apprSlaSweep");
    if (sweepBtn) sweepBtn.addEventListener("click", function (event) {
      return A.sla ? A.sla.sweep(event && event.target, refresh) : Promise.resolve(null);
    });
  }

  A.events = { bind: bind, refresh: refresh, select: select };
})();
