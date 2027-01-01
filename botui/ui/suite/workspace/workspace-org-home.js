/* #4542 — Organization Home blocks on the Workspace empty home.
 * Reuses only existing, permission-aware APIs and the launcher registry so
 * hidden/disabled apps and unauthorized KB/XRM records never render. */
(function (window, document) {
  "use strict";

  var workspaceContext = null;
  var contextRequest = null;

  function t(key, fallback) {
    if (typeof window.gbT === "function") {
      try { return window.gbT(key, fallback); } catch (_error) { /* fallback */ }
    }
    return fallback == null ? key : fallback;
  }

  function visibleApp(id) {
    var launcher = window.GBSidebarApps;
    if (!launcher || typeof launcher.railApps !== "function") return null;
    var preferences = window.GBLauncherAppsPrefs;
    var apps = launcher.railApps().filter(function (app) {
      return app && app.id === id && !app.unavailable_reason &&
        (!preferences || preferences.isEnabled(app.id));
    });
    return apps.length ? apps[0] : null;
  }

  function openApp(id, params) {
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink(id, params || {});
    }
  }

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }

  function appendLink(grid, label, appId, params) {
    var button = el("button", "btn-secondary workspace-home-link", label);
    button.type = "button";
    button.addEventListener("click", function () { openApp(appId, params); });
    grid.appendChild(button);
  }

  function setSection(id, visible) {
    var section = document.getElementById(id);
    if (section) section.hidden = !visible;
    return section;
  }

  function renderPolicies() {
    var section = setSection("workspace-home-policies-section", !!visibleApp("docs"));
    var grid = document.getElementById("workspace-home-policies-grid");
    if (!section || !grid) return;
    grid.textContent = "";
    if (!visibleApp("docs")) return;
    [
      ["workspace-org-home-policy-security", "Security policy"],
      ["workspace-org-home-policy-privacy", "Privacy policy"],
      ["workspace-org-home-policy-handbook", "People handbook"]
    ].forEach(function (item) { appendLink(grid, t(item[0], item[1]), "docs", {}); });
  }

  function renderActions() {
    var section = document.getElementById("workspace-home-actions-section");
    var grid = document.getElementById("workspace-home-actions-grid");
    if (!section || !grid) return;
    grid.textContent = "";
    var actions = [];
    if (visibleApp("xrm")) actions.push(["workspace-org-home-action-lead", "New lead", "xrm", {}]);
    if (visibleApp("campaigns")) actions.push(["workspace-org-home-action-campaign", "Create campaign", "campaigns", {}]);
    if (visibleApp("analytics")) actions.push(["workspace-org-home-action-reports", "Latest reports", "analytics", {}]);
    actions.forEach(function (item) { appendLink(grid, t(item[0], item[1]), item[2], item[3]); });
    section.hidden = actions.length === 0;
  }

  function renderFolders() {
    var section = setSection("workspace-home-folders-section", !!visibleApp("drive"));
    var grid = document.getElementById("workspace-home-folders-grid");
    if (!section || !grid) return;
    grid.textContent = "";
    if (!visibleApp("drive")) return;
    [
      ["workspace-org-home-folder-proposals", "Proposals archive", "Proposals"],
      ["workspace-org-home-folder-contracts", "Contracts", "Contracts"],
      ["workspace-org-home-folder-policies", "Policies", "Policies"],
      ["workspace-org-home-folder-templates", "Templates", "Templates"]
    ].forEach(function (item) {
      appendLink(grid, t(item[0], item[1]), "drive", { path: item[2] });
    });
  }

  function setSearchMessage(node, text) {
    if (!node) return;
    node.textContent = text || "";
  }

  function normalizeDocsHits(data) {
    var hits = data && Array.isArray(data.hits) ? data.hits : [];
    return hits.map(function (hit) {
      return {
        source: "docs",
        document_id: hit.document_id || "",
        citation: hit.citation || hit.file || hit.document_id || "",
        section: hit.section || ""
      };
    });
  }

  function normalizeResearchHits(data) {
    var hits = data && Array.isArray(data.hits) ? data.hits : [];
    return hits.map(function (hit) {
      var citation = hit.citation || {};
      return {
        source: "research",
        document_id: "",
        id: citation.id || hit.id || "",
        citation: citation.citation || citation.title || citation.file || "",
        section: [citation.collection, citation.locator].filter(Boolean).join(" · ")
      };
    });
  }

  function renderSearchHits(hits, query, statusNode) {
    var host = document.getElementById("workspace-kb-search-results");
    if (!host) return;
    host.textContent = "";
    if (!hits.length) {
      setSearchMessage(statusNode, t("workspace-org-home-search-no-results", "No cited matches found."));
      return;
    }
    setSearchMessage(statusNode, "");
    hits.slice(0, 5).forEach(function (hit) {
      var button = el("button", "workspace-search-hit");
      button.type = "button";
      button.dataset.citation = hit.citation || "";
      button.dataset.source = hit.source || "docs";
      button.appendChild(el("strong", "", hit.citation || hit.document_id || ""));
      if (hit.section) button.appendChild(el("span", "", hit.section));
      button.addEventListener("click", function () {
        if (hit.source === "research") {
          if (visibleApp("research")) openApp("research", { q: query, document: hit.id || "" });
          else if (visibleApp("docs")) openApp("docs", { id: hit.id || "" });
          return;
        }
        if (hit.document_id && visibleApp("docs")) openApp("docs", { id: hit.document_id });
        else if (visibleApp("research")) openApp("research", { q: query });
      });
      host.appendChild(button);
    });
  }

  function fetchDocsHits(query) {
    return fetch("/api/docs/kb/search?q=" + encodeURIComponent(query) + "&limit=5", {
      credentials: "same-origin",
      headers: { Accept: "application/json" }
    }).then(function (response) {
      if (!response.ok) throw new Error("search-failed");
      return response.json();
    }).then(normalizeDocsHits);
  }

  function fetchResearchHits(query) {
    return fetch("/api/research?q=" + encodeURIComponent(query) + "&limit=5", {
      credentials: "same-origin",
      headers: { Accept: "application/json" }
    }).then(function (response) {
      if (!response.ok) throw new Error("research-search-failed");
      return response.json();
    }).then(normalizeResearchHits);
  }

  function mergeHits(hits) {
    var seen = {};
    var merged = [];
    hits.forEach(function (hit) {
      var key = String(hit.citation || hit.document_id || hit.id || "").toLowerCase();
      if (!key || seen[key]) return;
      seen[key] = true;
      merged.push(hit);
    });
    return merged;
  }

  function search(event) {
    if (event) event.preventDefault();
    var input = document.getElementById("workspace-kb-search-input");
    var statusNode = document.getElementById("workspace-kb-search-status");
    var host = document.getElementById("workspace-kb-search-results");
    var query = String(input && input.value || "").trim();
    if (host) host.textContent = "";
    if (!query) {
      setSearchMessage(statusNode, t("workspace-org-home-search-empty", "Enter a search term."));
      return Promise.resolve();
    }
    var jobs = [];
    if (visibleApp("docs")) jobs.push(fetchDocsHits(query));
    if (visibleApp("research")) jobs.push(fetchResearchHits(query));
    if (!jobs.length) {
      setSearchMessage(statusNode, t("workspace-org-home-search-unavailable", "Knowledge search is unavailable."));
      return Promise.resolve();
    }
    setSearchMessage(statusNode, t("workspace-org-home-search-loading", "Searching…"));
    return Promise.all(jobs.map(function (job) {
      return job.catch(function () { return null; });
    })).then(function (results) {
      if (results.every(function (result) { return result === null; })) {
        setSearchMessage(statusNode, t("workspace-org-home-search-unavailable", "Knowledge search is unavailable."));
        return;
      }
      var hits = [];
      results.forEach(function (result) { if (result) hits = hits.concat(result); });
      renderSearchHits(mergeHits(hits), query, statusNode);
    });
  }

  function xrmItems(activities, deals) {
    var out = [];
    (Array.isArray(activities) ? activities : []).slice(0, 5).forEach(function (row) {
      if (!row) return;
      out.push({
        kind: "activity",
        title: row.subject || row.activity_type || t("workspace-org-home-xrm-activity", "Activity"),
        meta: [row.activity_type, row.created_at].filter(Boolean).join(" · "),
        created: Date.parse(row.created_at || "") || 0
      });
    });
    (Array.isArray(deals) ? deals : []).slice(0, 5).forEach(function (row) {
      if (!row) return;
      out.push({
        kind: "deal",
        title: row.title || row.name || t("workspace-org-home-xrm-deal", "Deal"),
        meta: [row.stage, row.currency, row.value].filter(function (v) { return v != null && v !== ""; }).join(" · "),
        created: Date.parse(row.updated_at || row.created_at || "") || 0
      });
    });
    out.sort(function (a, b) { return b.created - a.created; });
    return out.slice(0, 5);
  }

  function renderRecentXrmData(activities, deals) {
    var section = document.getElementById("workspace-xrm-recent-section");
    var list = document.getElementById("workspace-xrm-recent-list");
    var statusNode = document.getElementById("workspace-xrm-recent-status");
    if (!section || !list || !visibleApp("xrm")) return;
    section.hidden = false;
    list.textContent = "";
    var items = xrmItems(activities, deals);
    if (!items.length) {
      if (statusNode) statusNode.textContent = t("workspace-org-home-xrm-empty", "No recent XRM activity yet.");
      return;
    }
    if (statusNode) statusNode.textContent = "";
    items.forEach(function (item) {
      var button = el("button", "workspace-xrm-recent-item");
      button.type = "button";
      button.dataset.xrmType = item.kind;
      button.appendChild(el("strong", "", item.title));
      if (item.meta) button.appendChild(el("span", "", item.meta));
      button.addEventListener("click", function () { openApp("xrm", {}); });
      list.appendChild(button);
    });
  }

  function loadRecentXrm() {
    var section = document.getElementById("workspace-xrm-recent-section");
    var statusNode = document.getElementById("workspace-xrm-recent-status");
    var list = document.getElementById("workspace-xrm-recent-list");
    if (!section || !list) return Promise.resolve();
    if (!visibleApp("xrm")) {
      section.hidden = true;
      return Promise.resolve();
    }
    section.hidden = false;
    var headers = { Accept: "application/json" };
    var opts = { credentials: "same-origin", headers: headers };
    return Promise.all([
      fetch("/api/xrm/activities?limit=5", opts).then(function (r) { return r.ok ? r.json() : []; }).catch(function () { return null; }),
      fetch("/api/xrm/deals?limit=5", opts).then(function (r) { return r.ok ? r.json() : []; }).catch(function () { return null; })
    ]).then(function (results) {
      if (results[0] === null && results[1] === null) {
        list.textContent = "";
        if (statusNode) statusNode.textContent = t("workspace-org-home-xrm-unavailable", "Recent XRM activity is unavailable.");
        return;
      }
      renderRecentXrmData(results[0] || [], results[1] || []);
    });
  }

  function updateSeedButton() {
    var button = document.getElementById("workspace-org-home-seed-btn");
    if (!button) return;
    var admin = !!(workspaceContext && workspaceContext.can_admin === true);
    button.hidden = !admin || !!workspaceContext.org_home_page_id;
  }

  function loadWorkspaceContext() {
    if (contextRequest) return contextRequest;
    contextRequest = fetch("/api/ui/workspaces/current/context", {
      credentials: "same-origin",
      headers: { Accept: "application/json" }
    }).then(function (response) {
      if (!response.ok) return null;
      return response.json();
    }).catch(function () { return null; }).then(function (data) {
      workspaceContext = data || null;
      contextRequest = null;
      updateSeedButton();
      return workspaceContext;
    });
    return contextRequest;
  }

  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var token = window.GBSecurity.getCsrfToken();
        if (token) return token;
      }
    } catch (_error) { /* fall back to cookie */ }
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (_error) { return ""; }
  }

  function seedOrganizationHome() {
    var button = document.getElementById("workspace-org-home-seed-btn");
    var statusNode = document.getElementById("workspace-org-home-seed-status");
    if (!button || button.disabled) return Promise.resolve();
    button.disabled = true;
    setSearchMessage(statusNode, t("workspace-org-home-seed-loading", "Creating Organization Home…"));
    var headers = { Accept: "application/json" };
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch("/api/ui/workspaces/current/org-home", {
      method: "POST",
      credentials: "same-origin",
      headers: headers
    }).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (data) {
        return { ok: response.ok, status: response.status, data: data };
      });
    }).then(function (result) {
      button.disabled = false;
      if (!result.ok || !result.data || !result.data.page_id) {
        setSearchMessage(statusNode, result.status === 403
          ? t("workspace-org-home-seed-forbidden", "Only workspace admins can create Organization Home.")
          : t("workspace-org-home-seed-failed", "Could not create Organization Home."));
        return;
      }
      workspaceContext = Object.assign({}, workspaceContext || {}, {
        org_home_page_id: result.data.page_id
      });
      updateSeedButton();
      setSearchMessage(statusNode, t("workspace-org-home-seed-success", "Organization Home created and editable."));
      document.body.dispatchEvent(new CustomEvent("pageCreated", {
        bubbles: true,
        detail: { id: result.data.page_id }
      }));
    }).catch(function () {
      button.disabled = false;
      setSearchMessage(statusNode, t("workspace-org-home-seed-failed", "Could not create Organization Home."));
    });
  }

  function render() {
    renderPolicies();
    renderActions();
    renderFolders();
    var searchSection = document.getElementById("workspace-home-search-section");
    if (searchSection) searchSection.hidden = !(visibleApp("docs") || visibleApp("research"));
    loadWorkspaceContext();
    loadRecentXrm();
    var form = document.getElementById("workspace-kb-search-form");
    if (form && !form.dataset.gbOrgHomeBound) {
      form.dataset.gbOrgHomeBound = "1";
      form.addEventListener("submit", search);
    }
    var seedButton = document.getElementById("workspace-org-home-seed-btn");
    if (seedButton && !seedButton.dataset.gbOrgHomeBound) {
      seedButton.dataset.gbOrgHomeBound = "1";
      seedButton.addEventListener("click", seedOrganizationHome);
    }
  }

  window.GBWorkspaceOrgHome = {
    render: render,
    search: search,
    seed: seedOrganizationHome,
    context: loadWorkspaceContext
  };
})(window, document);
