/* #4272 offline QuickJS scenarios for the project resource-load view.
 * The Rust test embeds the committed 41-task fixture before evaluating this
 * file and drains Promise jobs before reading __RESULT__. No browser/Node. */

(function () {
  "use strict";

  var root = globalThis;
  var fixture = root.__FIXTURE__;
  var failures = [];
  var passed = [];

  function check(condition, message) {
    if (!condition) throw new Error(message);
  }

  async function test(name, fn) {
    try {
      await fn();
      passed.push(name);
    } catch (error) {
      failures.push(name + ": " + (error && error.stack ? error.stack : String(error)));
    }
  }

  function makeElement(tag) {
    var el = {
      tagName: tag || "div",
      className: "",
      id: "",
      attrs: {},
      children: [],
      listeners: {},
      controls: {},
      parentNode: null,
      _html: "",
    };
    Object.defineProperty(el, "innerHTML", {
      get: function () { return el._html; },
      set: function (value) { el._html = String(value == null ? "" : value); el.controls = {}; },
    });
    el.setAttribute = function (key, value) {
      if (key === "id") el.id = String(value);
      el.attrs[key] = String(value);
    };
    el.getAttribute = function (key) {
      return Object.prototype.hasOwnProperty.call(el.attrs, key) ? el.attrs[key] : null;
    };
    el.appendChild = function (child) {
      if (child.parentNode && child.parentNode !== el) child.parentNode.removeChild(child);
      el.children.push(child);
      child.parentNode = el;
      return child;
    };
    el.removeChild = function (child) {
      var index = el.children.indexOf(child);
      if (index >= 0) el.children.splice(index, 1);
      child.parentNode = null;
      return child;
    };
    el.addEventListener = function (type, fn) {
      if (!el.listeners[type]) el.listeners[type] = [];
      el.listeners[type].push(fn);
    };
    el.dispatch = function (type) {
      var list = (el.listeners[type] || []).slice();
      list.forEach(function (fn) {
        fn({ target: el, preventDefault: function () {}, stopPropagation: function () {} });
      });
    };
    el.click = function () { el.dispatch("click"); };
    el.querySelector = function (selector) { return queryIn(el, selector); };
    return el;
  }

  function queryIn(el, selector) {
    if (!selector) return null;
    if (selector.charAt(0) === "#") {
      var id = selector.slice(1);
      if (el.id === id) return el;
      if (!el.controls[id] && el._html && el._html.indexOf('id="' + id + '"') !== -1) {
        el.controls[id] = makeElement("control");
      }
      if (el.controls[id]) return el.controls[id];
      for (var i = 0; i < el.children.length; i += 1) {
        var found = queryIn(el.children[i], selector);
        if (found) return found;
      }
      return null;
    }
    if (selector.charAt(0) === ".") {
      var cls = selector.slice(1);
      if ((" " + el.className + " ").indexOf(" " + cls + " ") !== -1) return el;
      for (var j = 0; j < el.children.length; j += 1) {
        var nested = queryIn(el.children[j], selector);
        if (nested) return nested;
      }
      return null;
    }
    return null;
  }

  function setupDom() {
    var container = makeElement("div");
    container.id = "resource-container";
    root.document = {
      getElementById: function (id) { return id === "resource-container" ? container : null; },
      createElement: function (tag) { return makeElement(tag); },
    };
    return container;
  }

  function FakeAbortController() {
    var listeners = [];
    this.signal = {
      aborted: false,
      addEventListener: function (type, fn) { if (type === "abort") listeners.push(fn); },
    };
    this.abort = function () {
      if (this.signal.aborted) return;
      this.signal.aborted = true;
      root.__abortCount += 1;
      listeners.forEach(function (fn) { fn(); });
    };
  }
  root.AbortController = FakeAbortController;
  root.__abortCount = 0;

  function response(status, body) {
    return {
      ok: status >= 200 && status < 300,
      status: status,
      json: function () { return Promise.resolve(body); },
    };
  }

  function deferred() {
    var result = {};
    result.promise = new Promise(function (resolve, reject) {
      result.resolve = resolve;
      result.reject = reject;
    });
    return result;
  }

  function settle(rounds) {
    var chain = Promise.resolve();
    for (var i = 0; i < (rounds || 60); i += 1) {
      chain = chain.then(function () { return Promise.resolve(); });
    }
    return chain;
  }

  function clone(value) {
    return JSON.parse(JSON.stringify(value));
  }

  function fixtureOptions(overrides) {
    var options = {
      revision: String(fixture.revision),
      working_days: fixture.settings.working_days,
      hours_per_day: fixture.settings.hours_per_day,
      project_start: fixture.project_start,
      resource_units_version: fixture.settings.resource_units_version,
      milestone_id: fixture.settings.contractual_milestone_id,
    };
    Object.keys(overrides || {}).forEach(function (key) { options[key] = overrides[key]; });
    return options;
  }

  function fixtureProject(overrides) {
    var project = {
      id: fixture.project_id,
      revision: fixture.revision,
      start_date: fixture.project_start,
      settings: clone(fixture.settings),
    };
    Object.keys(overrides || {}).forEach(function (key) { project[key] = overrides[key]; });
    return project;
  }

  function installProject(projectId, project, tasks, resources) {
    root.currentProjectId = projectId;
    root.currentProjectData = project;
    root.currentTasks = tasks;
    root.currentTasksLoaded = true;
    root.currentProjectAnalysis = null;
    root.currentContractualMilestoneId = null;
    root.projectLoadGeneration = (root.projectLoadGeneration || 0) + 1;
    root.__resources = resources || fixture.resources;
  }

  function installFetch(handler) {
    root.fetch = function (url, options) {
      return Promise.resolve(handler(String(url), options || {}));
    };
  }

  function assignmentPage(projectId, revision, assignments, count, nextCursor) {
    return {
      project_id: projectId,
      revision: String(revision),
      complete: true,
      coverage: {
        project_id: projectId,
        complete: true,
        task_count: fixture.tasks.length,
        assignment_count: count != null ? count : assignments.length,
        source: "project_assignments",
      },
      assignments: assignments,
      next_cursor: nextCursor || null,
    };
  }

  function defaultHandler(overrides) {
    overrides = overrides || {};
    return function (url, options) {
      if (url.indexOf("/resources") !== -1) {
        if (typeof overrides.resources === "function") return overrides.resources(url, options);
        if (overrides.resources) return overrides.resources;
        return response(200, root.__resources || fixture.resources);
      }
      if (url.indexOf("/assignments") !== -1) {
        if (typeof overrides.assignments === "function") return overrides.assignments(url, options);
        if (overrides.assignments) return overrides.assignments;
        var projectId = root.currentProjectId != null ? root.currentProjectId : fixture.project_id;
        var revision = root.currentProjectData && root.currentProjectData.revision != null
          ? root.currentProjectData.revision : fixture.revision;
        return response(200, assignmentPage(projectId, revision,
          fixture.assignments, fixture.assignments.length, null));
      }
      return response(404, {});
    };
  }

  function simulate(tasks, assignments, resources, options) {
    return root.ProjectResourceSimulation.core.simulate(
      tasks, resources || fixture.resources, assignments, options || fixtureOptions());
  }

  function mondayRow(model) {
    var rows = (model && model.rows ? model.rows : []).filter(function (row) {
      return row.date === "2026-01-05";
    });
    return rows[0] || null;
  }

  function assertLoad832(model, label) {
    var row = mondayRow(model);
    check(row, label + ": Monday row missing");
    check(row.capacity === 8, label + ": capacity expected 8, got " + row.capacity);
    check(row.allocated === 10, label + ": allocated expected 10, got " + row.allocated);
    check(row.overload === 2, label + ": excess expected 2, got " + row.overload);
  }

  function tasks40() {
    var list = clone(fixture.tasks.slice(0, 39));
    var last = clone(fixture.tasks[39]);
    last.name = "Task 40";
    last.task_type = "task";
    last.is_milestone = false;
    last.duration_days = 1;
    last.dependencies = [];
    list.push(last);
    return list;
  }

  function tasks10000() {
    var list = [];
    for (var i = 0; i < 10000; i += 1) {
      list.push({
        id: "task-" + i,
        name: "Task " + i,
        start_date: "2026-01-05",
        end_date: "2026-01-05",
        duration_days: 1,
        dependencies: [],
      });
    }
    return list;
  }

  async function run() {
    await test("41-task fixture reports 10 allocated, 8 capacity and 2 over", async function () {
      sandbox.setupDom();
      var model = simulate(fixture.tasks, fixture.assignments);
      assertLoad832(model, "41 tasks");
    });

    await test("41-task totals survive reversed rows, WBS groups and collapsed tasks", async function () {
      sandbox.setupDom();
      var reversedTasks = clone(fixture.tasks).reverse();
      var reversedAssignments = clone(fixture.assignments).reverse();
      reversedTasks.forEach(function (task) {
        task.collapsed = true;
        task.collapsedGroup = true;
        task.wbsGroupCollapsed = true;
      });
      assertLoad832(simulate(reversedTasks, reversedAssignments), "41 reversed/collapsed");
    });

    await test("40-task boundary reports 10 allocated, 8 capacity and 2 over", async function () {
      sandbox.setupDom();
      var list = tasks40();
      var assignments = clone(fixture.assignments);
      assignments[1].task_id = list[list.length - 1].id;
      assertLoad832(simulate(list, assignments), "40 tasks");
    });

    await test("10000-task project reports 10 allocated, 8 capacity and 2 over", async function () {
      sandbox.setupDom();
      var list = tasks10000();
      var assignments = [
        Object.assign({}, fixture.assignments[0], { id: "big-1", task_id: "task-0" }),
        Object.assign({}, fixture.assignments[1], { id: "big-2", task_id: "task-9999" }),
      ];
      assertLoad832(simulate(list, assignments), "10000 tasks");
    });

    await test("refresh renders conflict details for all contributing tasks and contractual milestone preview", async function () {
      var container = setupDom();
      installProject(fixture.project_id, fixtureProject(), clone(fixture.tasks), clone(fixture.resources));
      installFetch(defaultHandler());
      await root.ProjectResourceSimulation.refresh();
      var section = container.querySelector(".project-load");
      check(section, "resource-load section missing");
      check(section.getAttribute("data-complete") === "true", "complete load should set data-complete=true");
      var html = section.innerHTML;
      check(html.indexOf("project-load-conflict") !== -1, "conflict line missing");
      check(html.indexOf("Ana") !== -1, "conflicted engineer missing");
      check(html.indexOf("2026-01-05") !== -1, "conflict date missing");
      check(html.indexOf("capacity 8h") !== -1, "capacity missing");
      check(html.indexOf("allocated 10h") !== -1, "allocated hours missing");
      check(html.indexOf("excess 2h") !== -1, "excess hours missing");
      check(html.indexOf("Task 01") !== -1 && html.indexOf("Task 41") !== -1,
        "all contributing tasks must be named");

      var candidate = section.querySelector("#project-load-candidate");
      var target = section.querySelector("#project-load-target");
      var previewButton = section.querySelector("#project-load-preview-btn");
      check(candidate && target && previewButton, "preview controls missing");
      candidate.value = fixture.tasks[40].id;
      target.value = "2026-01-06";
      previewButton.click();
      var previewHost = section.querySelector("#project-load-preview");
      var previewHtml = previewHost.innerHTML;
      check(previewHtml.indexOf("Contractual milestone") !== -1,
        "preview should label the contractual milestone, got: " + previewHtml);
      check(previewHtml.indexOf("Contractual acceptance") !== -1,
        "preview should name the contractual milestone");
      check(previewHtml.indexOf("Contractual acceptance: 2026-01-05 → 2026-01-06") !== -1,
        "preview should show contractual milestone before/after dates, got: " + previewHtml);
    });

    await test("cross-project task and resource assignments never leak into totals", async function () {
      var container = setupDom();
      var projectId = "42720000-0000-4000-8000-0000000000d1";
      installProject(projectId, fixtureProject({ id: projectId }), clone(fixture.tasks), clone(fixture.resources));
      var foreignTask = {
        id: "foreign-task",
        task_id: "foreign-task",
        resource_id: fixture.resources[0].id,
        work_hours: 5,
        start_date: "2026-01-05",
        end_date: "2026-01-05",
      };
      var foreignResource = {
        id: "foreign-assignment",
        task_id: fixture.tasks[0].id,
        resource_id: "foreign-resource",
        work_hours: 5,
        start_date: "2026-01-05",
        end_date: "2026-01-05",
      };
      var rows = clone(fixture.assignments).concat([foreignTask, foreignResource]);
      installFetch(defaultHandler({
        assignments: response(200, assignmentPage(projectId, fixture.revision, rows, rows.length, null)),
      }));
      await root.ProjectResourceSimulation.refresh();
      var section = container.querySelector(".project-load");
      var html = section.innerHTML;
      check(section.getAttribute("data-complete") === "true", "scoped load should complete");
      check(html.indexOf("allocated 10h") !== -1 && html.indexOf("excess 2h") !== -1,
        "foreign rows must not change 10 allocated / 2 excess, got: " + html);
      check(html.indexOf("15h") === -1 && html.indexOf("20h") === -1, "foreign hours leaked into totals");
    });

    await test("10,000 assignment rows are merged across 10 cursor pages", async function () {
      sandbox.setupDom();
      var total = 10000;
      var pageSize = 1000;
      var requests = [];
      installFetch(function (url) {
        requests.push(url);
        var cursor = "";
        var marker = url.indexOf("cursor=");
        if (marker !== -1) cursor = decodeURIComponent(url.slice(marker + 7));
        var offset = cursor ? Number(cursor) : 0;
        var rows = [];
        for (var i = offset; i < Math.min(offset + pageSize, total); i += 1) {
          rows.push({
            id: "row-" + ("0000" + i).slice(-5),
            task_id: "task-" + i,
            resource_id: fixture.resources[0].id,
            work_hours: 1,
            start_date: "2026-01-05",
            end_date: "2026-01-05",
          });
        }
        var next = offset + pageSize < total ? String(offset + pageSize) : null;
        return response(200, {
          project_id: "42720000-0000-4000-8000-0000000000a0",
          revision: "7",
          complete: true,
          coverage: {
            project_id: "42720000-0000-4000-8000-0000000000a0",
            complete: true,
            assignment_count: total,
            task_count: total,
            source: "project_assignments",
          },
          assignments: rows,
          next_cursor: next,
        });
      });
      var result = await root.ProjectResourceSimulation.fetchAssignments(
        "42720000-0000-4000-8000-0000000000a0", "7", function () { return true; }, undefined);
      check(result.assignments.length === total, "merged rows expected 10000, got " + result.assignments.length);
      check(result.complete === true, "10k report should be complete");
      check(requests.length === 10, "expected 10 cursor requests, got " + requests.length);
    });

    await test("failed middle page flags incomplete, keeps dated last good view, disables decisions and retries", async function () {
      var container = setupDom();
      var projectId = "42720000-0000-4000-8000-0000000000e1";
      installProject(projectId, fixtureProject({ id: projectId }), clone(fixture.tasks), clone(fixture.resources));
      installFetch(defaultHandler());
      await root.ProjectResourceSimulation.refresh();
      var section = container.querySelector(".project-load");
      check(section.getAttribute("data-complete") === "true", "initial load should complete");

      installFetch(defaultHandler({
        assignments: function (url) {
          if (url.indexOf("cursor=middle") !== -1) return response(503, {});
          var first = [clone(fixture.assignments[0])];
          return response(200, assignmentPage(projectId, fixture.revision, first, 2, "middle"));
        },
      }));
      await root.ProjectResourceSimulation.refresh();
      section = container.querySelector(".project-load");
      var incomplete = section.innerHTML;
      check(section.getAttribute("data-complete") === "false", "failed middle page must mark incomplete");
      check(incomplete.indexOf("project-load-incomplete") !== -1, "incomplete alert missing");
      check(incomplete.indexOf("project-load-dated") !== -1, "dated last good notice missing");
      check(incomplete.indexOf('data-last-good-at=""') === -1, "last good timestamp should be dated");
      check(incomplete.indexOf("Last complete view:") !== -1, "last good copy missing");
      check(incomplete.indexOf('id="project-load-preview-btn" disabled') !== -1,
        "preview decision must be disabled while incomplete");
      check(incomplete.indexOf('id="project-load-level-btn" disabled') !== -1,
        "leveling decision must be disabled while incomplete");
      check(incomplete.indexOf("Task 01") !== -1, "retained last good table should remain visible");

      installFetch(defaultHandler());
      var retry = section.querySelector("#project-load-retry-btn");
      check(retry, "retry button missing");
      retry.click();
      await settle(80);
      section = container.querySelector(".project-load");
      check(section.getAttribute("data-complete") === "true", "retry should restore a complete view");
    });

    await test("duplicate assignment page and duplicate cursor are rejected as incomplete", async function () {
      sandbox.setupDom();
      var projectId = "42720000-0000-4000-8000-0000000000e2";
      installFetch(defaultHandler({
        assignments: function (url) {
          if (url.indexOf("cursor=dup") !== -1) {
            var rows = [clone(fixture.assignments[0]), clone(fixture.assignments[0])];
            return response(200, assignmentPage(projectId, fixture.revision, rows, 1, null));
          }
          return response(200, assignmentPage(projectId, fixture.revision,
            [clone(fixture.assignments[0])], 1, "dup"));
        },
      }));
      var duplicateError = null;
      try {
        await root.ProjectResourceSimulation.fetchAssignments(projectId, String(fixture.revision),
          function () { return true; }, undefined);
      } catch (error) {
        duplicateError = error;
      }
      check(duplicateError && duplicateError.incomplete === true, "duplicate page should be flagged incomplete");
      check(String(duplicateError.message).indexOf("duplicate assignment page") !== -1,
        "duplicate page message missing");

      installFetch(defaultHandler({
        assignments: function (url) {
          if (url.indexOf("cursor=loop") !== -1) {
            return response(200, assignmentPage(projectId, fixture.revision,
              [clone(fixture.assignments[1])], 1, "loop"));
          }
          return response(200, assignmentPage(projectId, fixture.revision,
            [clone(fixture.assignments[0])], 1, "loop"));
        },
      }));
      var cursorError = null;
      try {
        await root.ProjectResourceSimulation.fetchAssignments(projectId, String(fixture.revision),
          function () { return true; }, undefined);
      } catch (error) {
        cursorError = error;
      }
      check(cursorError && cursorError.incomplete === true, "duplicate cursor should be flagged incomplete");
      check(String(cursorError.message).indexOf("duplicate cursor") !== -1,
        "duplicate cursor message missing");
    });

    await test("rapid project switch cancels the superseded load and never paints stale data", async function () {
      var container = setupDom();
      var projectA = fixture.project_id;
      var projectB = "42720000-0000-4000-8000-0000000000b0";
      installProject(projectA, fixtureProject({ id: projectA }), clone(fixture.tasks), clone(fixture.resources));
      var resourcesA = deferred();
      var assignmentsA = deferred();
      installFetch(function (url) {
        if (url.indexOf("/resources") !== -1) return resourcesA.promise;
        return assignmentsA.promise;
      });
      root.__abortCount = 0;
      var pendingA = root.ProjectResourceSimulation.refresh();

      var resourcesB = clone(fixture.resources);
      resourcesB[0].name = "Bia";
      var tasksB = clone(fixture.tasks);
      var assignmentsB = [Object.assign({}, clone(fixture.assignments[0]), { work_hours: 3 })];
      installProject(projectB, fixtureProject({ id: projectB, revision: 2 }), tasksB, resourcesB);
      installFetch(defaultHandler({
        resources: response(200, resourcesB),
        assignments: response(200, assignmentPage(projectB, 2, assignmentsB, 1, null)),
      }));
      await root.ProjectResourceSimulation.refresh();
      check(root.__abortCount >= 1, "superseded request was not aborted");
      var section = container.querySelector(".project-load");
      check(section.innerHTML.indexOf("Bia") !== -1, "project B load should render");

      resourcesA.resolve(response(200, fixture.resources));
      assignmentsA.resolve(response(200, assignmentPage(projectA, fixture.revision,
        fixture.assignments, 2, null)));
      await pendingA;
      section = container.querySelector(".project-load");
      check(section.innerHTML.indexOf("Bia") !== -1 && section.innerHTML.indexOf("Ana") === -1,
        "stale project A response painted over project B");
    });

    await test("revoked access clears retained data and offers retry", async function () {
      for (var index = 0; index < 2; index += 1) {
        var status = index === 0 ? 401 : 403;
        var container = setupDom();
        var projectId = index === 0
          ? "42720000-0000-4000-8000-0000000000c1"
          : "42720000-0000-4000-8000-0000000000c2";
        installProject(projectId, fixtureProject({ id: projectId }), clone(fixture.tasks), clone(fixture.resources));
        installFetch(defaultHandler());
        await root.ProjectResourceSimulation.refresh();
        installFetch(defaultHandler({ resources: response(status, {}) }));
        await root.ProjectResourceSimulation.refresh();
        var section = container.querySelector(".project-load");
        var html = section.innerHTML;
        check(section.getAttribute("data-complete") === "false", "revoked load should be incomplete");
        check(html.indexOf("project-load-incomplete") !== -1, "revoked alert missing");
        check(html.indexOf("project-load-last-good") === -1, "revoked view must not retain last good data");
        check(html.indexOf("Last complete view:") === -1, "revoked view must not show dated last good");
        check(html.indexOf("Ana") === -1, "revoked view must hide retained engineer rows");
        check(html.indexOf('id="project-load-retry-btn"') !== -1, "revoked view should offer retry");
        check(html.indexOf('id="project-load-preview-btn" disabled') !== -1,
          "revoked view should disable preview decisions");
      }
    });
  }

  var sandbox = { setupDom: setupDom };

  run().then(function () {
    root.__RESULT__ = JSON.stringify({ failures: failures, passed: passed });
  }).catch(function (error) {
    failures.push("scenario crashed: " + (error && error.stack ? error.stack : String(error)));
    root.__RESULT__ = JSON.stringify({ failures: failures, passed: passed });
  });
})();
