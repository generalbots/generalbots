// #3251 — the four-level goals hierarchy (company → department → team →
// individual), the typed unit contract the server enforces
// (`botanalytics/src/goals/hierarchy.rs`) and the read shapes it answers with.
//
// Everything here is pure: the forms, the header filter and the by-level view
// all ask this module for the same answer, so the client and the server refuse
// the same request for the same reason (`unit_required`/`unit_not_allowed`,
// answered by the API as `422 illegal_hierarchy`).
(function (app) {
  "use strict";

  const { state, t, escapeHtml, humanizeText } = app;

  const LEVELS = ["company", "department", "team", "individual"];

  // Full catalog keys per level. Built as literals (never `"goals-level-" +
  // level`) so the i18n gate sees the keys the UI really asks for.
  const LEVEL_LABEL_KEY = {
    company: "goals-level-company",
    department: "goals-level-department",
    team: "goals-level-team",
    individual: "goals-level-individual",
  };

  const LEVEL_HELP_KEY = {
    company: "goals-level-help-company",
    department: "goals-level-help-department",
    team: "goals-level-help-team",
    individual: "goals-level-help-individual",
  };

  const LEVEL_EMPTY_KEY = {
    company: "goals-level-empty-company",
    department: "goals-level-empty-department",
    team: "goals-level-empty-team",
    individual: "goals-level-empty-individual",
  };

  const LEVEL_FALLBACK = {
    company: "Company",
    department: "Department",
    team: "Team",
    individual: "Individual",
  };

  const LEVEL_HELP_FALLBACK = {
    company: "Aligned with the whole organization. It cannot carry a department or a team.",
    department: "Belongs to one department. A team must not be set.",
    team: "Belongs to one department and one team.",
    individual: "Personal objective. The units are optional context.",
  };

  // The empty-state sentence of each level, used by the by-level sections and
  // by the filtered objective list, so both say the same thing.
  const LEVEL_EMPTY_FALLBACK = {
    company: "No company objectives yet.",
    department: "No department objectives yet.",
    team: "No team objectives yet.",
    individual: "No individual objectives yet.",
  };

  // Strict on the four documented labels; anything else (`division`, an empty
  // option) is not a level and must never be sent as one.
  function normalizeLevel(value) {
    const text = String(value == null ? "" : value).trim().toLowerCase();
    return LEVELS.indexOf(text) === -1 ? "" : text;
  }

  function levelLabel(level) {
    const key = normalizeLevel(level);
    if (!key) return t("goals-level-unknown", "Unknown level");
    return t(LEVEL_LABEL_KEY[key], LEVEL_FALLBACK[key]);
  }

  function levelHelp(level) {
    const key = normalizeLevel(level) || "individual";
    return t(LEVEL_HELP_KEY[key], LEVEL_HELP_FALLBACK[key]);
  }

  function levelEmpty(level) {
    const key = normalizeLevel(level) || "individual";
    return t(LEVEL_EMPTY_KEY[key], LEVEL_EMPTY_FALLBACK[key]);
  }

  function levelOptions(selected, allLabelKey, allLabelFallback) {
    const options = [];
    if (allLabelKey) {
      const value = "all";
      options.push({ value: value, label: t(allLabelKey, allLabelFallback) });
    }
    LEVELS.forEach(function (level) {
      options.push({ value: level, label: levelLabel(level) });
    });
    return options.map(function (option) {
      const isSelected = normalizeLevel(selected) === option.value ||
        (selected === "all" && option.value === "all");
      return '<option value="' + escapeHtml(option.value) + '"' +
        (isSelected ? " selected" : "") + ">" + escapeHtml(option.label) + "</option>";
    }).join("");
  }

  // The level → unit contract, mirrored from `validate_level_units`. Returns the
  // machine reason the API would answer with, plus the field that owns it.
  function validateLevelUnits(level, departmentId, teamId) {
    const normalizedLevel = normalizeLevel(level);
    if (!normalizedLevel && String(level == null ? "" : level).trim()) {
      return { ok: false, reason: "unknown_level", field: "level" };
    }
    const department = String(departmentId == null ? "" : departmentId).trim();
    const team = String(teamId == null ? "" : teamId).trim();
    switch (normalizedLevel || "individual") {
      case "company":
        if (department || team) {
          return {
            ok: false,
            reason: "unit_not_allowed",
            field: department ? "department_id" : "team_id",
          };
        }
        return { ok: true };
      case "department":
        if (!department) {
          return { ok: false, reason: "unit_required", field: "department_id" };
        }
        if (team) {
          return { ok: false, reason: "unit_not_allowed", field: "team_id" };
        }
        return { ok: true };
      case "team":
        if (!department) {
          return { ok: false, reason: "unit_required", field: "department_id" };
        }
        if (!team) {
          return { ok: false, reason: "unit_required", field: "team_id" };
        }
        return { ok: true };
      // An individual objective is owner-based and may carry its units as
      // context.
      default:
        return { ok: true };
    }
  }

  // The server's refusal reason → the catalogue key that explains it.
  function levelErrorKey(reason) {
    switch (String(reason == null ? "" : reason)) {
      case "unit_required":
        return "goals-level-error-unit-required";
      case "unit_not_allowed":
        return "goals-level-error-unit-not-allowed";
      case "unknown_level":
        return "goals-level-error-unknown";
      case "cross_level":
        return "goals-level-error-cross-level";
      case "cross_department":
        return "goals-level-error-cross-department";
      case "cross_team":
        return "goals-level-error-cross-team";
      case "cross_owner":
        return "goals-level-error-cross-owner";
      default:
        return "goals-level-error-generic";
    }
  }

  const LEVEL_ERROR_FALLBACK = {
    "goals-level-error-unit-required":
      "This level needs its unit: a department, and a team for team objectives.",
    "goals-level-error-unit-not-allowed":
      "This level cannot carry a department or a team.",
    "goals-level-error-unknown": "That hierarchy level is not one of the four levels.",
    "goals-level-error-cross-level": "The parent objective accepts a different level.",
    "goals-level-error-cross-department": "The parent objective belongs to another department.",
    "goals-level-error-cross-team": "The parent objective belongs to another team.",
    "goals-level-error-cross-owner": "The parent objective belongs to another owner.",
    "goals-level-error-generic": "The hierarchy change was refused.",
  };

  function levelErrorText(reason) {
    const key = levelErrorKey(reason);
    return t(key, LEVEL_ERROR_FALLBACK[key]);
  }

  // `GET /api/goals/objectives` narrowed by the header filters. Search stays
  // client-side (`02_shell.match`), so the query never carries it.
  function objectivesQuery(filters) {
    const source = filters || state.filters || {};
    const params = [];
    const level = normalizeLevel(source.level);
    if (level) params.push("level=" + encodeURIComponent(level));
    const period = String(source.period == null ? "" : source.period).trim();
    if (period && period !== "all") params.push("period=" + encodeURIComponent(period));
    const status = String(source.status == null ? "" : source.status).trim();
    if (status && status !== "all") params.push("status=" + encodeURIComponent(status));
    const owner = String(source.owner == null ? "" : source.owner).trim();
    if (owner && owner !== "all") params.push("owner_id=" + encodeURIComponent(owner));
    return "/api/goals/objectives" + (params.length ? "?" + params.join("&") : "");
  }

  // The dashboard read uses the same scope as the objective list: period,
  // level and owner. Status is the tile dimension (the At Risk tile drills into
  // `?status=at_risk`), so it is deliberately not sent here.
  function dashboardQuery(filters) {
    const source = filters || state.filters || {};
    const params = [];
    const level = normalizeLevel(source.level);
    if (level) params.push("level=" + encodeURIComponent(level));
    const period = String(source.period == null ? "" : source.period).trim();
    if (period && period !== "all") params.push("period=" + encodeURIComponent(period));
    const owner = String(source.owner == null ? "" : source.owner).trim();
    if (owner && owner !== "all") params.push("owner_id=" + encodeURIComponent(owner));
    return "/api/goals/dashboard" + (params.length ? "?" + params.join("&") : "");
  }

  // The by-level read carries the four groups in company → department → team →
  // individual order even when a group is empty, so the view renders four
  // labelled sections without guessing which one is missing. This normalizer
  // keeps that promise for a partial or malformed payload.
  function emptyHierarchy() {
    return {
      levels: LEVELS.map(function (level) {
        return { level: level, objectives: [] };
      }),
    };
  }

  function mergeHierarchy(payload) {
    const hierarchy = emptyHierarchy();
    const groups = payload && Array.isArray(payload.levels) ? payload.levels : [];
    groups.forEach(function (group) {
      const level = normalizeLevel(group && group.level);
      if (!level) return;
      const slot = hierarchy.levels.filter(function (entry) { return entry.level === level; })[0];
      if (!slot) return;
      const roots = group && Array.isArray(group.objectives) ? group.objectives : [];
      slot.objectives = roots.filter(function (node) {
        return node && typeof node === "object";
      });
    });
    return hierarchy;
  }

  function nodeObjective(node) {
    if (!node || typeof node !== "object") return null;
    return node.objective && typeof node.objective === "object" ? node.objective : node;
  }

  function nodeChildren(node) {
    return node && Array.isArray(node.children) ? node.children : [];
  }

  // Depth-first order of the whole forest, with the depth of each node. The
  // flat alignment list is this order, so both views tell the same story.
  function flattenHierarchy(hierarchy) {
    const out = [];
    function walk(node, depth) {
      const objective = nodeObjective(node);
      if (!objective) return;
      out.push({ objective: objective, depth: depth });
      nodeChildren(node).forEach(function (child) { walk(child, depth + 1); });
    }
    (hierarchy && hierarchy.levels ? hierarchy.levels : []).forEach(function (group) {
      (group.objectives || []).forEach(function (root) { walk(root, 0); });
    });
    return out;
  }

  function hierarchyCount(hierarchy) {
    return flattenHierarchy(hierarchy).length;
  }

  function indexHierarchy(hierarchy) {
    const index = {};
    flattenHierarchy(hierarchy).forEach(function (entry) {
      if (entry.objective.id) index[String(entry.objective.id)] = entry.objective;
    });
    return index;
  }

  // 0–1 score → whole percent; falls back to the stored progress when the
  // objective has no score yet (an older row).
  function nodeScore(objective) {
    if (!objective) return 0;
    const score = Number(objective.score);
    if (Number.isFinite(score)) {
      return Math.max(0, Math.min(100, Math.round(score * 100)));
    }
    if (typeof app.progressPercent === "function") return app.progressPercent(objective);
    const progress = Number(objective.progress);
    if (!Number.isFinite(progress)) return 0;
    return Math.max(0, Math.min(100, Math.round(progress <= 1 ? progress * 100 : progress)));
  }

  // Status labels come from the API vocabulary (`at_risk`, `on_track`); the
  // underscore is what makes them unreadable in a badge.
  function statusText(status) {
    const text = humanizeText(status);
    if (!text) return "";
    const words = text.replace(/[_-]+/g, " ").trim();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  // Unit ids already present in the loaded objectives, offered as suggestions.
  // Never invented: an empty list means the workspace has no unit yet.
  function unitSuggestions(key) {
    const seen = {};
    const out = [];
    const push = function (value) {
      const id = String(value == null ? "" : value).trim();
      if (!id || seen[id]) return;
      seen[id] = true;
      out.push(id);
    };
    (state.objectives || []).forEach(function (objective) { push(objective && objective[key]); });
    const hierarchy = state.hierarchy;
    flattenHierarchy(hierarchy).forEach(function (entry) { push(entry.objective && entry.objective[key]); });
    return out;
  }

  Object.assign(app, {
    hierarchyLevels: LEVELS,
    normalizeLevel,
    levelLabel,
    levelHelp,
    levelEmpty,
    levelOptions,
    validateLevelUnits,
    levelErrorKey,
    levelErrorText,
    objectivesQuery,
    dashboardQuery,
    emptyHierarchy,
    mergeHierarchy,
    nodeObjective,
    nodeChildren,
    flattenHierarchy,
    hierarchyCount,
    indexHierarchy,
    nodeScore,
    statusText,
    unitSuggestions,
  });
})(window.__gbGoals = window.__gbGoals || {});
