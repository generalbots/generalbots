// #3328 — Business Plan view: the current versioned plan plus history, with an
// admin-only edit that writes a new current version through PUT.
(function (app) {
  "use strict";

  const { escapeHtml } = app;


  var TAB_HTML = `                    <!-- #3328 — the company business plan is a versioned view in Goals. -->
                    <button class="view-btn" type="button" role="tab" id="goals-tab-business-plan" data-view="business-plan" aria-selected="false" aria-controls="business-plan-view" onclick="switchGoalsView('business-plan')">
                        <span data-icon="clipboard" aria-hidden="true"></span>
                        <span data-i18n="goals-business-plan">Business Plan</span>
                    </button>
`;
  var VIEW_HTML = `            <!-- #3328 — current business plan plus its version history. -->
            <div id="business-plan-view" class="view-container" role="tabpanel" aria-labelledby="goals-tab-business-plan" tabindex="0">
                <div class="templates-toolbar">
                    <div>
                        <h2 data-i18n="goals-business-plan">Business Plan</h2>
                        <p class="templates-hint" data-i18n="goals-business-plan-hint">The current company plan, versioned by language.</p>
                    </div>
                    <label class="goals-level-filter" for="business-plan-language">
                        <span class="goals-level-filter-label" data-i18n="goals-language">Language</span>
                        <select id="business-plan-language">
                            <option value="en">English</option>
                            <option value="pt-BR">Português</option>
                            <option value="es">Español</option>
                        </select>
                    </label>
                </div>
                <div id="business-plan-body" role="status" aria-live="polite" aria-atomic="true">
                    <div class="loading-placeholder" data-i18n="status-loading">Loading…</div>
                </div>
            </div>
`;

  function ensureShell() {
    if (!document.getElementById("goals-tab-business-plan")) {
      var toggle = document.querySelector(".goals-app .view-toggle");
      if (toggle) toggle.insertAdjacentHTML("beforeend", TAB_HTML);
    }
    if (!document.getElementById("business-plan-view")) {
      var main = document.querySelector(".goals-app .goals-views");
      var template = main && main.querySelector("#templates-view");
      if (main && template) template.insertAdjacentHTML("beforebegin", VIEW_HTML);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ensureShell);
  } else {
    ensureShell();
  }

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function headers() {
    const token = window.GBSession && typeof window.GBSession.token === "string" ? window.GBSession.token : "";
    const base = { "Content-Type": "application/json" };
    if (token) base.Authorization = "Bearer " + token;
    return base;
  }

  function language() {
    const select = document.getElementById("business-plan-language");
    return (select && select.value) || "en";
  }

  function status(text) {
    const el = document.getElementById("goals-status");
    if (el) el.textContent = text || "";
  }

  function render(view) {
    const root = document.getElementById("business-plan-body");
    if (!root) return;
    const current = view.current;
    const versions = view.versions || [];
    if (!current && !versions.length) {
      root.innerHTML =
        '<p class="empty-message">' + escapeHtml(t("goals-business-plan-empty", "No business plan yet.")) + "</p>";
      return;
    }
    const body = current ? current.body : "";
    const title = current ? current.title : "";
    let html = '<div class="business-plan-current">';
    html += "<h3>" + escapeHtml(title) + "</h3>";
    html +=
      '<pre class="business-plan-body">' + escapeHtml(body) + "</pre>";
    html += "</div>";
    html +=
      '<div class="business-plan-editor">' +
      '<label class="xrm-form-label" for="business-plan-title">' +
      escapeHtml(t("goals-business-plan-title", "Title")) +
      '</label><input id="business-plan-title" class="xrm-form-input" value="' +
      escapeHtml(title) +
      '">' +
      '<label class="xrm-form-label" for="business-plan-text">' +
      escapeHtml(t("goals-business-plan-text", "Plan text")) +
      '</label><textarea id="business-plan-text" class="xrm-form-input" rows="10">' +
      escapeHtml(body) +
      "</textarea>" +
      '<button type="button" class="btn-primary" id="business-plan-save">' +
      escapeHtml(t("action-save", "Save")) +
      "</button></div>";
    if (versions.length) {
      html += '<h4 class="lead-detail-subtitle">' + escapeHtml(t("goals-business-plan-history", "Versions")) + "</h4>";
      html += '<ul class="business-plan-versions">';
      html += versions
        .map(function (version) {
          return (
            "<li>" +
            escapeHtml("v" + version.version + " · " + version.language + " · " + version.title) +
            (version.is_current ? " ✓" : "") +
            "</li>"
          );
        })
        .join("");
      html += "</ul>";
    }
    root.innerHTML = html;
    const save = document.getElementById("business-plan-save");
    if (save) save.addEventListener("click", savePlan);
  }

  function loadBusinessPlan() {
    const root = document.getElementById("business-plan-body");
    if (!root) return;
    return fetch("/api/goals/business-plan?language=" + encodeURIComponent(language()), {
      headers: headers(),
      credentials: "same-origin",
    })
      .then(function (response) {
        if (!response.ok) throw response.status;
        return response.json();
      })
      .then(render)
      .catch(function () {
        root.innerHTML =
          '<p class="empty-message">' +
          escapeHtml(t("goals-business-plan-load-failed", "Could not load the business plan.")) +
          "</p>";
      });
  }

  function savePlan() {
    const title = (document.getElementById("business-plan-title") || {}).value || "";
    const body = (document.getElementById("business-plan-text") || {}).value || "";
    if (!title.trim()) {
      status(t("goals-business-plan-title-required", "A title is required."));
      return;
    }
    fetch("/api/goals/business-plan", {
      method: "PUT",
      headers: headers(),
      credentials: "same-origin",
      body: JSON.stringify({ language: language(), title: title, body: body }),
    })
      .then(function (response) {
        if (!response.ok) throw response.status;
        return response.json();
      })
      .then(function (view) {
        status(t("goals-business-plan-saved", "Business plan saved."));
        render(view);
      })
      .catch(function () {
        status(t("goals-business-plan-save-failed", "Could not save the business plan."));
      });
  }

  document.addEventListener("change", function (event) {
    if (event.target && event.target.id === "business-plan-language") {
      loadBusinessPlan();
    }
  });

  Object.assign(app, { loadBusinessPlan });
})(window.__gbGoals = window.__gbGoals || {});
