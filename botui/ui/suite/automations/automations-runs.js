"use strict";
/*
 * #3489 — preview one run and retry only the failed step.
 *
 * The run history opens beside the board. Selecting a run highlights its path
 * with durations, skipped steps and a redacted error. Preview is local only:
 * it sends nothing and records no external action. Targeted retry posts to
 * POST /api/automations/runs/:id/retry only for failed/time-out runs with a
 * failed step; the server is idempotent per parent run and never replays
 * completed steps or notifications. The client guard prevents double clicks.
 */
(function (window, document) {
  var SELECTED_KEY = "gb-automations-run";
  var STATE = { runId: "", run: null, preview: false, bound: false, notice: "", lastFocus: null, retryInFlight: {} };

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function panel() {
    return document.getElementById("auto-run-inspector");
  }

  // `automations-state.js` declares `const AutoState` (a global lexical
  // binding, not a `window` property). Read it directly and keep the window
  // fallback for embeddings/tests that expose it there.
  function autoState() {
    if (typeof AutoState !== "undefined" && AutoState) return AutoState;
    return (window && window.AutoState) || {};
  }

  function allRuns() {
    var out = [];
    var map = autoState().runs || {};
    Object.keys(map).forEach(function (key) {
      (map[key] || []).forEach(function (run) { if (run && run.id) out.push(run); });
    });
    return out;
  }

  function findRun(runId) {
    var runs = allRuns();
    for (var i = 0; i < runs.length; i++) if (String(runs[i].id) === String(runId)) return runs[i];
    return null;
  }

  function scheduleFor(run) {
    var schedules = autoState().schedules || [];
    for (var i = 0; i < schedules.length; i++) {
      if (String(schedules[i].id) === String(run && run.schedule_id)) return schedules[i];
    }
    return null;
  }

  function redact(value) {
    var text = String(value || "");
    text = text.replace(/(bearer\s+)[A-Za-z0-9._\-]+/gi, "$1[redacted]");
    text = text.replace(/(api[_-]?key|access[_-]?key|token|secret|password)\s*[:=]\s*\S+/gi, "$1=[redacted]");
    text = text.replace(/[A-Za-z0-9+/_\-]{48,}={0,2}/g, "[redacted]");
    text = text.replace(/[^\s@]+@[^\s@]+\.[^\s@]+/g, "[redacted-email]");
    if (text.length > 320) text = text.slice(0, 317) + "…";
    return text;
  }

  function asArray(value, key) {
    if (Array.isArray(value)) return value;
    if (value && Array.isArray(value[key])) return value[key];
    return [];
  }

  function planOf(run) {
    return asArray(run && run.plan, "steps");
  }

  function outcomesOf(run) {
    return asArray(run && run.steps, "steps");
  }

  function skipped(outcome) {
    return Boolean(outcome && outcome.ok === false && /skip/i.test(String(outcome.error || "")));
  }

  function pathNodes(run) {
    var plan = planOf(run);
    var outcomes = outcomesOf(run);
    var byId = {};
    outcomes.forEach(function (outcome) { if (outcome && outcome.id) byId[String(outcome.id)] = outcome; });
    var nodes = plan.map(function (step) {
      var outcome = byId[String(step.id)] || null;
      var status = outcome
        ? (outcome.ok ? "ok" : (skipped(outcome) ? "skipped" : "error"))
        : "pending";
      return {
        id: String(step.id || step.name || ""),
        name: step.name || step.id || t("automations-step", "Step"),
        kind: step.kind || outcome && outcome.kind || "",
        status: status,
        duration: outcome ? outcome.vm_seconds : null,
        tokensIn: outcome ? outcome.tokens_in : null,
        tokensOut: outcome ? outcome.tokens_out : null,
        error: outcome ? redact(outcome.error) : "",
        tool: step.tool || ""
      };
    });
    if (!nodes.length) {
      return outcomes.map(function (outcome) {
        return {
          id: String(outcome.id || outcome.name || ""),
          name: outcome.name || outcome.id || t("automations-step", "Step"),
          kind: outcome.kind || "",
          status: outcome.ok ? "ok" : (skipped(outcome) ? "skipped" : "error"),
          duration: outcome.vm_seconds,
          tokensIn: outcome.tokens_in,
          tokensOut: outcome.tokens_out,
          error: redact(outcome.error),
          tool: ""
        };
      });
    }
    return nodes;
  }

  function nodeStatusLabel(status) {
    if (status === "ok") return t("automations-run-status-ok", "Completed");
    if (status === "error") return t("automations-run-status-error", "Failed");
    if (status === "skipped") return t("automations-run-skipped", "Skipped");
    return t("automations-run-status-pending", "Pending");
  }

  function duration(started, finished) {
    if (!started) return "";
    var end = finished ? new Date(finished) : new Date();
    var start = new Date(started);
    if (isNaN(start.getTime()) || isNaN(end.getTime())) return "";
    var secs = Math.max(0, Math.round((end - start) / 1000));
    if (secs < 60) return secs + "s";
    var m = Math.floor(secs / 60);
    if (m < 60) return m + "m " + (secs % 60) + "s";
    return Math.floor(m / 60) + "h " + (m % 60) + "m";
  }

  function fmtSeconds(value) {
    if (value == null || isNaN(Number(value))) return "";
    var secs = Math.max(0, Math.round(Number(value)));
    if (secs < 60) return secs + "s";
    var m = Math.floor(secs / 60);
    return m + "m " + (secs % 60) + "s";
  }

  function sideEffects(run) {
    var seen = {};
    var out = [];
    pathNodes(run).forEach(function (node) {
      if (node.kind !== "tool" && node.kind !== "deliver") return;
      var label = node.tool || node.name;
      if (!label || seen[label]) return;
      seen[label] = true;
      out.push(label);
    });
    return out;
  }

  function hasFailed(nodes) {
    return nodes.some(function (node) { return node.status === "error"; });
  }

  function render() {
    var host = panel();
    if (!host) return;
    if (!STATE.run) {
      host.hidden = true;
      host.innerHTML = "";
      return;
    }
    var run = STATE.run;
    var nodes = pathNodes(run);
    var schedule = scheduleFor(run);
    var effects = sideEffects(run);
    var status = String(run.status || "queued");
    var html = '<header class="auto-run-inspector-head">' +
      '<div class="auto-run-inspector-heading">' +
      '<h3 class="auto-run-inspector-title" id="auto-run-inspector-title">' +
      esc(schedule ? schedule.title : t("automations-run-title", "Run")) + "</h3>" +
      '<span class="auto-run-badge ' + esc(status) + '">' + esc(status) + "</span>" +
      '<span class="auto-run-inspector-duration">' + esc(duration(run.started_at, run.finished_at)) + "</span>" +
      "</div>" +
      '<button type="button" class="auto-link-btn" data-auto-run-close="1" aria-label="' +
      esc(t("automations-run-close", "Close run history")) + '">&times;</button>' +
      "</header>";
    html += '<div class="auto-run-inspector-meta">' +
      '<span>' + esc(t("automations-run-trigger", "Trigger")) + ": " + esc(run.trigger_kind || "—") + "</span>" +
      '<span>' + esc(t("automations-run-started", "Started")) + ": " + esc(run.started_at || "—") + "</span>" +
      '<span>' + esc(t("automations-run-finished", "Finished")) + ": " + esc(run.finished_at || "—") + "</span>" +
      "</div>";
    if (STATE.preview) {
      html += '<p class="auto-run-preview-note" role="status">' +
        esc(t("automations-preview-note", "Preview only. Nothing is sent or executed.")) + "</p>";
    }
    if (run.error) {
      html += '<details class="auto-run-node-error"><summary>' +
        esc(t("automations-run-error", "Error")) + "</summary><p>" + esc(redact(run.error)) + "</p></details>";
    }
    html += '<h4 class="auto-run-section-title">' + esc(t("automations-run-path", "Run path")) + "</h4>";
    if (!nodes.length) {
      html += '<p class="auto-run-empty">' + esc(t("automations-run-no-path", "No steps recorded for this run.")) + "</p>";
    } else {
      html += '<ol class="auto-run-path">' + nodes.map(function (node) {
        var dur = node.duration != null ? '<span class="auto-run-node-time">' + esc(fmtSeconds(node.duration)) + "</span>" : "";
        var tokens = (node.tokensIn != null || node.tokensOut != null)
          ? '<span class="auto-run-node-tokens">' + esc((node.tokensIn || 0) + "/" + (node.tokensOut || 0)) + "</span>" : "";
        var detail = node.error ? '<details class="auto-run-node-error"><summary>' +
          esc(t("automations-run-error", "Error")) + "</summary><p>" + esc(node.error) + "</p></details>" : "";
        return '<li class="auto-run-node ' + esc(node.status) + '" data-auto-run-node="' + esc(node.id) + '" tabindex="0">' +
          '<span class="auto-run-node-mark" aria-hidden="true"></span>' +
          '<div class="auto-run-node-body"><div class="auto-run-node-head">' +
          '<span class="auto-run-node-name">' + esc(node.name) + "</span>" +
          '<span class="auto-run-node-status">' + esc(nodeStatusLabel(node.status)) + "</span>" +
          dur + tokens + "</div>" + detail + "</div></li>";
      }).join("") + "</ol>";
    }
    html += '<h4 class="auto-run-section-title">' + esc(t("automations-preview-side-effects", "Side effects that would repeat")) + "</h4>";
    html += effects.length
      ? '<ul class="auto-run-effects">' + effects.map(function (name) {
          return "<li>" + esc(name) + "</li>";
        }).join("") + "</ul>"
      : '<p class="auto-run-empty">' + esc(t("automations-preview-no-side-effects", "No side effects would repeat.")) + "</p>";
    html += '<div class="auto-run-inspector-actions">' +
      '<button type="button" class="auto-btn small ghost" data-auto-run-preview="1">' +
      esc(t("automations-preview-run", "Preview this run")) + "</button>" +
      (hasFailed(nodes)
        ? '<button type="button" class="auto-btn small ghost" data-auto-run-ask="1">' +
          esc(t("automations-explain-failed", "Explain this failed step")) + "</button>"
        : "") +
      "</div>";
    var retryable = !STATE.preview && hasFailed(nodes) &&
      (status === "failed" || status === "timeout");
    if (retryable) {
      var inFlight = Boolean(STATE.retryInFlight[run.id]);
      html += '<button type="button" class="auto-btn small" data-auto-run-retry="1"' +
        (inFlight ? ' disabled aria-disabled="true"' : "") +
        ' title="' + esc(t("automations-retry-hint", "Only the failed step runs again. Completed steps and notifications are not repeated.")) + '">' +
        esc(t("automations-retry-step", "Retry failed step")) + "</button>";
      html += '<p class="auto-run-retry-note" role="status" aria-live="polite">' +
        esc(inFlight
          ? t("automations-retry-running", "A retry is already running.")
          : t("automations-retry-hint", "Only the failed step runs again. Completed steps and notifications are not repeated.")) + "</p>";
    } else {
      html += '<button type="button" class="auto-btn small" data-auto-run-retry="1" disabled aria-disabled="true" ' +
        'title="' + esc(t("automations-retry-unsupported", "Targeted retry is not available for this run. Run the workflow again after reviewing the side effects.")) + '">' +
        esc(t("automations-retry-step", "Retry failed step")) + "</button>";
      html += '<p class="auto-run-retry-note" role="status" aria-live="polite">' +
        esc(t("automations-retry-unsupported", "Targeted retry is not available for this run. Run the workflow again after reviewing the side effects.")) + "</p>";
    }
    html += '<p class="auto-run-inspector-status" role="status" aria-live="polite">' +
      esc(STATE.notice || "") + "</p>";
    host.innerHTML = html;
    host.hidden = false;
  }

  function show(runId, options) {
    var run = findRun(runId);
    var opts = options || {};
    if (!run) {
      STATE.run = null;
      STATE.preview = false;
      STATE.runId = String(runId || "");
      var host = panel();
      if (host) {
        host.hidden = false;
        host.innerHTML = '<div class="auto-run-inspector-head"><h3 id="auto-run-inspector-title">' +
          esc(t("automations-run-title", "Run")) + '</h3><button type="button" class="auto-link-btn" ' +
          'data-auto-run-close="1" aria-label="' + esc(t("automations-run-close", "Close run history")) + '">&times;</button></div>' +
          '<p class="auto-run-empty" role="status">' + esc(t("automations-run-unavailable", "This run is no longer available.")) + "</p>";
      }
      return;
    }
    STATE.run = run;
    STATE.runId = String(run.id);
    STATE.preview = opts.preview === true;
    STATE.notice = "";
    STATE.lastFocus = document.activeElement;
    try { sessionStorage.setItem(SELECTED_KEY, STATE.runId); } catch (error) { /* private mode */ }
    render();
    var close = panel() && panel().querySelector("[data-auto-run-close]");
    if (close) close.focus();
    document.querySelectorAll(".auto-run-card").forEach(function (card) {
      card.classList.toggle("selected", card.getAttribute("data-run-id") === String(run.id));
    });
  }

  function close() {
    STATE.runId = "";
    STATE.run = null;
    STATE.preview = false;
    var host = panel();
    if (host) { host.hidden = true; host.innerHTML = ""; }
    try { sessionStorage.removeItem(SELECTED_KEY); } catch (error) { /* private mode */ }
    document.querySelectorAll(".auto-run-card.selected").forEach(function (card) { card.classList.remove("selected"); });
    if (STATE.lastFocus && STATE.lastFocus.isConnected && typeof STATE.lastFocus.focus === "function") {
      STATE.lastFocus.focus();
    }
  }

  function refresh() {
    if (!STATE.runId) return;
    var run = findRun(STATE.runId);
    if (!run) { show(STATE.runId, { preview: STATE.preview }); return; }
    STATE.run = run;
    render();
  }

  function askAbout() {
    var run = STATE.run;
    if (!run || !window.GBEntityChat) return;
    var failed = pathNodes(run).filter(function (node) { return node.status === "error"; })[0];
    var stepId = failed ? failed.id : "";
    var context = t("automations-run-ask-context", "Run {run}, step {step}", {
      run: String(run.id).slice(0, 8), step: stepId || "—"
    });
    try {
      sessionStorage.setItem("gb-chat-return-context", JSON.stringify({
        app: "automations", params: { run: run.id, step: stepId }, label: context
      }));
    } catch (error) { /* private mode */ }
    var result = window.GBEntityChat.handoff("automations", context,
      t("automations-explain-failed", "Explain this failed step"), {
        checkAccess: function () { return Boolean(STATE.run && findRun(STATE.run.id)); }
      });
    if (result && !result.ok && panel()) {
      var status = panel().querySelector(".auto-run-inspector-status");
      if (status) status.textContent = result.reason || "";
    }
  }

  function retryRun(runId) {
    var run = STATE.run;
    var id = runId || (run && run.id);
    if (!id || !run) return Promise.resolve(null);
    if (STATE.retryInFlight[id]) {
      STATE.notice = t("automations-retry-running", "A retry is already running.");
      render();
      return Promise.resolve(null);
    }
    STATE.retryInFlight[id] = true;
    STATE.notice = t("automations-retry-running", "A retry is already running.");
    render();
    var api = typeof autoApi === "function" ? autoApi
      : (window && typeof window.autoApi === "function" ? window.autoApi : null);
    if (!api) {
      delete STATE.retryInFlight[id];
      STATE.notice = t("automations-retry-failed", "Retry failed: {error}", { error: "Automations API unavailable" });
      render();
      return Promise.resolve(null);
    }
    return api("/api/automations/runs/" + encodeURIComponent(id) + "/retry", {
      method: "POST",
      body: "{}"
    }).then(function (data) {
      STATE.notice = data && data.idempotent
        ? t("automations-retry-running", "A retry is already running.")
        : t("automations-retry-started", "Retrying the failed step. Completed steps are not repeated.");
      var reload = typeof loadRuns === "function" ? loadRuns
        : (window && typeof window.loadRuns === "function" ? window.loadRuns : null);
      if (reload) {
        try {
          var result = reload();
          if (result && typeof result.then === "function") return result;
        } catch (error) { /* keep the retry acknowledgement */ }
      }
      return null;
    }).catch(function (error) {
      var code = error && error.status;
      if (code === 401 || code === 403) {
        STATE.notice = t("automations-retry-denied", "You do not have permission to retry this run.");
      } else if (code === 404) {
        STATE.notice = t("automations-not-found", "This automation item is no longer available.");
      } else if (code === 409) {
        STATE.notice = t("automations-retry-not-failed", "This run has no failed step to retry.");
      } else {
        STATE.notice = t("automations-retry-failed", "Retry failed: {error}", {
          error: error && error.message ? error.message : ""
        });
      }
    }).finally(function () {
      delete STATE.retryInFlight[id];
      render();
    });
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest(
      "[data-auto-inspect],[data-auto-run-close],[data-auto-run-preview],[data-auto-run-retry],[data-auto-run-ask]"
    ) : null;
    if (!target) return;
    if (target.hasAttribute("data-auto-inspect")) {
      show(target.getAttribute("data-auto-inspect"), { preview: false });
      return;
    }
    if (target.hasAttribute("data-auto-run-close")) { close(); return; }
    if (target.hasAttribute("data-auto-run-preview")) {
      STATE.preview = true;
      render();
      return;
    }
    if (target.hasAttribute("data-auto-run-retry")) {
      if (target.disabled || target.getAttribute("aria-disabled") === "true") {
        STATE.notice = t("automations-retry-unsupported", "Targeted retry is not available for this run. Run the workflow again after reviewing the side effects.");
        render();
        return;
      }
      retryRun(STATE.run && STATE.run.id);
      return;
    }
    if (target.hasAttribute("data-auto-run-ask")) { askAbout(); }
  }

  function boot() {
    if (!panel()) return false;
    if (STATE.bound) return true;
    STATE.bound = true;
    document.addEventListener("click", onClick);
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && STATE.runId) close();
    });
    document.addEventListener("gb:deep-link", function (event) {
      var detail = event && event.detail ? event.detail : {};
      if (String(detail.appId || "").indexOf("automations") !== 0) return;
      var params = detail.params || {};
      if (params.run) window.setTimeout(function () { show(params.run, { preview: false }); }, 120);
    });
    var saved = "";
    try { saved = sessionStorage.getItem(SELECTED_KEY) || ""; } catch (error) { saved = ""; }
    if (saved) { STATE.runId = saved; if (findRun(saved)) show(saved, { preview: false }); }
    return true;
  }

  window.GBAutoRuns = {
    show: show,
    close: close,
    refresh: refresh,
    boot: boot,
    retry: retryRun,
    redact: redact
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 40) window.clearInterval(retry);
  }, 120);
})(window, document);
