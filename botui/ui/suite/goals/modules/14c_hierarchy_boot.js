// #3251 — boot for the hierarchy: the by-level read, the header level filter
// and the keyboard contract of the tree.
//
// The filter changes the objectives request (`/api/goals/objectives?level=…`)
// while the search box keeps filtering what is already loaded and the period
// selector narrows the same request, so the three filters compose instead of
// replacing each other.
(function (app) {
  "use strict";

  const { state, t } = app;

  let loading = false;

  function sectionsHost() {
    return document.getElementById("goals-hierarchy-sections");
  }

  function statusRegion() {
    return document.getElementById("hierarchy-status");
  }

  function alignmentHost() {
    return document.getElementById("goals-alignment-items");
  }

  function announceStatus(message) {
    const region = statusRegion();
    if (!region) return;
    region.textContent = "";
    const text = String(message || "");
    if (!text) return;
    window.setTimeout(function () { region.textContent = text; }, 30);
  }

  function applyRoving() {
    const host = sectionsHost();
    if (!host) return;
    const trees = host.querySelectorAll('.hierarchy-tree[role="tree"]');
    Array.prototype.forEach.call(trees, function (tree) {
      const items = tree.querySelectorAll('[role="treeitem"]');
      Array.prototype.forEach.call(items, function (item, index) {
        item.setAttribute("tabindex", index === 0 ? "0" : "-1");
      });
    });
  }

  async function loadHierarchy() {
    const host = sectionsHost();
    if (loading) return;
    loading = true;
    if (host && !app.hierarchyCount(state.hierarchy)) {
      host.innerHTML = app.hierarchyLoadingHtml();
    }
    announceStatus(t("goals-hierarchy-loading", "Loading hierarchy…"));
    try {
      const response = await fetch("/api/goals/alignment/by-level", {
        headers: { Accept: "application/json" },
      });
      if (!response.ok) throw new Error("hierarchy: HTTP " + response.status);
      const payload = await response.json();
      const hierarchy = app.mergeHierarchy(payload);
      state.hierarchy = hierarchy;
      state.hierarchyError = "";
      state.hierarchyIndex = app.indexHierarchy(hierarchy);
      if (host) host.innerHTML = app.hierarchyHtml(hierarchy);
      const list = alignmentHost();
      if (list) list.innerHTML = app.alignmentListHtml(hierarchy);
      applyRoving();
      const total = app.hierarchyCount(hierarchy);
      announceStatus(t("goals-hierarchy-loaded", "Hierarchy loaded: { $count } objectives.", {
        count: total,
      }));
    } catch (error) {
      state.hierarchy = null;
      state.hierarchyIndex = {};
      state.hierarchyError = "unavailable";
      if (host) host.innerHTML = app.hierarchyErrorHtml();
      const list = alignmentHost();
      if (list) list.innerHTML = "";
      announceStatus(t("goals-hierarchy-unavailable", "Hierarchy unavailable."));
      console.error("goals hierarchy load failed", error);
    } finally {
      loading = false;
    }
  }

  // Opening a node must not depend on the objective being in the filtered
  // sidebar list, so it selects from the hierarchy index directly.
  function openHierarchyObjective(objectiveId) {
    const id = String(objectiveId || "");
    if (!id) return;
    const index = state.hierarchyIndex || {};
    const objective = index[id] ||
      (state.objectives || []).filter(function (item) { return item.id === id; })[0];
    if (!objective) return;
    state.selectedObjective = objective;
    if (typeof app.renderObjectiveDetails === "function") app.renderObjectiveDetails(objective);
    if (typeof app.openGoalsPanel === "function") app.openGoalsPanel();
    if (typeof app.hydrateKeyResults === "function") app.hydrateKeyResults(objective);
    document.dispatchEvent(new CustomEvent("goal:opened", { detail: { id: id } }));
  }

  function childGroup(item) {
    if (!item || !item.querySelector) return null;
    return item.querySelector(".hierarchy-children");
  }

  function setExpanded(item, expanded) {
    if (!item || item.getAttribute("aria-expanded") == null) return false;
    item.setAttribute("aria-expanded", expanded ? "true" : "false");
    const group = childGroup(item);
    if (group) group.hidden = !expanded;
    return true;
  }

  function isOpen(item) {
    return item.getAttribute("aria-expanded") === "true";
  }

  function isItemVisible(item, root) {
    let parent = item.parentElement;
    while (parent && parent !== root) {
      if (parent.classList && parent.classList.contains("hierarchy-children") && parent.hidden) {
        return false;
      }
      parent = parent.parentElement;
    }
    return true;
  }

  function visibleItems(root) {
    const all = root.querySelectorAll('[role="treeitem"]');
    return Array.prototype.filter.call(all, function (item) {
      return isItemVisible(item, root);
    });
  }

  function focusItem(items, index) {
    if (!items.length) return;
    const target = items[Math.max(0, Math.min(items.length - 1, index))];
    Array.prototype.forEach.call(items, function (item) {
      item.setAttribute("tabindex", item === target ? "0" : "-1");
    });
    if (target && typeof target.focus === "function") target.focus();
  }

  function parentItem(item, root) {
    let parent = item.parentElement;
    while (parent && parent !== root) {
      if (parent.getAttribute && parent.getAttribute("role") === "treeitem") return parent;
      parent = parent.parentElement;
    }
    return null;
  }

  function onTreeKeydown(event) {
    const root = document.getElementById("tree-view");
    if (!root) return;
    const item = event.target.closest && event.target.closest('[role="treeitem"]');
    if (!item || !root.contains(item)) return;
    const items = visibleItems(root);
    const index = items.indexOf(item);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      focusItem(items, index + 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      focusItem(items, index - 1);
    } else if (event.key === "Home") {
      event.preventDefault();
      focusItem(items, 0);
    } else if (event.key === "End") {
      event.preventDefault();
      focusItem(items, items.length - 1);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      if (item.getAttribute("aria-expanded") === "false") {
        setExpanded(item, true);
      } else {
        const child = visibleItems(root).filter(function (candidate) {
          return parentItem(candidate, root) === item;
        })[0];
        if (child) focusItem(visibleItems(root), visibleItems(root).indexOf(child));
      }
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      if (item.getAttribute("aria-expanded") === "true") {
        setExpanded(item, false);
      } else {
        const parent = parentItem(item, root);
        if (parent) focusItem(visibleItems(root), visibleItems(root).indexOf(parent));
      }
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openHierarchyObjective(item.getAttribute("data-objective-id"));
    }
  }

  function onTreeClick(event) {
    const toggle = event.target.closest && event.target.closest("[data-hierarchy-toggle]");
    if (toggle) {
      const item = toggle.closest('[role="treeitem"]');
      if (item) setExpanded(item, !isOpen(item));
      return;
    }
    const row = event.target.closest && event.target.closest(".hierarchy-node-row");
    if (row) {
      const item = row.closest('[role="treeitem"]');
      if (item) openHierarchyObjective(item.getAttribute("data-objective-id"));
      return;
    }
    const open = event.target.closest && event.target.closest(".alignment-open");
    if (open) openHierarchyObjective(open.getAttribute("data-objective-id"));
  }

  function initLevelFilter() {
    const select = document.getElementById("goals-level-filter");
    if (!select) return;
    select.value = app.normalizeLevel(state.filters && state.filters.level) || "all";
    select.addEventListener("change", function () {
      const level = app.normalizeLevel(select.value);
      state.filters.level = level || "all";
      if (typeof app.loadObjectives === "function") app.loadObjectives();
      if (typeof window.loadGoalsStats === "function") window.loadGoalsStats();
      if (typeof app.announce === "function") {
        app.announce(level
          ? t("goals-level-filter-applied", "Objectives filtered by { $level }.", {
            level: app.levelLabel(level),
          })
          : t("goals-level-filter-cleared", "Showing objectives of every level."));
      }
    });
  }

  // The period selector used to `hx-get` the JSON API into the sidebar, which
  // rendered the payload as text. It now narrows the same objectives request as
  // the level filter.
  function initPeriodFilter() {
    const select = document.getElementById("period-select");
    if (!select) return;
    ["hx-get", "hx-trigger", "hx-target", "hx-swap", "hx-include"].forEach(function (name) {
      select.removeAttribute(name);
    });
    if (!select.querySelector('option[value="all"]')) {
      const option = document.createElement("option");
      option.value = "all";
      option.textContent = t("goals-period-all", "All periods");
      select.insertBefore(option, select.firstChild);
    }
    const current = String((state.filters && state.filters.period) || "");
    select.value = current && current !== "all" ? current : "all";
    // #4219 — initPeriodFilter adds/selects "all" after 06_boot's first
    // loadGoalsStats ran, so sync the period badge and dashboard with the
    // effective initial selection (including All periods) here.
    if (typeof window.loadGoalsStats === "function") window.loadGoalsStats();
    select.addEventListener("change", function () {
      const value = String(select.value || "all");
      state.filters.period = value === "all" ? "" : value;
      if (typeof app.loadObjectives === "function") app.loadObjectives();
      if (typeof window.loadGoalsStats === "function") window.loadGoalsStats();
    });
  }

  function init() {
    initLevelFilter();
    initPeriodFilter();
    const tree = document.getElementById("tree-view");
    if (tree) {
      tree.addEventListener("keydown", onTreeKeydown);
      tree.addEventListener("click", onTreeClick);
    }
    document.addEventListener("click", function (event) {
      const retry = event.target.closest && event.target.closest("[data-hierarchy-retry]");
      if (retry) loadHierarchy();
    });
    const reload = function () {
      if (state.hierarchy !== null && state.hierarchy !== undefined) loadHierarchy();
    };
    if (document.body) {
      document.body.addEventListener("objectiveCreated", reload);
      document.body.addEventListener("objectiveUpdated", reload);
      document.body.addEventListener("objectiveDeleted", reload);
    }
    if (state.currentView === "tree") loadHierarchy();
  }

  Object.assign(app, {
    loadHierarchy,
    openHierarchyObjective,
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(window.__gbGoals = window.__gbGoals || {});
