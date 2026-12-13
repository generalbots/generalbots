

  async function loadDashboards() {
    const container = document.getElementById("dashboards-grid");
    try {
      const response = await fetch("/api/dashboards", { credentials: "same-origin" });
      if (!response.ok) {
        // #3363 — a failed list used to leave "Loading…" forever, which looked
        // like an empty workspace. Name the failure and offer a retry.
        const error = new Error("HTTP " + response.status);
        error.status = response.status;
        throw error;
      }
      const data = await response.json();
      state.dashboards = data.dashboards || [];
      renderDashboardList();
    } catch (e) {
      console.error("Failed to load dashboards:", e);
      renderDashboardError(container, e);
    }
  }

  function renderDashboardError(container, error) {
    if (!container) return;
    const denied = error && (error.status === 401 || error.status === 403);
    const label = typeof window.gbT === "function"
      ? window.gbT(denied ? "dashboards-state-denied" : "dashboards-state-unavailable",
          denied ? "You do not have access to dashboards." : "Dashboards are unavailable right now.")
      : (denied ? "You do not have access to dashboards." : "Dashboards are unavailable right now.");
    container.innerHTML = "";
    const box = document.createElement("div");
    box.className = "empty-state";
    box.id = "dashboards-service-error";
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    const text = document.createElement("p");
    text.textContent = label;
    box.appendChild(text);
    if (!denied) {
      const retry = document.createElement("button");
      retry.type = "button";
      retry.className = "btn-primary";
      retry.textContent = typeof window.gbT === "function" ? window.gbT("action-retry", "Try again") : "Try again";
      retry.addEventListener("click", function () { loadDashboards(); });
      box.appendChild(retry);
    }
    container.appendChild(box);
  }

  function renderDashboardList() {
    const container = document.getElementById("dashboards-grid");
    if (!container) return;

    const filtered = state.dashboards.filter((d) => {
      const matchesSearch =
        !state.filters.search ||
        d.name.toLowerCase().includes(state.filters.search.toLowerCase());
      const matchesCategory =
        state.filters.category === "all" ||
        d.category === state.filters.category;
      return matchesSearch && matchesCategory;
    });

    if (filtered.length === 0) {
      container.innerHTML = `
        <div class="empty-state">
          <span class="empty-icon" aria-hidden="true">${(window.GBIcons ? window.GBIcons.html("chart", 32) : "")}</span>
          <h3>No dashboards found</h3>
          <p>Create your first dashboard to visualize your data</p>
          <button class="btn-primary" onclick="showCreateDashboardModal()">
            Create Dashboard
          </button>
        </div>
      `;
      return;
    }

    container.innerHTML = filtered
      .map(
        (dashboard) => `
      <div class="dashboard-card" data-id="${dashboard.id}">
        <div class="dashboard-preview">
          <div class="preview-placeholder" aria-hidden="true">${(window.GBIcons ? window.GBIcons.html("chart", 28) : "")}</div>
        </div>
        <div class="dashboard-info">
          <h3>${dashEscapeHtml(dashboard.name)}</h3>
          <p>${dashEscapeHtml(dashboard.description || "No description")}</p>
          <div class="dashboard-meta">
            <span class="category">${dashEscapeHtml(dashboard.category || "General")}</span>
            <span class="updated">Updated ${formatRelativeTime(dashboard.updated_at)}</span>
          </div>
        </div>
        <div class="dashboard-actions">
          <button class="btn-icon" onclick="event.stopPropagation(); editDashboardById('${dashboard.id}')" title="Edit">${(window.GBIcons ? window.GBIcons.html("pencil", 14) : "")}</button>
          <button class="btn-icon" onclick="event.stopPropagation(); duplicateDashboard('${dashboard.id}')" title="Duplicate">${(window.GBIcons ? window.GBIcons.html("copy", 14) : "")}</button>
          <button class="btn-icon" onclick="event.stopPropagation(); deleteDashboard('${dashboard.id}')" title="Delete">${(window.GBIcons ? window.GBIcons.html("trash", 14) : "")}</button>
        </div>
      </div>
    `,
      )
      .join("");
  }

  function filterDashboards() {
    renderDashboardList();
  }
