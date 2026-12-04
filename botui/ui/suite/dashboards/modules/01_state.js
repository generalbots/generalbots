
"use strict";



  const state = {
    dashboards: [],
    dataSources: [],
    currentDashboard: null,
    selectedWidgetType: null,
    isEditing: false,
    widgets: [],
    filters: {
      category: "all",
      search: "",
    },
  };


  function init() {
    loadDashboards();
    loadDataSources();
    bindEvents();
    gbLog.debug("Dashboards module initialized");
  }

  function bindEvents() {
    const searchInput = document.getElementById("dashboard-search");
    if (searchInput) {
      searchInput.addEventListener("input", (e) => {
        state.filters.search = e.target.value;
        filterDashboards();
      });
    }

    const categorySelect = document.getElementById("category-filter");
    if (categorySelect) {
      categorySelect.addEventListener("change", (e) => {
        state.filters.category = e.target.value;
        filterDashboards();
      });
    }

    document.addEventListener("click", (e) => {
      const card = e.target.closest(".dashboard-card");
      if (card && !e.target.closest("button")) {
        const dashboardId = card.dataset.id;
        if (dashboardId) {
          openDashboard(dashboardId);
        }
      }
    });
  }
