"use strict";

(function () {
  function escapeHtml(value) {
    if (typeof window.escapeHtml === "function") return window.escapeHtml(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  var DECISIONS = {
    allow_once: { label: "Allow once", outcome: "Allowed once" },
    allow_run: { label: "Allow for this run", outcome: "Allowed for this run" },
    allow_workspace: { label: "Allow for 1 hour", outcome: "Allowed for 1 hour" },
    always: { label: "Always allow", outcome: "Always allowed" },
    deny: { label: "Deny", outcome: "Denied" },
  };
  var CONFIRM_WIRE_DECISION = "allow_once", CANCEL_WIRE_DECISION = "deny";
  function wireDecision(d) {
    return d === "confirm" ? CONFIRM_WIRE_DECISION : (d === "cancel" ? CANCEL_WIRE_DECISION : d);
  }
  function isConfirmGate(r) {
    return !!(r && (r.confirm_required === true || r.action_class === "delete"));
  }

  var lastConsentRequest = null;
  function batchIdFrom(req) {
    if (!req || !isConfirmGate(req)) return "";
    var d = req.detail || {}, id = req.batch_id || (d.params || d).batch_id;
    return typeof id === "string" && id.trim() ? id.trim() : "";
  }
  window.GBConsentBatchId = batchIdFrom;

  document.addEventListener("gb-ws-frame", function (e) {
    var d = e.detail || {};
    if (d.message_type === 2 && d.consent_request && d.consent_request.request_id) {
      lastConsentRequest = d.consent_request;
    }
  });
  function authHeaders(extra) {
    var h = extra || {};
    try {
      if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
        h = window.GBSecurity.buildAuthHeaders(h);
      }
    } catch (e) {   }
    if (!h.Authorization) {
      try {
        var match = String(document.cookie || "").match(/(?:^|;\s*)management_token=([^;]+)/);
        if (match && match[1]) h.Authorization = "Bearer " + decodeURIComponent(match[1]);
      } catch (e) {   }
    }
    if (!h.Authorization) {
      try {
        var t = (typeof window.getChatAccessToken === "function" && window.getChatAccessToken())
          || (window.GBSecurity && window.GBSecurity.getToken && window.GBSecurity.getToken())
          || sessionStorage.getItem("gb-access-token")
          || "";
        if (t) h["Authorization"] = "Bearer " + t;
      } catch (e) {   }
    }
    return h;
  }
  function describeDetail(detail) {
    if (detail === null || detail === undefined) return "";
    if (typeof detail === "string") return detail;
    if (typeof detail !== "object") return String(detail);
    try {
      var parts = [];
      var command = detail.command || detail.tool || detail.name;
      if (command && typeof command === "string") parts.push(command);
      var projectLabel = detail.project_name || detail.project_id;
      if (projectLabel) parts.push("project " + String(projectLabel).slice(0, 120));
      if (detail.scope) parts.push("scope " + String(detail.scope).slice(0, 80));
      if (detail.operation) parts.push(String(detail.operation).slice(0, 160));
      if (detail.intent) parts.push("intent: " + String(detail.intent).slice(0, 200));
      var params = detail.params;
      if (params && typeof params === "object") {
        var method = params.method ? String(params.method).toUpperCase() + " " : "";
        var path = params.path || params.url || params.endpoint || params.route || "";
        if (method || path) parts.push((parts.length ? " → " : "") + method + path);
        var inner = params.params;
        if (inner && typeof inner === "object") {
          var keys = Object.keys(inner);
          if (keys.length) {
            parts.push((parts.length ? " " : "") + JSON.stringify(inner).slice(0, 200));
          }
        } else if (typeof inner === "string" && inner) {
          parts.push((parts.length ? " " : "") + inner.slice(0, 200));
        }
      }
      var text = parts.join("").replace(/\s+/g, " ").trim();
      if (text) return text;
      return JSON.stringify(detail).slice(0, 300).replace(/\s+/g, " ");
    } catch (e) {
      return "";
    }
  }
  var PREVIEW_MAX_ROWS = 10, PREVIEW_VALUE_CHARS = 80;
  function t(k, fb) { return typeof gbT === "function" ? gbT(k, fb) : fb; }
  function pv(v) {
    var s = v === null || v === undefined ? "" : (typeof v === "object" ? JSON.stringify(v) : String(v));
    return s.length > PREVIEW_VALUE_CHARS ? s.slice(0, PREVIEW_VALUE_CHARS - 1) + "\u2026" : s;
  }
  function buildPreview(preview) {
    if (!preview || typeof preview !== "object") return null;
    var rows = Array.isArray(preview.entries) ? preview.entries.slice(0, PREVIEW_MAX_ROWS) : [];
    var count = preview.affected_count;
    if (!rows.length && (count === undefined || count === null)) return null;
    var region = document.createElement("div");
    region.className = "gb-consent-preview";
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    var title = document.createElement("div");
    title.className = "gb-consent-preview-title";
    title.textContent = t("chat-preview", "Preview");
    region.appendChild(title);
    if (count !== undefined && count !== null) {
      var line = document.createElement("div");
      line.className = "gb-consent-preview-count";
      line.textContent = t("chat-consent-affected-count", "Affected records") + ": " + count;
      region.appendChild(line);
    }
    rows.forEach(function (e) {
      if (!e || typeof e !== "object") return;
      var row = document.createElement("div");
      row.className = "gb-consent-preview-row";
      row.textContent = pv(e.label) + ": " + pv(e.before) + " \u2192 " + pv(e.after);
      region.appendChild(row);
    });
    return region;
  }
  function buildCard(req) {
    var confirmGate = isConfirmGate(req);
    var actions = confirmGate
      ? '<button type="button" class="gb-consent-btn primary" data-decision="confirm">' + escapeHtml(t("action-confirm", "Confirm")) + '</button><button type="button" class="gb-consent-btn danger" data-decision="cancel">' + escapeHtml(t("action-cancel", "Cancel")) + '</button>'
      : '<button type="button" class="gb-consent-btn primary" data-decision="allow_once">Allow once</button><button type="button" class="gb-consent-btn" data-decision="allow_run">This run</button><button type="button" class="gb-consent-btn" data-decision="allow_workspace">1 hour</button><button type="button" class="gb-consent-btn" data-decision="always">Always allow</button><button type="button" class="gb-consent-btn danger" data-decision="deny">Deny</button>';
    var card = document.createElement("div");
    card.className = "gb-consent-card" + (confirmGate ? " gb-consent-confirm-gate" : "");
    card.setAttribute("data-request-id", String(req.request_id));
    card._consentReq = req;
    var b = batchIdFrom(req);
    if (b) card.setAttribute("data-batch-id", b);
    card.innerHTML =
      '<div class="gb-consent-head">' +
      '<span class="gb-consent-glyph">\u{1F6E1}\uFE0F</span>' +
      '<div class="gb-consent-headings">' +
      '<div class="gb-consent-title">Permission request</div>' +
      '<div class="gb-consent-app"></div>' +
      "</div></div>" +
      '<div class="gb-consent-detail"></div>' +
      '<div class="gb-consent-risk"></div>' +
      '<div class="gb-consent-actions">' + actions + "</div>";
    var detail = req.detail && typeof req.detail === "object" ? req.detail : {};
    var appName = typeof req.app_id === "string" && req.app_id
      ? req.app_id
      : (typeof detail.app_id === "string" && detail.app_id ? detail.app_id : "workspace");
    var action = typeof req.action_class === "string" && req.action_class
      ? req.action_class
      : (typeof detail.action_class === "string" && detail.action_class ? detail.action_class : "action");
    card.querySelector(".gb-consent-app").textContent = appName + " \u00B7 " + action;
    card.querySelector(".gb-consent-detail").textContent = describeDetail(req.detail);
    var risk = card.querySelector(".gb-consent-risk");
    risk.textContent = req.risk_tier ? "Risk: " + req.risk_tier : "";
    risk.className = "gb-consent-risk risk-" + (req.risk_tier || "unknown");
    var previewRegion = buildPreview(req.preview);
    if (previewRegion) card.insertBefore(previewRegion, risk);
    card.addEventListener("click", function (e) {
      var btn = e.target.closest(".gb-consent-btn");
      if (!btn) return;
      resolve(card, req.request_id, btn.getAttribute("data-decision"));
    });
    return card;
  }
  window.GBBuildConsentCard = buildCard;
  function swapToOutcome(card, decision, ok) {
    var meta = DECISIONS[decision] || { outcome: decision };
    var text = decision === "confirm" ? t("action-confirm", "Confirm")
      : decision === "cancel" ? t("status-cancelled", "Cancelled") : meta.outcome;
    card.classList.add("resolved", ok ? "granted" : "failed");
    card.innerHTML =
      '<div class="gb-consent-outcome">' +
      '<span class="gb-consent-outcome-icon">' + (ok ? "\u2705" : "\u26A0\uFE0F") + "</span>" +
      '<span class="gb-consent-outcome-text">' +
      escapeHtml(ok ? text : "Could not record your decision") +
      "</span>" +
      '<span class="gb-consent-outcome-time">' +
      gbFormatTime(new Date()) +
      "</span></div>";
    if (ok && decision === "confirm") appendUndoButton(card);
  }
  function appendUndoButton(card) {
    var id = card && card.getAttribute ? card.getAttribute("data-batch-id") : "";
    if (!id) return;
    var b = document.createElement("button");
    b.type = "button"; b.className = "gb-consent-btn gb-consent-undo";
    b.setAttribute("data-undo-batch", id); b.textContent = t("action-undo", "Undo");
    b.addEventListener("click", function () { undoBatch(id, b, card); });
    card.appendChild(b);
  }
  function undoBatch(id, button, card) {
    if (!id || !button || button.disabled) return;
    button.disabled = true;
    fetch("/api/collab/undo", { method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ batch_id: id }) })
      .then(function (r) { if (!r.ok) throw new Error("HTTP " + r.status); return r.json(); })
      .then(function () { if (card) card.classList.add("gb-consent-undone"); })
      .catch(function () { button.disabled = false; });
  }
  window.GBUndoBatch = undoBatch;
  function resumeAfterGrant(decision) {
    if (decision === "deny") return;
    if (typeof window.sendMessage !== "function") return;
    setTimeout(function () {
      try {
        window.sendMessage("Approved. Continue and run the previously requested command now with the same parameters.");
      } catch (e) {   }
    }, 200);
  }
  function vibeRunDetail(req) {
    if (!req || !req.detail || typeof req.detail !== "object") return null;
    var resume = req.detail.resume;
    if (!resume || resume.kind !== "vibe_run") return null;
    return {
      projectId: String(req.detail.project_id || (req.detail.params && req.detail.params.project_id) || ""),
      projectName: String(req.detail.project_name || (req.detail.params && req.detail.params.project_name) || ""),
      intent: String(req.detail.intent || (req.detail.params && req.detail.params.intent) || ""),
      path: String(resume.path || "/api/vibe/run")
    };
  }

  function currentVibeProjectId() {
    if (window.currentProjectId) return String(window.currentProjectId);
    try {
      return String(localStorage.getItem("gb-vibe-project-id") || sessionStorage.getItem("gb-vibe-project-id") || "");
    } catch (e) { return ""; }
  }

  function appendChatNotice(text, isError) {
    try {
      if (typeof window.addMessage === "function") {
        window.addMessage(isError ? "system" : "bot", text);
        return;
      }
      if (typeof window.addAssistantMessage === "function") {
        window.addAssistantMessage(text);
      }
    } catch (e) { /* UI notice is best effort */ }
  }

  function openRunLogger(requestId, runId) {
    if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
      window.VibeWindows.openRunDock();
    }
    if (window.VibeRun && typeof window.VibeRun.focus === "function") {
      window.VibeRun.focus(runId);
    } else {
      document.dispatchEvent(new CustomEvent("gb:vibe-run", { detail: { run_id: runId } }));
    }
  }

  function observeVibeRun(runId, container) {
    var statusEl = container && container.querySelector(".gb-consent-vibe-run-status");
    var attempts = 0;
    function paint(text, stateName) {
      if (!statusEl) return;
      statusEl.textContent = text;
      statusEl.dataset.state = stateName || "";
    }
    function poll() {
      if (!statusEl || !statusEl.isConnected) return;
      if (attempts >= 900) {
        paint(t("chat-consent-vibe-run-running", "Run #" + runId + " — check Run Logger for current status."), "running");
        return;
      }
      attempts += 1;
      fetch("/api/vibe/run/" + encodeURIComponent(runId), {
        credentials: "same-origin",
        cache: "no-store",
        headers: authHeaders()
      }).then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        return r.json();
      }).then(function (data) {
        var s = String((data && data.state) || "").toLowerCase();
        if (s === "pending") paint(t("chat-consent-vibe-run-queued", "Run #{id} — queued", { id: runId }), "queued");
        else if (s === "awaiting_approval") paint(t("chat-consent-vibe-run-waiting", "Run #{id} — waiting for approval", { id: runId }), "waiting");
        else if (s === "running") paint(t("chat-consent-vibe-run-running", "Run #{id} — running", { id: runId }), "running");
        else if (s === "completed") {
          paint(t("chat-consent-vibe-run-completed", "Run #{id} — finished", { id: runId }), "completed");
          return;
        } else if (s === "failed") {
          paint(t("chat-consent-vibe-run-failed", "Run #{id} — failed", { id: runId }), "failed");
          return;
        } else if (s === "cancelled") {
          paint(t("chat-consent-vibe-run-cancelled", "Run #{id} — cancelled", { id: runId }), "cancelled");
          return;
        } else {
          paint(t("chat-consent-vibe-run-unknown", "Run #{id} — status unavailable, open Run Logger", { id: runId }), "stale");
        }
        setTimeout(poll, 2000);
      }).catch(function () {
        paint(t("chat-consent-vibe-run-stale", "Run #{id} — status unavailable, open Run Logger", { id: runId }), "stale");
        setTimeout(poll, 3000);
      });
    }
    paint(t("chat-consent-vibe-run-queued", "Run #{id} — queued", { id: runId }), "queued");
    setTimeout(poll, 800);
  }

  function showVibeRunStarted(card, runId) {
    if (!card) return;
    var previous = card.querySelector(".gb-consent-vibe-run");
    if (previous) previous.remove();
    var box = document.createElement("div");
    box.className = "gb-consent-vibe-run";
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    var status = document.createElement("span");
    status.className = "gb-consent-vibe-run-status";
    status.textContent = t("chat-consent-vibe-run-queued", "Run #{id} — queued", { id: runId });
    var link = document.createElement("a");
    link.href = "#run-" + runId;
    link.className = "gb-consent-vibe-run-link";
    link.setAttribute("data-gb-open-vibe-run", String(runId));
    link.textContent = t("chat-consent-open-run-logger", "Open Run Logger");
    box.appendChild(status);
    box.appendChild(document.createTextNode(" "));
    box.appendChild(link);
    card.appendChild(box);
    observeVibeRun(runId, box);
  }

  function startVibeRunAfterConsent(card, req, detail) {
    if (card.dataset.vibeRunStarted === "1") return;
    if (card.dataset.vibeRunStarting === "1") return;
    if (detail.projectName && req && req.detail && req.detail.project_name &&
        String(req.detail.project_name) !== detail.projectName) {
      swapToOutcome(card, "allow_once", false);
      return;
    }
    var currentProject = currentVibeProjectId();
    if (detail.projectId && currentProject && currentProject !== detail.projectId) {
      var changed = t("chat-consent-vibe-project-changed",
        "The selected project changed after review, so no run was started.");
      swapToOutcome(card, "allow_once", false);
      var info = document.createElement("div");
      info.className = "gb-consent-outcome-text";
      info.textContent = changed;
      card.appendChild(info);
      appendChatNotice(changed, true);
      return;
    }
    if (!detail.intent.trim()) {
      var missing = t("chat-consent-vibe-missing-intent", "The reviewed request is missing its intent, so no run was started.");
      swapToOutcome(card, "allow_once", false);
      appendChatNotice(missing, true);
      return;
    }
    card.dataset.vibeRunStarting = "1";
    var body = {
      intent: detail.intent,
      project_id: detail.projectId || null,
      project_name: detail.projectName || null,
      use_case: "software_development"
    };
    fetch(detail.path, {
      method: "POST",
      credentials: "same-origin",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(body)
    }).then(function (r) {
      return r.json().catch(function () { return {}; }).then(function (data) {
        return { ok: r.ok, status: r.status, data: data || {} };
      });
    }).then(function (result) {
      var data = result.data || {};
      if (result.ok && data.success === true && data.run_id) {
        card.dataset.vibeRunStarting = "0";
        card.dataset.vibeRunStarted = "1";
        swapToOutcome(card, "allow_once", true);
        showVibeRunStarted(card, String(data.run_id));
        return;
      }
      card.dataset.vibeRunStarting = "0";
      var reason = data.error || ("HTTP " + result.status);
      var failed = t("chat-consent-vibe-run-not-started",
        "No run was started: {reason}", { reason: reason });
      swapToOutcome(card, "allow_once", false);
      var err = document.createElement("div");
      err.className = "gb-consent-outcome-text";
      err.textContent = failed;
      card.appendChild(err);
      appendChatNotice(failed, true);
    }).catch(function (error) {
      card.dataset.vibeRunStarting = "0";
      var reason = error && error.message ? error.message : "network error";
      var failed = t("chat-consent-vibe-run-not-started",
        "No run was started: {reason}", { reason: reason });
      swapToOutcome(card, "allow_once", false);
      var err = document.createElement("div");
      err.className = "gb-consent-outcome-text";
      err.textContent = failed;
      card.appendChild(err);
      appendChatNotice(failed, true);
    });
  }

  function resolve(card, requestId, decision) {
    if (!card || card.dataset.resolving === "1" || card.classList.contains("resolved")) return;
    card.dataset.resolving = "1";
    var buttons = card.querySelectorAll(".gb-consent-btn");
    buttons.forEach(function (b) { b.disabled = true; });
    var currentRequest = card._consentReq ||
      (lastConsentRequest && lastConsentRequest.request_id === requestId ? lastConsentRequest : null);
    var vibeDetail = vibeRunDetail(currentRequest);
    fetch("/api/consent/resolve", {
      method: "POST",
      credentials: "same-origin",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ request_id: requestId, decision: wireDecision(decision) }),
    })
      .then(function (r) {
        if (!r.ok) throw new Error("HTTP " + r.status);
        card.dataset.resolving = "0";
        var declined = decision === "deny" || decision === "cancel";
        if (vibeDetail && declined) {
          swapToOutcome(card, decision, true);
          var declinedNote = t("chat-consent-vibe-declined",
            "Declined — no run was started for this project.");
          var note = document.createElement("div");
          note.className = "gb-consent-outcome-text";
          note.textContent = declinedNote;
          card.appendChild(note);
          lastConsentRequest = null;
          appendChatNotice(declinedNote, true);
          return;
        }
        swapToOutcome(card, decision, true);
        if (vibeDetail) {
          startVibeRunAfterConsent(card, currentRequest, vibeDetail);
          lastConsentRequest = null;
          return;
        }
        if (decision === "cancel") {
          lastConsentRequest = null;
          try { if (window.addMessage) window.addMessage("bot", t("status-cancelled", "Cancelled")); } catch (e) {}
        } else if (decision === "confirm") {
          if (typeof window.sendMessage === "function") setTimeout(function () {
            try { window.sendMessage("Confirmed. Continue and run the previously requested command now with the same parameters."); } catch (e) {}
          }, 200);
        } else {
          resumeAfterGrant(decision);
        }
      })
      .catch(function () {
        card.dataset.resolving = "0";
        swapToOutcome(card, decision, false);
        if (vibeDetail) {
          var note = document.createElement("div");
          note.className = "gb-consent-outcome-text";
          note.textContent = t("chat-consent-vibe-not-approved",
            "This request could not be approved (it may have expired). No run was started.");
          card.appendChild(note);
        }
      });
  }
  window.GBRenderConsentCard = function (msgEl, req) {
    if (!msgEl || !req || !req.request_id) return;
    var pane = document.getElementById("messages");
    if (pane && pane.querySelector('.gb-consent-card[data-request-id="' + req.request_id + '"]')) {
      return;
    }
    if (msgEl.querySelector(".gb-consent-card")) return;
    msgEl.appendChild(buildCard(req));
  };
  function appendStandaloneCard(req) {
    var pane = document.getElementById("messages");
    if (!pane) return;
    if (pane.querySelector('.gb-consent-card[data-request-id="' + req.request_id + '"]')) {
      return;
    }
    var wrap = document.createElement("div");
    wrap.className = "message bot";
    wrap.setAttribute("data-gb-consent-revived", "1");
    wrap.innerHTML = '<div class="message-content bot-message"></div>';
    wrap.querySelector(".message-content").appendChild(buildCard(req));
    pane.appendChild(wrap);
  }
  function featureCompiled(name) {
    var cfg = window.productConfig;
    if (!cfg || !Array.isArray(cfg.compiled_features)) return null;
    return cfg.compiled_features.indexOf(name) !== -1;
  }
  function revivePending() {
    if (featureCompiled("consent") === false) {
      window.__gbConsentApiAvailable = false;
      return;
    }
    fetch("/api/consent/pending", { headers: authHeaders() })
      .then(function (r) {
        if (r.status === 404) {
          window.__gbConsentApiAvailable = false;
          return null;
        }
        return r.ok ? r.json() : null;
      })
      .then(function (d) {
        if (!d) return;
        var items = Array.isArray(d) ? d : (d.items || d.requests || d.pending || []);
        items.forEach(function (req) {
          if (req && req.request_id) appendStandaloneCard(req);
        });
      })
      .catch(function () {   });
  }
  var MARKER = "GB-CONSENT-REQUEST:";

  function decodeMarker(content) {
    if (typeof content !== "string") return null;
    var idx = content.indexOf(MARKER);
    if (idx === -1) return null;
    try {
      var b64 = content.slice(idx + MARKER.length).trim();
      var std = b64.replace(/-/g, "+").replace(/_/g, "/");
      while (std.length % 4 !== 0) std += "=";
      var bin = atob(std);
      var json = decodeURIComponent(
        Array.prototype.map.call(bin, function (c) {
          return "%" + ("00" + c.charCodeAt(0).toString(16)).slice(-2);
        }).join("")
      );
      var req = JSON.parse(json);
      return req && req.request_id ? req : null;
    } catch (e) {
      return null;
    }
  }

  var MARKER_RE = /GB-CONSENT-REQUEST:[A-Za-z0-9+/=_-]+/g;

  window.GBConsentExtract = decodeMarker;
  window.GBConsentStrip = function (content) {
    if (typeof content !== "string") return content;
    return content
      .replace(MARKER_RE, "")
      .replace(/[ \t]+$/gm, "")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  };

  function installHook() {
    if (typeof window.addMessage !== "function" || window.addMessage.__gbConsentHooked) {
      return;
    }
    var orig = window.addMessage;
    var wrapped = function (sender) {
      var result = orig.apply(this, arguments);
      try {
        var req = sender === "bot" ? lastConsentRequest : null;
        if (!req && arguments.length > 1) {
          req = decodeMarker(arguments[1]);
        }
        if (sender === "bot" && !req && typeof arguments[1] === "string") {
          var cleaned = window.GBConsentStrip(arguments[1]);
          if (cleaned !== arguments[1]) arguments[1] = cleaned;
        }
        if (sender === "bot" && req) {
          var pane = (window.ChatState && ChatState.appendTarget) || document.getElementById("messages");
          var lastMsgEl = pane ? pane.lastElementChild : null;
          if (lastMsgEl && lastMsgEl.classList && lastMsgEl.classList.contains("bot")) {
            var body = lastMsgEl.querySelector(".message-content");
            if (body) {
              var lead = typeof arguments[1] === "string"
                ? window.GBConsentStrip(arguments[1])
                : "";
              body.innerHTML = lead
                ? '<div class="gb-message-text">' + escapeHtml(lead) + "</div>"
                : "";
              body.appendChild(buildCard(req));
            } else {
              window.GBRenderConsentCard(lastMsgEl, req);
            }
          }
          lastConsentRequest = null;
        }
      } catch (e) {   }
      return result;
    };
    wrapped.__gbConsentHooked = true;
    window.addMessage = wrapped;
  }

  function installHookWhenReady(attempt) {
    var tries = attempt || 0;
    if (typeof window.addMessage === "function") {
      installHook();
      return;
    }
    if (tries >= 60) {
      return;
    }
    setTimeout(function () { installHookWhenReady(tries + 1); }, 250);
  }

  document.addEventListener("click", function (event) {
    var link = event.target && event.target.closest ? event.target.closest("[data-gb-open-vibe-run]") : null;
    if (!link) return;
    event.preventDefault();
    var runId = link.getAttribute("data-gb-open-vibe-run");
    if (runId) openRunLogger(link, runId);
  });

  installHook();
  installHookWhenReady(0);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { installHookWhenReady(0); });
  }

  function renderMessageMarker(msgEl) {
    if (!msgEl || msgEl.dataset.gbConsentDone === "1") return;
    var body = msgEl.querySelector(".message-content") || msgEl;
    var text = body.textContent || "";
    if (text.indexOf(MARKER) === -1) return;
    msgEl.dataset.gbConsentDone = "1";
    var req = decodeMarker(text);
    var lead = window.GBConsentStrip(text);
    body.innerHTML = lead ? '<div class="gb-message-text">' + escapeHtml(lead) + "</div>" : "";
    if (req) body.appendChild(buildCard(req));
  }

  function sweepConsentMarkers() {
    var nodes = document.querySelectorAll("#messages .message, .chat-messages .message");
    for (var i = 0; i < nodes.length; i++) renderMessageMarker(nodes[i]);
  }

  function observeConsentMarkers() {
    sweepConsentMarkers();
    if (typeof window.MutationObserver !== "function") return;
    var scheduled = null;
    var observer = new MutationObserver(function () {
      if (scheduled) return;
      scheduled = setTimeout(function () {
        scheduled = null;
        sweepConsentMarkers();
      }, 120);
    });
    observer.observe(document.body, { childList: true, subtree: true });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () {
      observeConsentMarkers();
      setTimeout(revivePending, 600);
    });
  } else {
    observeConsentMarkers();
    setTimeout(revivePending, 600);
  }
})();
