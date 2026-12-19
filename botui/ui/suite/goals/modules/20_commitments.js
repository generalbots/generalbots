// #4280 — approved commitment comparison, reasoned revision proposals,
// preview and accept/reject decisions. Pending/rejected revisions never move
// the active score; an archived goal stays read-only.
(function (app) {
  "use strict";

  var state = { kr: "", request: 0, data: null, busy: false };

  function tr(key, fallback, params) {
    var value = "";
    try {
      value = typeof app.t === "function" ? app.t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    var text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function esc(value) {
    return typeof app.escapeHtml === "function"
      ? app.escapeHtml(value)
      : String(value == null ? "" : value);
  }

  function modalHost() {
    var host = document.getElementById("goals-modal");
    if (!host) return null;
    host.classList.add("open");
    return host;
  }

  function setStatus(message, kind) {
    var region = document.querySelector("#goals-modal .goals-commitment-status");
    if (!region) return;
    region.textContent = message || "";
    region.dataset.kind = kind || "";
    if (typeof app.announce === "function") app.announce(message || "");
  }

  function render() {
    var host = modalHost();
    if (!host || !state.data) return;
    host.innerHTML = app.commitmentModalHtml(state.data, state.busy);
  }

  function loadError(message) {
    var host = modalHost();
    if (!host) return;
    host.innerHTML = '<div class="goals-commitment"><div class="goals-commitment-head">' +
      "<h3>" + esc(tr("goals-commitment-title", "Approved commitment")) + "</h3>" +
      '<button class="btn-close" type="button" data-commitment-close aria-label="' +
      esc(tr("goals-commitment-close", "Close")) + '">×</button></div>' +
      '<p class="empty-message" role="status">' + esc(message) + "</p></div>";
  }

  async function loadCommitment(keyResultId) {
    var sequence = ++state.request;
    var response;
    try {
      response = await fetch("/api/goals/key-results/" + encodeURIComponent(keyResultId) +
        "/commitment", { credentials: "include" });
    } catch (error) {
      if (sequence === state.request) {
        loadError(tr("goals-commitment-load-failed", "The approved commitment could not be loaded."));
      }
      return;
    }
    var body = null;
    try { body = await response.json(); } catch (error) { body = null; }
    if (sequence !== state.request) return;
    if (!response.ok || !body) {
      loadError(tr("goals-commitment-load-failed", "The approved commitment could not be loaded."));
      return;
    }
    state.data = body;
    render();
  }

  function errorMessage(status, body) {
    var code = body && (body.code || body.error);
    if (code === "commitment_revision_conflict") {
      return tr("goals-commitment-conflict",
        "Another revision changed the commitment. Reload and review the latest revision.");
    }
    if (code === "commitment_forbidden") {
      return tr("goals-commitment-forbidden", "You are not a permitted approver for this commitment.");
    }
    if (code === "commitment_change_requires_revision") {
      return tr("goals-commitment-locked", "Approved targets can only change through a proposed revision.");
    }
    if (code === "commitment_revision_not_pending") {
      return tr("goals-commitment-not-pending", "This revision is no longer pending.");
    }
    if (code === "archived_read_only") {
      return tr("goals-commitment-readonly", "Archived goals are read-only.");
    }
    return tr("goals-commitment-error", "The commitment change could not be saved.");
  }

  async function sendJson(url, payload) {
    if (state.busy) return null;
    state.busy = true;
    setStatus(tr("goals-commitment-applying", "Saving…"), "");
    var response;
    try {
      response = await fetch(url, {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload || {}),
      });
    } catch (error) {
      state.busy = false;
      setStatus(tr("goals-commitment-error", "The commitment change could not be saved."), "error");
      return null;
    }
    var body = null;
    try { body = await response.json(); } catch (error) { body = null; }
    state.busy = false;
    if (!response.ok || !body) {
      setStatus(errorMessage(response.status, body), "error");
      return null;
    }
    state.data = body;
    render();
    if (document.body) {
      document.body.dispatchEvent(new Event("objectiveUpdated"));
    }
    return body;
  }

  function numberOrNull(value) {
    if (value === null || value === undefined || String(value).trim() === "") return undefined;
    var n = Number(value);
    return Number.isFinite(n) ? n : undefined;
  }

  function collectProposal(form) {
    function value(name) {
      var field = form.querySelector('[name="' + name + '"]');
      return field ? String(field.value == null ? "" : field.value).trim() : "";
    }
    var payload = {
      baseline: numberOrNull(value("baseline")),
      target_value: numberOrNull(value("target_value")),
      unit: value("unit"),
      measurement_method: value("measurement_method"),
      direction: value("direction"),
      tolerance: numberOrNull(value("tolerance")),
      weight: numberOrNull(value("weight")),
      deadline: value("deadline") ? value("deadline") : null,
      owner_id: value("owner_id") || undefined,
      evidence_source: value("evidence_source"),
      project_revision: value("project_revision"),
      expected_revision: Number(form.getAttribute("data-expected-revision") || "0"),
      reason: value("reason"),
      evidence: value("evidence"),
    };
    Object.keys(payload).forEach(function (key) {
      if (payload[key] === undefined) delete payload[key];
    });
    return payload;
  }

  function open(keyResultId) {
    if (!keyResultId) return;
    state.kr = String(keyResultId);
    state.data = null;
    state.busy = false;
    var host = modalHost();
    if (host) {
      host.innerHTML = '<div class="goals-commitment"><p class="empty-message" role="status">' +
        esc(tr("goals-commitment-loading", "Loading the approved commitment…")) + "</p></div>";
    }
    loadCommitment(state.kr);
  }

  function close() {
    state.request += 1;
    state.kr = "";
    state.data = null;
    state.busy = false;
    var host = document.getElementById("goals-modal");
    if (host) {
      host.innerHTML = "";
      host.classList.remove("open");
    }
  }

  async function decide(kind, revision) {
    if (!state.kr || state.busy) return;
    var url = "/api/goals/key-results/" + encodeURIComponent(state.kr) +
      "/commitment/revisions/" + encodeURIComponent(revision) + "/" + kind;
    var body = await sendJson(url, {});
    if (!body) return;
    if (body.code === "approved" || body.code === "already_approved") {
      setStatus(tr("goals-commitment-accepted", "Revision approved."), "success");
    } else if (body.code === "rejected" || body.code === "already_rejected") {
      setStatus(tr("goals-commitment-rejected", "Revision rejected."), "success");
    }
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var opener = target.closest("[data-commitment-open]");
    if (opener) {
      event.preventDefault();
      open(opener.getAttribute("data-commitment-open"));
      return;
    }
    if (target.closest("[data-commitment-close]")) {
      close();
      return;
    }
    var action = target.closest("[data-commitment-action]");
    if (action && action.getAttribute("data-commitment-action") === "approve-initial") {
      if (!state.kr || state.busy) return;
      sendJson("/api/goals/key-results/" + encodeURIComponent(state.kr) +
        "/commitment/approve", {}).then(function (body) {
        if (body) {
          setStatus(tr("goals-commitment-initial-approved",
            "Approved commitment frozen."), "success");
        }
      });
      return;
    }
    var decideButton = target.closest("[data-commitment-decide]");
    if (decideButton) {
      decide(decideButton.getAttribute("data-commitment-decide"),
        decideButton.getAttribute("data-revision"));
    }
  });

  document.addEventListener("submit", function (event) {
    var form = event.target && event.target.closest
      ? event.target.closest("#goals-commitment-propose-form")
      : null;
    if (!form) return;
    event.preventDefault();
    if (!state.kr || state.busy) return;
    sendJson("/api/goals/key-results/" + encodeURIComponent(state.kr) +
      "/commitment/revisions", collectProposal(form)).then(function (body) {
      if (body) setStatus(tr("goals-commitment-proposed", "Revision proposed."), "success");
    });
  });

  window.GBGoalsCommitments = { open: open, close: close };
  Object.assign(app, { openCommitment: open, closeCommitment: close });
})(window.__gbGoals = window.__gbGoals || {});
