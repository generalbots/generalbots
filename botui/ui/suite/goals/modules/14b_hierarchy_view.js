// #3251 — the by-level hierarchy view: four labelled sections (company,
// department, team, individual), each a real ARIA tree with nested objectives,
// plus the flat alignment list built from the same forest.
//
// The previous Tree tab pointed `hx-get` at `/api/goals/alignment`, so the raw
// JSON was dumped into `.alignment-tree`. Nothing here is invented: a section
// with no root renders its own empty sentence and a failed read renders the
// "Hierarchy unavailable" state with a retry.
(function (app) {
  "use strict";

  const { state, t, escapeHtml } = app;

  function sectionHeadingId(level) {
    return "hierarchy-heading-" + level;
  }

  function nodeAriaLabel(objective, score) {
    return t(
      "goals-hierarchy-node-label",
      "{ $title }, { $status }, { $level }, score { $score }%",
      {
        title: objective.title || "",
        status: app.statusText(objective.status),
        level: app.levelLabel(objective.level),
        score: score,
      },
    );
  }

  function nodeHtml(node, level, depth) {
    const objective = app.nodeObjective(node);
    if (!objective || !objective.id) return "";
    const children = app.nodeChildren(node);
    const score = app.nodeScore(objective);
    const status = String(objective.status || "draft");
    const hasChildren = children.length > 0;
    const id = escapeHtml(objective.id);
    const childrenHtml = hasChildren
      ? '<ul class="hierarchy-children" role="group">' +
        children.map(function (child) { return nodeHtml(child, level, depth + 1); }).join("") +
        "</ul>"
      : "";
    return (
      '<li class="hierarchy-node" role="treeitem" data-objective-id="' + id +
      '" data-level="' + escapeHtml(level) + '" aria-level="' + (depth + 1) + '"' +
      (hasChildren ? ' aria-expanded="true"' : "") +
      ' tabindex="-1" aria-label="' + escapeHtml(nodeAriaLabel(objective, score)) + '">' +
        '<div class="hierarchy-node-row">' +
          (hasChildren
            ? '<span class="hierarchy-toggle" aria-hidden="true" data-hierarchy-toggle="true"></span>'
            : '<span class="hierarchy-toggle is-leaf" aria-hidden="true"></span>') +
          '<span class="hierarchy-node-title">' + escapeHtml(objective.title || "") + "</span>" +
          '<span class="hierarchy-node-status" data-status="' + escapeHtml(status) + '">' +
            escapeHtml(app.statusText(status)) + "</span>" +
          '<span class="hierarchy-node-score" aria-hidden="true">' + score + "%</span>" +
        "</div>" +
        childrenHtml +
      "</li>"
    );
  }

  function sectionHtml(group) {
    const level = group.level;
    const label = app.levelLabel(level);
    const roots = group.objectives || [];
    const body = roots.length
      ? '<ul class="hierarchy-tree" role="tree" aria-label="' + escapeHtml(label) + '">' +
        roots.map(function (root) { return nodeHtml(root, level, 0); }).join("") +
        "</ul>"
      : '<p class="hierarchy-empty">' + escapeHtml(app.levelEmpty(level)) + "</p>";
    return (
      '<section class="hierarchy-section" data-level="' + escapeHtml(level) +
      '" aria-labelledby="' + sectionHeadingId(level) + '">' +
        '<h3 class="hierarchy-section-title" id="' + sectionHeadingId(level) + '">' +
          escapeHtml(label) +
          '<span class="hierarchy-count" aria-hidden="true">' + roots.length + "</span>" +
        "</h3>" +
        body +
      "</section>"
    );
  }

  // The four sections always render in company → department → team →
  // individual order, empty or not.
  function hierarchyHtml(hierarchy) {
    const groups = hierarchy && Array.isArray(hierarchy.levels) ? hierarchy.levels : [];
    return groups.map(sectionHtml).join("");
  }

  function alignmentListHtml(hierarchy) {
    const rows = app.flattenHierarchy(hierarchy);
    if (!rows.length) {
      return '<li class="alignment-empty">' +
        escapeHtml(t("goals-hierarchy-no-objectives", "This hierarchy has no objectives yet.")) +
        "</li>";
    }
    return rows.map(function (row) {
      const objective = row.objective;
      const score = app.nodeScore(objective);
      return (
        '<li class="alignment-item" data-depth="' + (row.depth > 3 ? 3 : row.depth) +
        '" data-objective-id="' + escapeHtml(objective.id) + '">' +
          '<button type="button" class="alignment-open" data-objective-id="' +
            escapeHtml(objective.id) + '">' + escapeHtml(objective.title || "") + "</button>" +
          '<span class="alignment-level">' + escapeHtml(app.levelLabel(objective.level)) + "</span>" +
          '<span class="alignment-status" data-status="' + escapeHtml(String(objective.status || "")) + '">' +
            escapeHtml(app.statusText(objective.status)) + "</span>" +
          '<span class="alignment-score">' + score + "%</span>" +
        "</li>"
      );
    }).join("");
  }

  function hierarchyErrorHtml() {
    return (
      '<div class="hierarchy-error" role="alert">' +
        '<p class="hierarchy-error-title">' +
          escapeHtml(t("goals-hierarchy-unavailable", "Hierarchy unavailable.")) + "</p>" +
        '<p class="hierarchy-error-hint">' +
          escapeHtml(t(
            "goals-hierarchy-unavailable-hint",
            "The hierarchy could not be loaded. Check the service and try again.",
          )) + "</p>" +
        '<button type="button" class="btn-runs" data-hierarchy-retry="true">' +
          escapeHtml(t("goals-hierarchy-retry", "Try again")) + "</button>" +
      "</div>"
    );
  }

  function hierarchyLoadingHtml() {
    return '<p class="loading-placeholder">' +
      escapeHtml(t("goals-hierarchy-loading", "Loading hierarchy…")) + "</p>";
  }

  // The objective list and the by-level sections explain an empty level the
  // same way; the search message still wins when a search is active.
  function objectivesEmptyMessage() {
    const searching = !!String((state && state.search) || "").trim();
    if (searching) return t("goals-search-empty", "No objective matches that search.");
    const level = app.normalizeLevel(state && state.filters && state.filters.level);
    if (level) return app.levelEmpty(level);
    return t("goals-no-objectives", "No objectives yet");
  }

  Object.assign(app, {
    hierarchyHtml,
    alignmentListHtml,
    hierarchyErrorHtml,
    hierarchyLoadingHtml,
    objectivesEmptyMessage,
  });
})(window.__gbGoals = window.__gbGoals || {});
