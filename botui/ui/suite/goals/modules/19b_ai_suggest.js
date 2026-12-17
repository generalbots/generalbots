// #4294 — AI Suggestions sidebar button. The endpoint answers typed JSON
// (dry-run drafts or machine-code refusals), never an HTML fragment, so the
// button fetches JSON explicitly and renders the modal from typed fields.
(function (app) {
  "use strict";

  const { t, escapeHtml, announce } = app;
  const PANEL_CLASS = "goals-ai-suggest-panel";

  function headers() {
    const out = { "Content-Type": "application/json", Accept: "application/json" };
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      return window.GBSecurity.buildAuthHeaders(out);
    }
    const token = window.GBSession && typeof window.GBSession.token === "string"
      ? window.GBSession.token
      : "";
    if (token) out.Authorization = "Bearer " + token;
    return out;
  }

  function errorKey(code) {
    return {
      ai_not_configured: "goals-ai-error-not-configured",
      ai_timeout: "goals-ai-error-timeout",
      ai_invalid_output: "goals-ai-error-invalid-output",
      ai_rate_limited: "goals-ai-error-rate-limited",
      ai_provider_error: "goals-ai-error-provider",
      ai_internal_error: "goals-ai-error-provider",
      ai_invalid_request: "goals-ai-error-provider",
    }[code] || "goals-ai-error-provider";
  }

  function errorFallback(code) {
    return {
      ai_not_configured: "AI suggestions are not configured for this workspace. Create the objective manually.",
      ai_timeout: "The AI provider took too long to answer. Try again or create the objective manually.",
      ai_invalid_output: "The AI answer was not usable. Try again or create the objective manually.",
      ai_rate_limited: "Too many AI requests. Wait a moment or create the objective manually.",
      ai_provider_error: "The AI provider is unavailable right now. Create the objective manually.",
      ai_internal_error: "The AI provider is unavailable right now. Create the objective manually.",
      ai_invalid_request: "The AI request was invalid. Create the objective manually.",
    }[code] || "The AI provider is unavailable right now. Create the objective manually.";
  }

  function currentPeriod() {
    return typeof app.currentPeriod === "function" ? app.currentPeriod() : "";
  }

  function closeModal() {
    const host = document.getElementById("goals-modal");
    if (host) {
      host.innerHTML = "";
      host.classList.remove("open");
    }
  }

  function openManual() {
    closeModal();
    if (typeof app.showCreateObjectiveModal === "function") app.showCreateObjectiveModal();
  }

  function modalShell(title, bodyHtml) {
    const host = document.getElementById("goals-modal");
    if (!host) return null;
    host.innerHTML =
      '<section class="' + PANEL_CLASS + '" role="dialog" aria-modal="true" aria-labelledby="goals-ai-title">' +
        '<header class="modal-header">' +
          '<h3 id="goals-ai-title">' + escapeHtml(title) + "</h3>" +
          '<button type="button" class="btn-close" data-goals-ai-close aria-label="' +
            escapeHtml(t("action-close", "Close")) + '">×</button>' +
        "</header>" +
        bodyHtml +
      "</section>";
    host.classList.add("open");
    host.querySelectorAll("[data-goals-ai-close]").forEach(function (button) {
      button.addEventListener("click", closeModal);
    });
    return host;
  }

  function renderLoading() {
    modalShell(t("goals-ai-title", "AI suggestions"),
      '<p role="status" aria-live="polite">' +
        escapeHtml(t("status-loading", "Loading…")) + "</p>");
  }

  function renderError(code) {
    const message = t(errorKey(code || ""), errorFallback(code));
    const host = modalShell(
      t("goals-ai-title", "AI suggestions"),
      '<p class="empty-message" role="alert">' + escapeHtml(message) + "</p>" +
      '<div class="form-actions">' +
        '<button type="button" class="btn-secondary" data-goals-ai-manual>' +
          escapeHtml(t("goals-ai-manual", "Create objective manually")) +
        "</button>" +
        '<button type="button" class="btn-primary" data-goals-ai-close>' +
          escapeHtml(t("action-close", "Close")) +
        "</button>" +
      "</div>"
    );
    if (!host) return;
    const manual = host.querySelector("[data-goals-ai-manual]");
    if (manual) manual.addEventListener("click", openManual);
  }

  function renderSuggestions(payload) {
    const suggestions = Array.isArray(payload && payload.suggestions) ? payload.suggestions : [];
    if (!suggestions.length) {
      renderError("ai_invalid_output");
      return;
    }
    const model = String(payload.model || payload.source || "");
    let html = '<p class="form-help">' +
      escapeHtml(t("goals-ai-dry-run", "Draft only. Nothing is created until you accept a suggestion.")) +
      "</p>";
    if (model) {
      html += '<p class="form-help">' +
        escapeHtml(t("goals-ai-source", "Suggested by { $model }").replace(/\{\s*\$?model\s*\}/g, model)) +
        "</p>";
    }
    if (Number(payload.duplicates_filtered || 0) > 0) {
      html += '<p class="form-help">' +
        escapeHtml(t("goals-ai-duplicates-filtered",
          "{ $count } suggestions matched objectives you already track and were hidden.")
          .replace(/\{\s*\$?count\s*\}/g, String(payload.duplicates_filtered))) +
        "</p>";
    }
    html += '<div class="goals-ai-list">';
    suggestions.forEach(function (suggestion) {
      const objective = (suggestion && suggestion.objective) || {};
      const keyResults = Array.isArray(suggestion && suggestion.key_results)
        ? suggestion.key_results
        : [];
      const confidence = Math.round(Number(suggestion && suggestion.confidence || 0) * 100);
      html += '<article class="goals-ai-card">';
      html += "<h4>" + escapeHtml(String(objective.title || "")) + "</h4>";
      if (objective.description) {
        html += '<p class="form-help">' + escapeHtml(String(objective.description)) + "</p>";
      }
      if (suggestion && suggestion.rationale) {
        html += '<p class="form-help">' + escapeHtml(String(suggestion.rationale)) + "</p>";
      }
      if (confidence > 0) {
        html += '<p class="form-help">' +
          escapeHtml(t("goals-ai-confidence", "Confidence { $percent }%")
            .replace(/\{\s*\$?percent\s*\}/g, String(confidence))) +
          "</p>";
      }
      if (keyResults.length) {
        html += "<h5>" + escapeHtml(t("goals-ai-key-results", "Key results")) + "</h5><ul>";
        keyResults.forEach(function (kr) {
          const target = kr && kr.suggested_target != null ? String(kr.suggested_target) : "";
          const unit = kr && kr.unit ? " " + String(kr.unit) : "";
          let line = String((kr && kr.title) || "");
          if (target) {
            line += " — " + t("goals-ai-target", "Target { $target }{ $unit }")
              .replace(/\{\s*\$?target\s*\}/g, target)
              .replace(/\{\s*\$?unit\s*\}/g, unit);
          }
          html += "<li>" + escapeHtml(line) + "</li>";
        });
        html += "</ul>";
      }
      html += "</article>";
    });
    html += "</div>";
    html += '<div class="form-actions">' +
      '<button type="button" class="btn-secondary" data-goals-ai-manual>' +
        escapeHtml(t("goals-ai-manual", "Create objective manually")) +
      "</button>" +
      '<button type="button" class="btn-primary" data-goals-ai-close>' +
        escapeHtml(t("action-close", "Close")) +
      "</button>" +
      "</div>";
    const host = modalShell(t("goals-ai-title", "AI suggestions"), html);
    if (!host) return;
    const manual = host.querySelector("[data-goals-ai-manual]");
    if (manual) manual.addEventListener("click", openManual);
  }

  async function readErrorCode(response) {
    try {
      const body = await response.json();
      return (body && (body.code || body.error)) || "";
    } catch (error) {
      return "";
    }
  }

  async function loadSuggestions() {
    renderLoading();
    try {
      const response = await fetch("/api/goals/ai/suggest", {
        method: "POST",
        headers: headers(),
        credentials: "same-origin",
        body: JSON.stringify({ context: "", period: currentPeriod() || undefined }),
      });
      if (!response.ok) {
        renderError(await readErrorCode(response));
        return;
      }
      const payload = await response.json();
      if (!payload || typeof payload !== "object" || payload.dry_run !== true) {
        renderError("ai_invalid_output");
        return;
      }
      renderSuggestions(payload);
      if (typeof announce === "function") {
        announce(t("goals-ai-title", "AI suggestions"));
      }
    } catch (error) {
      renderError("ai_provider_error");
    }
  }

  document.addEventListener("click", function (event) {
    const button = event.target && event.target.closest
      ? event.target.closest("#goals-ai-suggest-btn")
      : null;
    if (!button) return;
    event.preventDefault();
    loadSuggestions();
  });

  Object.assign(app, { loadAiSuggestions: loadSuggestions });
})(window.__gbGoals = window.__gbGoals || {});
