"use strict";
/*
 * #4110 — dependency graph model for the Tasks inspector.
 *
 * Pure functions over the canonical prerequisite edges (`tasks.dependencies`
 * = the tasks a task is blocked by). No DOM and no network: the controller and
 * the offline regression both consume this module.
 */
(function (window) {
  var D = window.GBTasksTimelineData;

  function t(key, fallback, params) {
    if (D && typeof D.t === "function") return D.t(key, fallback, params);
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function dependencyId(value) {
    if (typeof value === "string" || typeof value === "number") return String(value);
    if (!value || typeof value !== "object") return "";
    return String(value.id || value.task_id || value.depends_on_task_id || value.predecessor_id || "");
  }

  /* A row may carry UUID strings or dependency objects; normalize both. */
  function normalizeDependencies(task) {
    var raw = task && task.dependencies;
    if (!Array.isArray(raw)) return [];
    var seen = {};
    var out = [];
    raw.forEach(function (entry) {
      var id = dependencyId(entry);
      if (!id || seen[id]) return;
      seen[id] = true;
      out.push(id);
    });
    return out;
  }

  function indexTasks(tasks) {
    var index = {};
    (Array.isArray(tasks) ? tasks : []).forEach(function (task) {
      if (!task || !task.id) return;
      var id = String(task.id);
      index[id] = {
        id: id,
        title: String(task.title || ""),
        status: String(task.status || ""),
        dependencies: normalizeDependencies(task)
      };
    });
    return index;
  }

  function tasksIn(index) {
    return Object.keys(index).map(function (id) { return index[id]; });
  }

  function linkFor(index, id) {
    var found = index[id];
    return {
      id: String(id),
      title: found ? found.title : "",
      status: found ? found.status : "",
      available: Boolean(found)
    };
  }

  /* Same edges, two readings: what this task waits for, and what waits for it. */
  function linkModel(index, taskId) {
    var id = String(taskId);
    var task = index[id] || { id: id, dependencies: [] };
    return {
      upstream: task.dependencies.map(function (dep) { return linkFor(index, dep); }),
      downstream: tasksIn(index).filter(function (candidate) {
        return candidate.id !== id && candidate.dependencies.indexOf(id) >= 0;
      }).map(function (candidate) { return linkFor(index, candidate.id); })
    };
  }

  /* Canonical walk: candidate -> the tasks it waits for -> ... -> task.
     Returns [candidate, ..., task] or null. */
  function pathFollowingPrerequisites(index, candidateId, taskId) {
    var start = String(candidateId || "");
    var target = String(taskId || "");
    if (!start || !target) return null;
    var previous = {};
    previous[start] = null;
    var queue = [start];
    while (queue.length) {
      var id = queue.shift();
      var deps = (index[id] && index[id].dependencies) || [];
      for (var i = 0; i < deps.length; i += 1) {
        var dep = deps[i];
        if (Object.prototype.hasOwnProperty.call(previous, dep)) continue;
        previous[dep] = id;
        if (dep === target) {
          var chain = [];
          var cursor = target;
          while (cursor !== null && typeof cursor !== "undefined") {
            chain.unshift(cursor);
            cursor = previous[cursor];
          }
          return chain;
        }
        queue.push(dep);
      }
    }
    return null;
  }

  function cycleForSet(index, taskId, links) {
    var adjacency = {};
    tasksIn(index).forEach(function (task) { adjacency[task.id] = task.dependencies.slice(); });
    adjacency[String(taskId)] = (links || []).slice();
    var stack = [];
    var onStack = {};
    var visited = {};

    function walk(id) {
      if (onStack[id]) {
        var at = stack.indexOf(id);
        if (at < 0) at = 0;
        return stack.slice(at).concat(id);
      }
      if (visited[id]) return null;
      visited[id] = true;
      onStack[id] = true;
      stack.push(id);
      var deps = adjacency[id] || [];
      for (var i = 0; i < deps.length; i += 1) {
        var found = walk(deps[i]);
        if (found) return found;
      }
      stack.pop();
      onStack[id] = false;
      return null;
    }

    return walk(String(taskId));
  }

  function validateSet(index, taskId, links) {
    var id = String(taskId);
    var seen = {};
    for (var i = 0; i < links.length; i += 1) {
      var candidate = String(links[i]);
      if (candidate === id) return { ok: false, code: "self", cycle: [id, id] };
      if (seen[candidate]) return { ok: false, code: "duplicate", cycle: [candidate, candidate] };
      seen[candidate] = true;
    }
    var cycle = cycleForSet(index, id, links);
    if (cycle) return { ok: false, code: "cycle", cycle: cycle };
    return { ok: true, code: "", cycle: [] };
  }

  function validateAdd(index, taskId, links, candidateId) {
    var id = String(taskId);
    var candidate = String(candidateId || "");
    if (!candidate) return { ok: false, code: "unavailable", cycle: [candidate] };
    if (candidate === id) return { ok: false, code: "self", cycle: [id, id] };
    if (links.indexOf(candidate) >= 0) {
      return { ok: false, code: "duplicate", cycle: [candidate, candidate] };
    }
    if (!index[candidate]) return { ok: false, code: "unavailable", cycle: [candidate] };
    var chain = pathFollowingPrerequisites(index, candidate, id);
    if (chain) return { ok: false, code: "cycle", cycle: [id].concat(chain) };
    return validateSet(index, id, links.concat([candidate]));
  }

  function searchTasks(index, taskId, links, query) {
    var needle = String(query || "").trim().toLowerCase();
    if (!needle) return [];
    var excluded = {};
    excluded[String(taskId)] = true;
    (links || []).forEach(function (id) { excluded[String(id)] = true; });
    var results = tasksIn(index).filter(function (task) {
      if (excluded[task.id]) return false;
      return task.title.toLowerCase().indexOf(needle) >= 0 ||
        task.id.toLowerCase().indexOf(needle) >= 0;
    });
    results.sort(function (a, b) {
      var byTitle = a.title.localeCompare(b.title);
      return byTitle !== 0 ? byTitle : a.id.localeCompare(b.id);
    });
    return results.slice(0, 8);
  }

  function cycleText(index, cycle) {
    return (cycle || []).map(function (id) {
      var found = index[id];
      return found && found.title ? found.title : t("tasks-dependency-unavailable", "Unavailable task");
    }).join(" \u2192 ");
  }

  function sameSet(a, b) {
    var left = Array.isArray(a) ? a : [];
    var right = Array.isArray(b) ? b : [];
    if (left.length !== right.length) return false;
    var counts = {};
    left.forEach(function (id) { counts[id] = (counts[id] || 0) + 1; });
    for (var i = 0; i < right.length; i += 1) {
      var id = right[i];
      if (!counts[id]) return false;
      counts[id] -= 1;
    }
    return true;
  }

  function draftCount(draft) {
    var counts = {};
    draft.baseline.forEach(function (id) { counts[id] = (counts[id] || 0) + 1; });
    var count = 0;
    draft.links.forEach(function (id) {
      if (counts[id]) counts[id] -= 1;
      else count += 1;
    });
    Object.keys(counts).forEach(function (id) { count += counts[id]; });
    return count;
  }

  window.GBTasksDependenciesModel = {
    t: t,
    normalizeDependencies: normalizeDependencies,
    indexTasks: indexTasks,
    linkFor: linkFor,
    linkModel: linkModel,
    pathFollowingPrerequisites: pathFollowingPrerequisites,
    validateAdd: validateAdd,
    validateSet: validateSet,
    searchTasks: searchTasks,
    cycleText: cycleText,
    sameSet: sameSet,
    draftCount: draftCount
  };
})(window);
