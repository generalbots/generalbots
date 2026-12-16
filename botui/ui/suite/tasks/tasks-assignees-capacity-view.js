// #4111 — weekly capacity preview for the Tasks assignee picker.
//
// The pure arithmetic lives in tasks-assignees-capacity.js. This view module
// loads the branch's tasks, people and approved leave, renders the localized
// preview and lets a lead compare candidates. Switching a candidate or typing
// an estimate only refreshes the preview: nothing here writes an assignment.
(function (window) {
  "use strict";

  var model = window.GBTasksCapacity;
  var MAX_CANDIDATES = 3;
  function interpolate(text, params) {
    return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name])
        : token;
    });
  }
  function T(key, fallback, params) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback, params || {})
      : interpolate(fallback == null ? key : fallback, params);
  }
  function n(value, fallback) {
    var parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : fallback;
  }
  function describe(preview, options) {
    var opts = options || {};
    var totals = preview.totals;
    var format = model.formatHours;
    var lines = [];
    preview.weeks.forEach(function (week, index) {
      var title = index === 0 ? "tasks-capacity-title" : "tasks-capacity-week2";
      lines.push({
        kind: "week",
        key: title,
        text: T(title, index === 0 ? "This week" : "Next week"),
        start: week.start,
        end: week.end,
        metrics: [
          T("tasks-capacity-available", "{hours} available", { hours: format(week.capacity) }),
          T("tasks-capacity-committed", "{hours} committed", { hours: format(week.committed) }),
          T("tasks-capacity-free", "{hours} free", { hours: format(week.free) }),
        ],
        projection: week.proposed > 0
          ? T("tasks-capacity-projected", "After assigning {hours}: {committed} committed, {over} over", {
            hours: format(week.proposed),
            committed: format(week.projected),
            over: format(week.over),
          })
          : "",
        unknown: week.unknownCount > 0
          ? T("tasks-capacity-unknown", "{count} task(s) without estimate", { count: week.unknownCount })
          : "",
        blocked: week.blockedCount > 0
          ? T("tasks-capacity-blocked", "{count} blocked task(s) · {hours} reserved", {
            count: week.blockedCount,
            hours: format(week.blocked),
          })
          : "",
      });
    });
    if (totals.proposed > 0 && preview.weeks.length > 1) {
      lines.push({
        kind: "total",
        text: T("tasks-capacity-total-over", "Over {weeks} weeks: {committed} committed, {over} over", {
          weeks: preview.weeks.length,
          committed: format(totals.projected),
          over: format(totals.over),
        }),
      });
    }
    if (opts.unassigned !== false) {
      var unassigned = preview.unassigned;
      var text = T("tasks-capacity-unassigned", "{count} unassigned task(s)", { count: unassigned.count });
      if (unassigned.hours > 0) {
        text += " · " + T("tasks-capacity-unassigned-hours", "{hours} unassigned hours", {
          hours: format(unassigned.hours),
        });
      }
      if (unassigned.unknownCount > 0) {
        text += " · " + T("tasks-capacity-unknown", "{count} task(s) without estimate", {
          count: unassigned.unknownCount,
        });
      }
      lines.push({ kind: "unassigned", text: text });
    }
    return lines;
  }
  function headers() {
    var base = { Accept: "application/json" };
    if (typeof window.authHeaders === "function") return window.authHeaders(base);
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      return window.GBShared.auth.headers(base);
    }
    return base;
  }
  function fetchJson(url) {
    if (typeof window.fetch !== "function") return Promise.resolve(null);
    return window.fetch(url, { credentials: "same-origin", headers: headers() })
      .then(function (response) {
        if (!response || !response.ok) return null;
        return response.json().catch(function () { return null; });
      })
      .catch(function () { return null; });
  }
  var cache = { at: 0, tasks: [], people: [], timeOff: [], error: null, loading: null };
  function loadData(force) {
    if (!force && cache.at && Date.now() - cache.at < 60000) return Promise.resolve(cache);
    if (cache.loading) return cache.loading;
    cache.loading = Promise.all([
      fetchJson("/api/tasks"),
      fetchJson("/api/people?limit=200"),
      fetchJson("/api/people/time-off?limit=200"),
    ]).then(function (results) {
      var tasks = results[0] && Array.isArray(results[0].tasks) ? results[0].tasks : null;
      var people = Array.isArray(results[1]) ? results[1] : (results[1] && results[1].people) || [];
      var timeOff = Array.isArray(results[2]) ? results[2] : (results[2] && results[2].time_off) || [];
      cache.error = tasks === null ? new Error("tasks unavailable") : null;
      cache.tasks = tasks || [];
      cache.people = people;
      cache.timeOff = timeOff;
      cache.at = Date.now();
      cache.loading = null;
      return cache;
    });
    return cache.loading;
  }

  function personForUser(people, user) {
    if (!user) return null;
    for (var index = 0; index < (people || []).length; index += 1) {
      var person = people[index];
      if (person && person.user_id && String(person.user_id) === String(user.id)) return person;
      if (person && user.email && String(person.email || "").toLowerCase() === String(user.email).toLowerCase()) {
        return person;
      }
    }
    return null;
  }

  function tasksForUser(tasks, userId, excludedId) {
    return (tasks || []).filter(function (task) {
      if (!task || String(task.assignee_id || "") !== String(userId)) return false;
      if (excludedId && String(task.id) === String(excludedId)) return false;
      return true;
    });
  }

  function unassignedTasks(tasks) {
    return (tasks || []).filter(function (task) {
      return task && !task.assignee_id;
    });
  }

  function capacityInputFor(user, options, source) {
    var opts = options || {};
    var person = personForUser(source.people, user);
    return {
      weekStart: opts.weekStart,
      weeks: opts.weeks,
      workingHours: model.weeklyHoursFor(person),
      personId: person && person.id,
      timeOff: source.timeOff,
      tasks: tasksForUser(source.tasks, user && user.id, opts.excludedTaskId),
      unassignedTasks: unassignedTasks(source.tasks),
      proposal: opts.proposal,
      carryoverHours: opts.carryoverHours,
      blockedPolicy: opts.blockedPolicy,
    };
  }

  function previewFor(assigneeId, users, options, data) {
    var user = (users || []).filter(function (candidate) {
      return String(candidate.id) === String(assigneeId);
    })[0];
    return model.compute(capacityInputFor(user, options, data || cache));
  }

  function candidateList(users, selectedId, options, data) {
    var source = data || cache;
    var candidates = [];
    (users || []).forEach(function (user) {
      if (!user || String(user.id) === String(selectedId)) return;
      var preview = model.compute(capacityInputFor(user, options, source));
      candidates.push({
        id: user.id,
        label: user.label || user.username || user.email || "",
        free: preview.totals.freeAfter,
        over: preview.totals.over,
        unknownCount: preview.totals.unknownCount,
      });
    });
    candidates.sort(function (a, b) {
      if (a.over !== b.over) return a.over - b.over;
      return b.free - a.free;
    });
    return candidates.slice(0, MAX_CANDIDATES);
  }

  function textElement(tag, className, text) {
    var element = window.document.createElement(tag);
    if (className) element.className = className;
    if (text != null) element.textContent = text;
    return element;
  }

  function rangeLabel(week) {
    var lang = (window.document.documentElement && window.document.documentElement.lang) || "en";
    try {
      var formatter = new Intl.DateTimeFormat(lang, { month: "short", day: "numeric" });
      var last = new Date(week.end.getTime());
      last.setDate(last.getDate() - 1);
      return formatter.format(week.start) + " – " + formatter.format(last);
    } catch (error) {
      return week.start.toISOString().slice(0, 10) + " – " + week.end.toISOString().slice(0, 10);
    }
  }

  function render(target, preview, options) {
    if (!target) return;
    var opts = options || {};
    target.textContent = "";
    describe(preview, { unassigned: opts.unassigned !== false }).forEach(function (line) {
      if (line.kind === "week") {
        var head = textElement("div", "task-capacity-head");
        head.appendChild(textElement("span", "task-capacity-title", line.text));
        head.appendChild(textElement("span", "task-capacity-range", rangeLabel(line)));
        target.appendChild(head);
        target.appendChild(textElement("div", "task-capacity-metrics", line.metrics.join(" · ")));
        if (line.projection) target.appendChild(textElement("div", "task-capacity-projected", line.projection));
        if (line.unknown) target.appendChild(textElement("div", "task-capacity-unknown", line.unknown));
        if (line.blocked) target.appendChild(textElement("div", "task-capacity-blocked", line.blocked));
      } else {
        target.appendChild(textElement("div", "task-capacity-note", line.text));
      }
    });
    if (opts.candidates && opts.candidates.length) {
      var list = textElement("div", "task-capacity-candidates");
      list.setAttribute("role", "list");
      list.appendChild(textElement("div", "task-capacity-candidates-title",
        T("tasks-capacity-candidates", "Other people")));
      opts.candidates.forEach(function (candidate) {
        var button = textElement("button", "task-capacity-candidate");
        button.type = "button";
        button.setAttribute("role", "listitem");
        button.setAttribute("data-assignee-id", candidate.id);
        button.appendChild(textElement("span", "task-capacity-candidate-name", candidate.label));
        button.appendChild(textElement("span", "task-capacity-candidate-values",
          T("tasks-capacity-candidate", "{free} free, {over} over", {
            free: model.formatHours(candidate.free),
            over: model.formatHours(candidate.over),
          }) + (candidate.unknownCount > 0
            ? " · " + T("tasks-capacity-unknown", "{count} task(s) without estimate", {
              count: candidate.unknownCount,
            })
            : "")));
        button.addEventListener("click", function () {
          if (typeof opts.onCandidate === "function") opts.onCandidate(candidate.id);
        });
        list.appendChild(button);
      });
      target.appendChild(list);
    }
    if (opts.error) {
      target.appendChild(textElement("div", "task-capacity-error",
        T("tasks-capacity-unavailable", "Capacity is unavailable right now.")));
    }
  }

  function byId(id) {
    return window.document.getElementById(id);
  }

  function panelIdFor(selectId) {
    return selectId + "-capacity";
  }

  function estimateIdFor(selectId) {
    return selectId + "-estimate";
  }

  function spanIdFor(selectId) {
    return selectId + "-span";
  }

  function buildEstimateGroup(selectId, panelId) {
    var group = window.document.createElement("div");
    group.className = "form-group task-capacity-estimate-group";
    var label = textElement("label", null, T("tasks-capacity-estimate", "Estimate (hours)"));
    label.setAttribute("for", estimateIdFor(selectId));
    var input = window.document.createElement("input");
    input.id = estimateIdFor(selectId);
    input.type = "number";
    input.min = "0";
    input.step = "0.5";
    input.inputMode = "decimal";
    input.setAttribute("data-i18n-placeholder", "tasks-capacity-estimate-placeholder");
    input.placeholder = T("tasks-capacity-estimate-placeholder", "e.g. 6");
    group.appendChild(label);
    group.appendChild(input);
    var span = window.document.createElement("select");
    span.id = spanIdFor(selectId);
    span.className = "task-capacity-span";
    span.setAttribute("aria-label", T("tasks-capacity-span", "Preview range"));
    span.setAttribute("data-i18n-aria-label", "tasks-capacity-span");
    [
      ["1", T("tasks-capacity-span-one", "This week")],
      ["2", T("tasks-capacity-span-two", "This and next week")],
    ].forEach(function (option) {
      var node = window.document.createElement("option");
      node.value = option[0];
      node.textContent = option[1];
      span.appendChild(node);
    });
    group.appendChild(span);
    var panel = window.document.createElement("div");
    panel.id = panelId;
    panel.className = "task-capacity-panel";
    panel.setAttribute("role", "status");
    panel.setAttribute("aria-live", "polite");
    panel.setAttribute("aria-atomic", "true");
    panel.textContent = T("tasks-capacity-loading", "Checking capacity…");
    group.appendChild(panel);
    return group;
  }

  function ensureGroup(selectId) {
    var select = byId(selectId);
    if (!select) return null;
    var panelId = panelIdFor(selectId);
    if (byId(panelId)) return byId(panelId);
    var anchor = select;
    while (anchor && anchor.parentNode && String(anchor.className || "").indexOf("form-group") === -1) {
      anchor = anchor.parentNode;
    }
    var parent = (anchor && anchor.parentNode) || select.parentNode;
    if (!parent) return null;
    var group = buildEstimateGroup(selectId, panelId);
    parent.insertBefore(group, anchor && anchor.nextSibling ? anchor.nextSibling : null);
    return byId(panelId);
  }

  var mounted = {};
  var bound = {};

  function mount(select, options) {
    if (!select || !window.document) return;
    var selectId = select.id;
    if (!selectId) return;
    ensureGroup(selectId);
    mounted[selectId] = options || {};
    if (!bound[selectId]) {
      bound[selectId] = true;
      select.addEventListener("change", function () { refresh(selectId); });
      var estimate = byId(estimateIdFor(selectId));
      if (estimate) estimate.addEventListener("input", function () { refresh(selectId); });
      var span = byId(spanIdFor(selectId));
      if (span) span.addEventListener("change", function () { refresh(selectId); });
    }
    refresh(selectId);
  }

  function refresh(selectId, options) {
    var opts = Object.assign({}, mounted[selectId] || {}, options || {});
    var select = byId(selectId);
    var panel = byId(panelIdFor(selectId));
    if (!select || !panel) return;
    var users = opts.users || [];
    var selectedId = select.value || "";
    var estimate = byId(estimateIdFor(selectId));
    var span = byId(spanIdFor(selectId));
    var hours = estimate ? n(estimate.value, 0) : 0;
    var proposal = hours > 0 ? { hours: hours, weeks: span ? n(span.value, 1) : 1 } : null;
    var baseOptions = {
      weeks: span ? n(span.value, 1) : 1,
      excludedTaskId: opts.taskId,
      proposal: proposal,
      blockedPolicy: opts.blockedPolicy,
      carryoverHours: opts.carryoverHours,
    };
    var chooseCandidate = function (id) {
      select.value = id;
      select.dispatchEvent(new window.Event("change"));
    };
    if (!selectedId) {
      loadData(opts.force).then(function (data) {
        var preview = model.compute({
          weeks: baseOptions.weeks,
          tasks: [],
          unassignedTasks: unassignedTasks(data.tasks),
        });
        // No person selected: show only the team's unassigned work, never a
        // speculative 40-hour capacity that would read as available time.
        preview.weeks = [];
        preview.totals = {
          capacity: 0, committed: 0, blocked: 0, blockedCount: 0, unknownCount: 0,
          proposed: 0, projected: 0, free: 0, freeAfter: 0, over: 0,
        };
        render(panel, preview, {
          unassigned: true,
          error: data.error,
          candidates: [],
          onCandidate: chooseCandidate,
        });
        panel.appendChild(textElement("div", "task-capacity-note",
          T("tasks-capacity-choose", "Choose a person to preview the week.")));
      });
      return;
    }
    loadData(opts.force).then(function (data) {
      var preview = previewFor(selectedId, users, baseOptions, data);
      var candidates = candidateList(users, selectedId, baseOptions, data);
      render(panel, preview, {
        unassigned: true,
        error: data.error,
        candidates: candidates,
        onCandidate: chooseCandidate,
      });
    });
  }

  function setEstimate(selectId, hours) {
    var estimate = byId(estimateIdFor(selectId));
    if (estimate) estimate.value = hours == null ? "" : String(hours);
  }

  function estimateValue(selectId) {
    var estimate = byId(estimateIdFor(selectId));
    if (!estimate || estimate.value === "") return null;
    var hours = n(estimate.value, NaN);
    return Number.isFinite(hours) && hours >= 0 ? Math.round(hours * 10) / 10 : null;
  }

  function invalidate() {
    cache.at = 0;
  }

  window.GBTasksCapacityView = {
    describe: describe,
    render: render,
    mount: mount,
    refresh: refresh,
    setEstimate: setEstimate,
    estimateValue: estimateValue,
    invalidate: invalidate,
  };
})(window);
