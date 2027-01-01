"use strict";
(function () {
  var MARKER = "GB-VIBE-RUN:";
  var MARKER_RE = /GB-VIBE-RUN:[A-Za-z0-9-]+/g;
  var U = window.GBConsentUi || {};
  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text && params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]))
          .split("{$" + name + "}").join(String(params[name]))
          .split("{ $" + name + " }").join(String(params[name]));
      });
    }
    return text;
  }
  function authHeaders() {
    return typeof U.authHeaders === "function" ? U.authHeaders({}) : {};
  }
  function swapOutcome(card, decision, ok) {
    if (typeof U.swapOutcome === "function") U.swapOutcome(card, decision, ok);
    else if (card) card.classList.add("resolved", ok ? "granted" : "failed");
  }
  function chatNotice(text) {
    try {
      if (typeof window.addMessage === "function") {
        window.addMessage("system", text);
        return;
      }
      if (typeof window.addAssistantMessage === "function") window.addAssistantMessage(text);
    } catch (e) { /* UI notice is best effort */ }
  }
  function vibeRunDetail(req) {
    if (!req || !req.detail || typeof req.detail !== "object") return null;
    var resume = req.detail.resume;
    if (!resume || resume.kind !== "vibe_run") return null;
    var params = req.detail.params && typeof req.detail.params === "object" ? req.detail.params : {};
    return {
      projectId: String(req.detail.project_id || params.project_id || ""),
      projectName: String(req.detail.project_name || params.project_name || ""),
      intent: String(req.detail.intent || params.intent || "")
    };
  }
  function currentVibeProjectId() {
    if (typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
      return String(window.currentProjectId);
    }
    try {
      return String(sessionStorage.getItem("gb-vibe-project-id") ||
        localStorage.getItem("gb-vibe-project-id") || "");
    } catch (e) {
      return "";
    }
  }
  function activeChatOrigin() {
    var mc = window.GBMultiChat;
    var tabId = mc && mc.activeId ? String(mc.activeId) : "";
    var tab = tabId && mc.tabs ? mc.tabs[tabId] : null;
    var sessionId = tab && tab.sessionId
      ? String(tab.sessionId)
      : (window.ChatState && window.ChatState.currentSessionId
        ? String(window.ChatState.currentSessionId) : "");
    if (!tabId && window.GBTabs && window.GBTabs.state) {
      tabId = String(window.GBTabs.state.activeTabId || "");
    }
    if (!tabId && sessionId) tabId = "stock";
    return { tabId: tabId, sessionId: sessionId };
  }
  function bindRequest(card, req, messageEl) {
    if (!card || !req) return;
    var mc = window.GBMultiChat;
    var requestedSession = typeof req.thread_id === "string" ? req.thread_id : "";
    var pane = messageEl && typeof messageEl.closest === "function"
      ? messageEl.closest(".chat-pane") : null;
    var tabId = pane && pane.__mcTabId ? String(pane.__mcTabId) : "";
    var sessionId = "";
    if (requestedSession) {
      if (mc && mc.tabs) {
        Object.keys(mc.tabs).some(function (id) {
          var tab = mc.tabs[id];
          if (tab && String(tab.sessionId || "") === requestedSession) {
            tabId = id;
            sessionId = requestedSession;
            return true;
          }
          return false;
        });
      } else {
        sessionId = requestedSession;
      }
    } else if (tabId && mc && mc.tabs && mc.tabs[tabId]) {
      sessionId = String(mc.tabs[tabId].sessionId || "");
    } else {
      var current = activeChatOrigin();
      tabId = current.tabId;
      sessionId = current.sessionId;
    }
    var detail = vibeRunDetail(req);
    card._gbVibeOrigin = {
      tabId: tabId,
      sessionId: sessionId,
      projectId: detail ? detail.projectId : ""
    };
  }
  function originStillActive(card, detail) {
    var origin = card && card._gbVibeOrigin;
    if (!origin || !origin.tabId || !origin.sessionId || origin.projectId !== detail.projectId) return false;
    var current = activeChatOrigin();
    if (current.tabId !== origin.tabId || current.sessionId !== origin.sessionId) return false;
    if (window.ChatState && window.ChatState.currentSessionId &&
        String(window.ChatState.currentSessionId) !== origin.sessionId) return false;
    var mc = window.GBMultiChat;
    if (mc && mc.tabs) {
      var tab = mc.tabs[origin.tabId];
      if (!tab || String(tab.sessionId || "") !== origin.sessionId) return false;
    }
    return true;
  }
  function appendNote(card, text) {
    if (!card) return;
    var note = document.createElement("div");
    note.className = "gb-consent-outcome-text";
    note.setAttribute("role", "status");
    note.setAttribute("aria-live", "polite");
    note.textContent = text;
    card.appendChild(note);
  }
  function failReviewed(card, decision, text) {
    swapOutcome(card, decision || "allow_once", false);
    appendNote(card, text);
    chatNotice(text);
  }
  function onDeclined(card) {
    var text = t("chat-consent-vibe-declined",
      "Declined — no run was started for this project.");
    appendNote(card, text);
    chatNotice(text);
  }
  function onFailed(card, error) {
    var expired = error && String(error.message || "").toLowerCase().indexOf("expired") !== -1;
    var text = expired
      ? t("chat-consent-vibe-expired",
          "This consent request expired, so no run was started. Ask again to retry.")
      : t("chat-consent-vibe-not-approved",
          "This request could not be approved (it may have expired). No run was started.");
    appendNote(card, text);
    chatNotice(text);
  }
  function canResume(card, req, decision) {
    var detail = vibeRunDetail(req);
    if (!detail) return false;
    var params = req.detail.params || {};
    if (!detail.projectId.trim() ||
        (params.project_id != null && params.project_id !== detail.projectId) ||
        (params.intent != null && params.intent !== detail.intent)) {
      failReviewed(card, decision, t("chat-consent-vibe-not-approved",
        "This request could not be approved (it may have expired). No run was started."));
      return false;
    }
    if (currentVibeProjectId() !== detail.projectId) {
      var changed = t("chat-consent-vibe-project-changed",
        "The selected project changed after review, so no run was started.");
      failReviewed(card, decision, changed);
      return false;
    }
    if (!originStillActive(card, detail)) {
      failReviewed(card, decision, t("chat-consent-vibe-not-approved",
        "This request could not be approved (it may have expired). No run was started."));
      return false;
    }
    if (!detail.intent.trim()) {
      var missing = t("chat-consent-vibe-missing-intent",
        "The reviewed request is missing its intent, so no run was started.");
      failReviewed(card, decision, missing);
      return false;
    }
    if (typeof window.sendMessage !== "function") {
      var unavailable = t("chat-consent-vibe-chat-unavailable",
        "Chat is not available to confirm the run, so no run was started.");
      failReviewed(card, decision, unavailable);
      return false;
    }
    return true;
  }
  function onApproved(card, req, decision) {
    if (!card || card.dataset.vibeRunDispatched === "1" || !canResume(card, req, decision)) return;
    var detail = vibeRunDetail(req);
    card.dataset.vibeRunDispatched = "1";
    card.dataset.vibeProjectId = detail.projectId;
    card.dataset.vibeIntent = detail.intent;
    var extra = {
      project_context: { project_id: detail.projectId, project_name: detail.projectName },
      project_id: detail.projectId,
      project_name: detail.projectName
    };
    try {
      window.sendMessage(detail.intent, extra);
    } catch (e) {
      card.dataset.vibeRunDispatched = "0";
      var failed = t("chat-consent-vibe-not-approved",
        "This request could not be approved (it may have expired). No run was started.");
      failReviewed(card, decision, failed);
    }
  }
  var loggerRequest = 0;
  function openRunLogger(runId) {
    var id = String(runId || "");
    if (!id) return;
    var request = ++loggerRequest;
    if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
      window.VibeWindows.openRunDock();
      focusRunLoggerWhenReady(id, 0, request);
      return;
    }
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink("vibe", { run_id: id });
      return;
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink("vibe", { run_id: id });
      return;
    }
    if (window.VibeRun && typeof window.VibeRun.focus === "function") {
      window.VibeRun.focus(id);
      return;
    }
    try {
      window.location.href = "/suite/desktop.html?app=vibe&run_id=" + encodeURIComponent(id);
    } catch (e) {
      document.dispatchEvent(new CustomEvent("gb:vibe-run", { detail: { run_id: id } }));
    }
  }
  function focusRunLoggerWhenReady(runId, attempt, request) {
    if (request !== loggerRequest) return;
    // Opening the dock loads its partial asynchronously. Focusing before it is
    // mounted lets the old run remain selected in the shared Vibe state.
    if (document.getElementById("vibeRunDock")) {
      if (window.VibeRun && typeof window.VibeRun.focus === "function") {
        window.VibeRun.focus(runId);
      } else {
        document.dispatchEvent(new CustomEvent("gb:vibe-run", { detail: { run_id: runId } }));
      }
      return;
    }
    if (attempt >= 40) {
      document.dispatchEvent(new CustomEvent("gb:vibe-run", { detail: { run_id: runId } }));
      return;
    }
    setTimeout(function () { focusRunLoggerWhenReady(runId, attempt + 1, request); }, 50);
  }
  function observeVibeRun(runId, container) {
    var statusEl = container && container.querySelector(".gb-consent-vibe-run-status");
    var attempts = 0;
    function paint(key, fallback, stateName) {
      if (!statusEl) return;
      statusEl.textContent = t(key, fallback, { id: runId });
      statusEl.dataset.state = stateName || "";
    }
    function schedule(ms) {
      setTimeout(poll, ms);
    }
    function poll() {
      if (!statusEl || !statusEl.isConnected) return;
      if (attempts >= 900) {
        paint("chat-consent-vibe-run-stale",
          "Run #{id} — status unavailable, open Run Logger", "stale");
        return;
      }
      attempts += 1;
      fetch("/api/vibe/run/" + encodeURIComponent(runId), {
        credentials: "same-origin",
        cache: "no-store",
        headers: authHeaders()
      }).then(function (r) {
        if (!r.ok) {
          var httpError = new Error("HTTP " + r.status);
          httpError.status = r.status;
          throw httpError;
        }
        return r.json();
      }).then(function (data) {
        if (!data || data.success === false || !data.run_id || String(data.run_id) !== String(runId)) {
          var mismatch = new Error("run id mismatch");
          mismatch.status = 409;
          throw mismatch;
        }
        var s = String((data && data.state) || "").toLowerCase();
        if (s === "pending" || s === "queued") {
          paint("chat-consent-vibe-run-queued", "Run #{id} — queued", "queued");
        } else if (s === "awaiting_approval") {
          paint("chat-consent-vibe-run-waiting", "Run #{id} — waiting for consent", "waiting");
        } else if (s === "running") {
          paint("chat-consent-vibe-run-running", "Run #{id} — running", "running");
        } else if (s === "completed") {
          paint("chat-consent-vibe-run-completed", "Run #{id} — finished", "completed");
          return;
        } else if (s === "failed") {
          paint("chat-consent-vibe-run-failed", "Run #{id} — failed", "failed");
          return;
        } else if (s === "cancelled") {
          paint("chat-consent-vibe-run-cancelled", "Run #{id} — cancelled", "cancelled");
          return;
        } else {
          paint("chat-consent-vibe-run-unknown",
            "Run #{id} — status unavailable, open Run Logger", "stale");
          schedule(3000);
          return;
        }
        schedule(2000);
      }).catch(function (error) {
        paint("chat-consent-vibe-run-stale",
          "Run #{id} — status unavailable, open Run Logger", "stale");
        var status = Number(error && error.status) || 0;
        var message = String((error && error.message) || "").toLowerCase();
        if (status === 404 || status === 410 || /expired|not found/.test(message)) return;
        schedule(3000);
      });
    }
    paint("chat-consent-vibe-run-checking", "Run #{id} — checking status…", "checking");
    schedule(800);
  }
  function showVibeRunStarted(container, runId) {
    if (!container) return;
    var previous = container.querySelector(".gb-consent-vibe-run");
    if (previous) previous.remove();
    var box = document.createElement("div");
    box.className = "gb-consent-vibe-run";
    box.setAttribute("data-run-id", String(runId));
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    var status = document.createElement("span");
    status.className = "gb-consent-vibe-run-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.textContent = t("chat-consent-vibe-run-checking",
      "Run #{id} — checking status…", { id: runId });
    var link = document.createElement("a");
    link.href = "#run-" + runId;
    link.className = "gb-consent-vibe-run-link";
    link.setAttribute("data-gb-open-vibe-run", String(runId));
    link.textContent = t("chat-consent-open-run-logger", "Open Run Logger");
    box.appendChild(status);
    box.appendChild(document.createTextNode(" "));
    box.appendChild(link);
    container.appendChild(box);
    observeVibeRun(runId, box);
  }
  function lastDispatchedCard() {
    var cards = document.querySelectorAll(".gb-consent-card");
    for (var i = cards.length - 1; i >= 0; i -= 1) {
      var card = cards[i];
      if (card.dataset && card.dataset.vibeRunDispatched === "1" &&
          card.dataset.vibeRunStarted !== "1") {
        return card;
      }
    }
    return null;
  }
  function stripMarker(text) {
    return String(text || "").replace(MARKER_RE, "")
      .replace(/[ \t]+$/gm, "").replace(/\n{3,}/g, "\n\n").trim();
  }
  function extractRunId(text) {
    var idx = String(text || "").indexOf(MARKER);
    if (idx === -1) return "";
    var rest = String(text).slice(idx + MARKER.length);
    var match = rest.match(/^[A-Za-z0-9-]+/);
    return match ? match[0] : "";
  }
  function renderRunMarker(msgEl) {
    if (!msgEl || msgEl.dataset.gbVibeRunDone === "1") return;
    var body = msgEl.querySelector(".message-content") || msgEl;
    var text = body.textContent || "";
    var runId = extractRunId(text);
    if (!runId) return;
    msgEl.dataset.gbVibeRunDone = "1";
    var lead = stripMarker(text);
    while (body.firstChild) body.removeChild(body.firstChild);
    if (lead) {
      var leadEl = document.createElement("div");
      leadEl.className = "gb-message-text";
      leadEl.textContent = lead;
      body.appendChild(leadEl);
    }
    var target = lastDispatchedCard();
    if (target) {
      target.dataset.vibeRunStarted = "1";
      showVibeRunStarted(target, runId);
    } else {
      showVibeRunStarted(body, runId);
    }
  }
  function sweepRunMarkers() {
    var nodes = document.querySelectorAll("#messages .message.bot, .chat-messages .message.bot");
    for (var i = 0; i < nodes.length; i += 1) renderRunMarker(nodes[i]);
  }
  function observeRunMarkers() {
    sweepRunMarkers();
    if (typeof window.MutationObserver !== "function") return;
    var scheduled = null;
    var observer = new MutationObserver(function () {
      if (scheduled) return;
      scheduled = setTimeout(function () {
        scheduled = null;
        sweepRunMarkers();
      }, 120);
    });
    observer.observe(document.body, { childList: true, subtree: true });
  }
  document.addEventListener("click", function (event) {
    var link = event.target && event.target.closest
      ? event.target.closest("[data-gb-open-vibe-run]") : null;
    if (!link) return;
    event.preventDefault();
    openRunLogger(link.getAttribute("data-gb-open-vibe-run"));
  });
  window.GBConsentVibe = {
    detail: vibeRunDetail,
    bindRequest: bindRequest,
    canResume: canResume,
    onApproved: onApproved,
    onDeclined: onDeclined,
    onFailed: onFailed,
    openRunLogger: openRunLogger
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", observeRunMarkers);
  } else {
    observeRunMarkers();
  }
})();
