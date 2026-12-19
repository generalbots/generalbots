// #4087 — manual recurring tasks: series storage, idempotent materialization
// and scoped edits.
//
// A manual series is stored locally with a stable id, revision, exceptions and
// the original slot of every materialized occurrence. Each occurrence is a
// normal task; a retry is keyed by `series.id/originalStartUtc`, so a move never
// creates a second copy in the assigned queue. Requests here deliberately omit
// `schedule`/`enabled`: a manual series must not start an automated run.
"use strict";

(function (root) {
  var engine = root.TasksRecurrence;
  if (!engine) return;
  var t = engine.t;
  var STORE_KEY = "gb.tasks.recurrence.v1";
  var inFlight = Object.create(null);

  function newId() {
    try {
      if (root.crypto && typeof root.crypto.randomUUID === "function") {
        return "series-" + root.crypto.randomUUID();
      }
    } catch (_error) {
      // fall through to the fallback
    }
    return "series-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function storage() {
    try {
      return root.localStorage || null;
    } catch (_error) {
      return null;
    }
  }

  function readSeriesMap() {
    var store = storage();
    if (!store) return {};
    try {
      var raw = store.getItem(STORE_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (_error) {
      return {};
    }
  }

  function writeSeriesMap(map) {
    var store = storage();
    if (!store) return;
    try {
      store.setItem(STORE_KEY, JSON.stringify(map));
    } catch (_error) {
      // A full or disabled store must not break task creation.
    }
  }

  function saveSeries(series) {
    var map = readSeriesMap();
    map[series.id] = series;
    writeSeriesMap(map);
    return series;
  }

  function getSeries(seriesId) {
    return readSeriesMap()[seriesId] || null;
  }

  function findSeriesByTask(taskId) {
    var map = readSeriesMap();
    var ids = Object.keys(map);
    for (var i = 0; i < ids.length; i += 1) {
      var series = map[ids[i]];
      var keys = Object.keys(series.occurrences || {});
      for (var j = 0; j < keys.length; j += 1) {
        if (String(series.occurrences[keys[j]].taskId) === String(taskId)) {
          return { series: series, key: keys[j], occurrence: series.occurrences[keys[j]] };
        }
      }
    }
    return null;
  }

  function setOccurrenceStatus(seriesId, key, status) {
    var series = getSeries(seriesId);
    if (!series || !series.occurrences || !series.occurrences[key]) return null;
    series.occurrences[key].status = status;
    return saveSeries(series);
  }

  function statusForTask(taskId, status) {
    var found = findSeriesByTask(taskId);
    if (found) setOccurrenceStatus(found.series.id, found.key, status);
    return found;
  }

  function planMaterialization(series, options) {
    var opts = options || {};
    return engine.generate(series.schedule, opts.max || 366, {
      exceptions: series.exceptions || {},
      fromUtc: opts.fromUtc || Date.now(),
      horizonDays: opts.horizonDays || 90,
    });
  }

  function buildTaskPayload(title, assigneeId, series, slot, deadlineFields) {
    var payload = { title: title };
    if (assigneeId) payload.assignee_id = assigneeId;
    if (deadlineFields && deadlineFields.due_date) {
      payload.due_date = deadlineFields.due_date;
      payload.due_all_day = !!deadlineFields.due_all_day;
      if (deadlineFields.due_timezone) payload.due_timezone = deadlineFields.due_timezone;
    }
    // These fields identify the manual series and its original slot. They
    // never include `schedule`/`enabled`, so the server cannot start an
    // automated run for a manual series.
    payload.series_id = series.id;
    payload.occurrence_start = slot.originalStartUtc;
    payload.occurrence_start_utc = slot.startUtc;
    payload.recurrence = {
      repeat: series.schedule.repeat,
      timezone: series.schedule.timezone,
      original_start_utc: slot.originalStartUtc,
    };
    return payload;
  }

  function requestHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof root.authHeaders === "function") {
      try {
        headers = root.authHeaders(headers);
      } catch (_error) {
        // keep the plain headers
      }
    }
    return headers;
  }

  function postTask(payload, key) {
    return root
      .fetch("/api/tasks", {
        method: "POST",
        headers: requestHeaders({ "Idempotency-Key": key }),
        body: JSON.stringify(payload),
      })
      .then(function (response) {
        return response.json().then(function (body) {
          return { ok: response.ok, body: body };
        });
      })
      .then(function (result) {
        if (!result.ok || (result.body && result.body.error)) {
          throw new Error((result.body && result.body.error) || "HTTP request failed");
        }
        return (result.body && result.body.task) || result.body || {};
      });
  }

  function patchTask(taskId, payload) {
    return root
      .fetch("/api/tasks/" + encodeURIComponent(taskId), {
        method: "PATCH",
        headers: requestHeaders(),
        body: JSON.stringify(payload),
      })
      .then(function (response) {
        return response.json().then(function (body) {
          if (!response.ok || (body && body.error)) {
            var helper = root.GBTasksDeadline;
            var message = helper && typeof helper.errorMessage === "function"
              ? helper.errorMessage({ body: body || {} }, "HTTP request failed")
              : ((body && body.error) || "HTTP request failed");
            var failure = new Error(message);
            failure.field = (body && body.field) || "";
            throw failure;
          }
          return body;
        });
      });
  }

  function deleteTask(taskId) {
    return root
      .fetch("/api/tasks/" + encodeURIComponent(taskId), {
        method: "DELETE",
        headers: requestHeaders(),
      })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json().catch(function () {
          return {};
        });
      });
  }

  async function createOccurrence(series, slot, title, assigneeId, deadlineFields) {
    var key = engine.occurrenceKey(series.id, slot.originalStartUtc);
    var current = getSeries(series.id);
    if (current && current.occurrences && current.occurrences[key]) return "exists";
    if (inFlight[key]) {
      try {
        await inFlight[key];
      } catch (_error) {
        // the first caller reports the failure; this caller records nothing
      }
      var after = getSeries(series.id);
      return after && after.occurrences && after.occurrences[key] ? "exists" : "failed";
    }
    var payload = buildTaskPayload(title, assigneeId, series, slot, deadlineFields);
    var request = postTask(payload, key).then(function (task) {
      var latest = getSeries(series.id) || series;
      latest.occurrences = latest.occurrences || {};
      latest.occurrences[key] = {
        taskId: task.id || null,
        originalStartUtc: slot.originalStartUtc,
        startUtc: slot.startUtc,
        status: "materialized",
      };
      saveSeries(latest);
      return "created";
    });
    inFlight[key] = request;
    try {
      return await request;
    } finally {
      delete inFlight[key];
    }
  }

  async function submitCreate(options) {
    var opts = options || {};
    var schedule = engine.normaliseSchedule(opts.schedule);
    var series = opts.seriesId ? getSeries(opts.seriesId) : null;
    if (!series) {
      series = {
        id: opts.seriesId || newId(),
        revision: 1,
        title: opts.title || "",
        assignee_id: opts.assigneeId || null,
        schedule: schedule,
        exceptions: {},
        occurrences: {},
        cancelled: false,
        createdAt: new Date().toISOString(),
      };
    } else {
      series.schedule = schedule;
      series.title = opts.title || series.title;
      series.assignee_id = opts.assigneeId || series.assignee_id;
    }
    series.exceptions = Object.assign({}, series.exceptions || {}, opts.exceptions || {});
    saveSeries(series);

    var slots = planMaterialization(series, {
      fromUtc: opts.fromUtc || Date.now(),
      horizonDays: opts.horizonDays || 90,
      max: opts.max || 366,
    });
    var created = 0;
    var failed = null;
    for (var i = 0; i < slots.length; i += 1) {
      try {
        var outcome = await createOccurrence(series, slots[i], opts.title, opts.assigneeId, opts.deadlineFields);
        if (outcome === "created") created += 1;
      } catch (error) {
        failed = error;
        break;
      }
    }

    var latestSeries = getSeries(series.id) || series;
    if (failed) {
      var error = new Error(failed.message || "Could not create the recurring tasks");
      error.series = latestSeries;
      error.created = created;
      error.planned = slots.length;
      throw error;
    }
    return { series: latestSeries, created: created, planned: slots.length };
  }

  // Selects the occurrences an edit applies to. Completed occurrences are
  // removed before any request is built, so their owner, discussion and dates
  // are never overwritten by a series edit.
  function planEdit(series, key, scope, changes) {
    var target = series.occurrences && series.occurrences[key];
    if (!target) throw new Error("Occurrence not found");
    var startUtc = target.originalStartUtc;
    var entries = Object.keys(series.occurrences)
      .map(function (entryKey) {
        return { key: entryKey, occurrence: series.occurrences[entryKey] };
      })
      .filter(function (entry) {
        if (scope === "this") return entry.key === key;
        return String(entry.occurrence.originalStartUtc) >= String(startUtc);
      })
      .sort(function (a, b) {
        return String(a.occurrence.originalStartUtc).localeCompare(String(b.occurrence.originalStartUtc));
      });

    var updates = [];
    var completed = [];
    entries.forEach(function (entry) {
      var status = entry.occurrence.status;
      if (status === "completed" || status === "done") {
        completed.push(entry.key);
        return;
      }
      updates.push({ key: entry.key, taskId: entry.occurrence.taskId, payload: changes });
    });
    return { updates: updates, completed: completed, target: key, scope: scope };
  }

  function commitSeriesEdit(seriesId, expectedRevision, apply) {
    var series = getSeries(seriesId);
    if (!series) throw new Error("Series not found");
    if (expectedRevision !== null && expectedRevision !== undefined && series.revision !== expectedRevision) {
      throw new Error(t("tasks-repeat-conflict", "The series changed in another window. Reopen the task and try again."));
    }
    apply(series);
    series.revision = (series.revision || 1) + 1;
    saveSeries(series);
    return series;
  }

  async function applyEdit(seriesId, expectedRevision, key, scope, changes, options) {
    var opts = options || {};
    var series = getSeries(seriesId);
    if (!series) throw new Error("Series not found");
    var plan = planEdit(series, key, scope, changes);
    // Claim the revision before the first request, so a second window editing
    // the same occurrence is refused before it can overwrite anything.
    commitSeriesEdit(seriesId, expectedRevision, function (latest) {
      if (changes && changes.schedule) latest.schedule = engine.normaliseSchedule(changes.schedule);
    });
    if (opts.cancel) {
      for (var i = 0; i < plan.updates.length; i += 1) {
        if (plan.updates[i].taskId) await deleteTask(plan.updates[i].taskId);
      }
    } else {
      for (var j = 0; j < plan.updates.length; j += 1) {
        if (plan.updates[j].taskId) await patchTask(plan.updates[j].taskId, changes);
      }
    }
    var latest = getSeries(seriesId) || series;
    if (opts.cancel) {
      latest.cancelled = true;
      plan.updates.forEach(function (entry) {
        if (latest.occurrences[entry.key]) latest.occurrences[entry.key].status = "cancelled";
      });
    }
    saveSeries(latest);
    return { updated: plan.updates.length, completed: plan.completed };
  }

  root.TasksRecurrence.newId = newId;
  root.TasksRecurrence.readSeriesMap = readSeriesMap;
  root.TasksRecurrence.saveSeries = saveSeries;
  root.TasksRecurrence.getSeries = getSeries;
  root.TasksRecurrence.findSeriesByTask = findSeriesByTask;
  root.TasksRecurrence.setOccurrenceStatus = setOccurrenceStatus;
  root.TasksRecurrence.statusForTask = statusForTask;
  root.TasksRecurrence.planMaterialization = planMaterialization;
  root.TasksRecurrence.buildTaskPayload = buildTaskPayload;
  root.TasksRecurrence.submitCreate = submitCreate;
  root.TasksRecurrence.planEdit = planEdit;
  root.TasksRecurrence.commitSeriesEdit = commitSeriesEdit;
  root.TasksRecurrence.applyEdit = applyEdit;
})(typeof window !== "undefined" ? window : globalThis);
