"use strict";
/* Project resource pool and task assignments management. */
(function (window, document) {
  "use strict";

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function"
      ? window.gbT(key, fallback, params)
      : (typeof window.projectT === "function" ? window.projectT(key, fallback, params) : fallback);
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      return "";
    }
  }

  function api(url, method, body) {
    var headers = { "Content-Type": "application/json" };
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(url, {
      method: method,
      headers: headers,
      credentials: "same-origin",
      body: body == null ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function alertUser(message) {
    if (typeof window.projectAlert === "function") {
      window.projectAlert(message);
      return;
    }
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(t("project-alert-title", "Project"), String(message), "error");
    }
  }

  function currentProjectIdValue() {
    return window.currentProjectId || null;
  }

  function currentProject() {
    return window.currentProjectData || null;
  }

  function revisionField(body) {
    var project = currentProject();
    if (project && project.revision != null) {
      var value = Number(project.revision);
      if (isFinite(value)) body.base_revision = value;
    }
    return body;
  }

  function conflictMessage(result) {
    if (window.projectIsConflict && window.projectConflictMessage &&
        window.projectIsConflict(result.status, result.data)) {
      return window.projectConflictMessage(result.data);
    }
    return (result.data && result.data.error) || ("HTTP " + result.status);
  }

  function reload(taskId) {
    var projectId = currentProjectIdValue();
    if (!projectId || typeof window.loadProjectData !== "function") return;
    Promise.resolve(window.loadProjectData(projectId)).then(function () {
      if (taskId && typeof window.showTaskDetail === "function") {
        window.showTaskDetail(taskId);
      }
    });
  }

  function unitsLabel(resource) {
    var type = resource && resource.resource_type ? String(resource.resource_type) : "work";
    var value = resource && resource.max_units != null ? Number(resource.max_units) : NaN;
    if (!isFinite(value)) return type === "work" ? "100%" : "-";
    var version = resource && (resource.units_version != null ? resource.units_version
      : (resource.meta ? resource.meta.units_version : null));
    if (version === 1 || version === "1" || version === "ratio") value *= 100;
    return type === "work" ? value + "%" : String(value);
  }

  function formatNumber(value, digits) {
    var number = Number(value);
    return isFinite(number) ? number.toFixed(digits) : "0";
  }

  async function renderResourceView() {
    var container = document.getElementById("resource-container");
    if (!container) return;
    var projectId = currentProjectIdValue();
    if (!projectId) {
      container.innerHTML = '<div class="empty-state-inline" role="status">' +
        esc(t("project-select-project-resources", "Select a project to view resources")) + "</div>";
      return;
    }
    container.innerHTML = '<div class="empty-state-inline" role="status">' +
      esc(t("project-loading-resources", "Loading resources…")) + "</div>";
    try {
      var results = await Promise.all([
        api("/api/projects/" + encodeURIComponent(projectId) + "/resources", "GET"),
        api("/api/projects/" + encodeURIComponent(projectId) + "/assignments?limit=1000", "GET")
      ]);
      var resourcesResult = results[0];
      var assignmentsResult = results[1];
      if (!resourcesResult.ok || !Array.isArray(resourcesResult.data)) {
        container.innerHTML = '<div class="empty-state-inline" role="status">' +
          esc(t("project-resources-failed", "Failed to load resources")) + "</div>";
        return;
      }
      var resources = resourcesResult.data;
      var assignments = assignmentsResult.ok && assignmentsResult.data &&
        Array.isArray(assignmentsResult.data.assignments)
        ? assignmentsResult.data.assignments : [];
      var toolbar = '<div class="resource-toolbar"><button type="button" class="btn-primary" ' +
        'id="project-resource-add-btn" onclick="openResourceForm()">' +
        esc(t("project-resource-add", "Add resource")) + "</button></div>";
      if (!resources.length) {
        container.innerHTML = toolbar + '<div class="empty-state-inline" role="status">' +
          esc(t("project-resources-empty", "No resources assigned to this project")) + "</div>";
        return;
      }
      var byResource = {};
      assignments.forEach(function (assignment) {
        var key = String(assignment.resource_id);
        var row = byResource[key] || { hours: 0, cost: 0, count: 0 };
        row.hours += Number(assignment.work_hours || 0);
        row.cost += Number(assignment.cost || 0);
        row.count += 1;
        byResource[key] = row;
      });
      var html = toolbar + '<table class="task-list-table resource-table"><thead><tr>' +
        "<th>" + esc(t("project-resource-name", "Name")) + "</th>" +
        "<th>" + esc(t("project-resource-type", "Type")) + "</th>" +
        "<th>" + esc(t("project-resource-email", "Email")) + "</th>" +
        "<th>" + esc(t("project-resource-max-units", "Max units")) + "</th>" +
        "<th>" + esc(t("project-resource-rate", "Rate")) + "</th>" +
        "<th>" + esc(t("project-resource-assigned-hours", "Assigned hours")) + "</th>" +
        "<th>" + esc(t("project-resource-cost", "Cost")) + "</th>" +
        "<th>" + esc(t("project-resource-actions", "Actions")) + "</th>" +
        "</tr></thead><tbody>";
      resources.forEach(function (resource) {
        var type = resource.resource_type && typeof resource.resource_type === "string"
          ? resource.resource_type : "work";
        var typeKey = type === "material" ? "project-resource-type-material"
          : (type === "cost" ? "project-resource-type-cost" : "project-resource-type-work");
        var typeFallback = type === "material" ? "Material"
          : (type === "cost" ? "Cost" : "Work");
        var stats = byResource[String(resource.id)] || { hours: 0, cost: 0, count: 0 };
        var rate = resource.standard_rate != null ? resource.standard_rate : "-";
        html += '<tr data-resource-id="' + esc(resource.id) + '">' +
          "<td>" + esc(resource.name || "") + "</td>" +
          "<td>" + esc(t(typeKey, typeFallback)) + "</td>" +
          "<td>" + esc(resource.email || "-") + "</td>" +
          "<td>" + esc(unitsLabel(resource)) + "</td>" +
          "<td>" + esc(rate) + "</td>" +
          "<td>" + esc(formatNumber(stats.hours, 2)) + "</td>" +
          "<td>" + esc(formatNumber(stats.cost, 2)) + "</td>" +
          '<td><button type="button" class="btn-secondary project-resource-delete" ' +
          'onclick="deleteProjectResource(\'' + esc(resource.id) + '\')" data-i18n-title="project-resource-delete" ' +
          'title="Remove resource" aria-label="Remove resource">' +
          esc(t("project-resource-delete", "Remove resource")) + "</button></td></tr>";
      });
      html += "</tbody></table>";
      container.innerHTML = html;
    } catch (error) {
      container.innerHTML = '<div class="empty-state-inline" role="status">' +
        esc(t("project-resources-error", "Error loading resources")) + "</div>";
    }
  }

  window.openResourceForm = function () {
    if (!currentProjectIdValue()) return;
    var modal = document.getElementById("project-modal");
    if (!modal) return;
    modal.innerHTML =
      '<div class="modal" style="display:flex"><div class="modal-backdrop" onclick="closeProjectModal()"></div>' +
      '<div class="modal-content" style="max-width:480px;padding:1.5rem">' +
      "<h3>" + esc(t("project-resource-form-title", "New resource")) + "</h3>" +
      '<div class="form-group"><label for="new-resource-name">' +
      esc(t("project-resource-form-name", "Resource name")) + "</label>" +
      '<input type="text" id="new-resource-name" class="form-input" placeholder="' +
      esc(t("project-resource-form-name-placeholder", "Enter resource name")) + '" /></div>' +
      '<div class="form-group"><label for="new-resource-type">' +
      esc(t("project-resource-type", "Type")) + "</label>" +
      '<select id="new-resource-type" class="form-input">' +
      '<option value="work">' + esc(t("project-resource-type-work", "Work")) + "</option>" +
      '<option value="material">' + esc(t("project-resource-type-material", "Material")) + "</option>" +
      '<option value="cost">' + esc(t("project-resource-type-cost", "Cost")) + "</option></select></div>" +
      '<div class="form-group"><label for="new-resource-email">' +
      esc(t("project-resource-email", "Email")) + "</label>" +
      '<input type="email" id="new-resource-email" class="form-input" placeholder="name@example.com" /></div>' +
      '<div class="form-group"><label for="new-resource-max-units">' +
      esc(t("project-resource-max-units", "Max units")) + "</label>" +
      '<input type="number" id="new-resource-max-units" class="form-input" min="1" step="1" value="100" /></div>' +
      '<div class="form-group"><label for="new-resource-rate">' +
      esc(t("project-resource-rate", "Rate")) + "</label>" +
      '<input type="number" id="new-resource-rate" class="form-input" min="0" step="0.01" /></div>' +
      '<div class="form-actions" style="display:flex;gap:0.5rem;margin-top:1rem">' +
      '<button type="button" class="btn-cancel" onclick="closeProjectModal()">' +
      esc(t("action-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="btn-primary" onclick="createResourceFromForm()">' +
      esc(t("project-resource-create", "Add resource")) + "</button></div></div></div>";
  };

  window.createResourceFromForm = async function () {
    var projectId = currentProjectIdValue();
    var nameEl = document.getElementById("new-resource-name");
    if (!projectId || !nameEl) return;
    var name = nameEl.value.trim();
    if (!name) {
      alertUser(t("project-resource-name-required", "Please enter a resource name"));
      return;
    }
    var typeEl = document.getElementById("new-resource-type");
    var emailEl = document.getElementById("new-resource-email");
    var unitsEl = document.getElementById("new-resource-max-units");
    var rateEl = document.getElementById("new-resource-rate");
    var payload = revisionField({
      name: name,
      resource_type: typeEl ? typeEl.value : "work",
      email: emailEl && emailEl.value.trim() ? emailEl.value.trim() : null
    });
    if (unitsEl && unitsEl.value && Number(unitsEl.value) > 0) payload.max_units = Number(unitsEl.value);
    if (rateEl && rateEl.value !== "") payload.standard_rate = Number(rateEl.value);
    try {
      var result = await api("/api/projects/" + encodeURIComponent(projectId) + "/resources", "POST", payload);
      if (!result.ok) {
        alertUser(t("project-resource-create-failed", "Failed to create resource") + ": " + conflictMessage(result));
        return;
      }
      if (typeof window.closeProjectModal === "function") window.closeProjectModal();
      reload();
    } catch (error) {
      alertUser(t("project-resource-create-failed", "Failed to create resource") + ": " + (error.message || String(error)));
    }
  };

  window.deleteProjectResource = async function (resourceId) {
    var projectId = currentProjectIdValue();
    if (!projectId || !resourceId) return;
    var label = t("project-resource-delete-confirm",
      "Remove this resource from the project? Its assignments will also be removed.",
      { name: resourceId });
    if (typeof window.confirm === "function" && !window.confirm(label)) return;
    var url = "/api/resources/" + encodeURIComponent(resourceId);
    var project = currentProject();
    if (project && project.revision != null) {
      url += "?base_revision=" + encodeURIComponent(String(project.revision));
    }
    try {
      var result = await api(url, "DELETE");
      if (!result.ok) {
        alertUser(t("project-resource-delete-failed", "Failed to remove resource") + ": " + conflictMessage(result));
        return;
      }
      reload();
    } catch (error) {
      alertUser(t("project-resource-delete-failed", "Failed to remove resource") + ": " + (error.message || String(error)));
    }
  };

  function assignmentRows(task, assignments, resources) {
    var resourceMap = {};
    resources.forEach(function (resource) { resourceMap[String(resource.id)] = resource; });
    if (!assignments.length) {
      return '<p class="empty-message">' +
        esc(t("project-assignments-empty", "No resources assigned to this task.")) + "</p>";
    }
    var html = '<ul class="dep-list assignment-list">';
    assignments.forEach(function (assignment) {
      var resource = resourceMap[String(assignment.resource_id)];
      var name = resource && resource.name ? resource.name : String(assignment.resource_id);
      html += '<li class="dep-item assignment-item" data-assignment-id="' + esc(assignment.id) + '">' +
        '<span class="assignment-name">' + esc(name) + "</span>" +
        '<span class="dep-type">' + esc(formatNumber(assignment.units, 0)) + "%</span>" +
        '<span class="dep-lag">' + esc(formatNumber(assignment.work_hours, 2)) + "h</span>" +
        '<button type="button" class="row-comment-btn" onclick="removeProjectAssignment(\'' +
        esc(task.id) + "','" + esc(assignment.id) + '\')" title="' +
        esc(t("project-assignment-remove", "Remove assignment")) + '" aria-label="' +
        esc(t("project-assignment-remove", "Remove assignment")) + '">' +
        (window.GBIcons ? window.GBIcons.html("close", 14) : "&times;") + "</button></li>";
    });
    html += "</ul>";
    var assignedIds = {};
    assignments.forEach(function (assignment) { assignedIds[String(assignment.resource_id)] = true; });
    var options = resources.filter(function (resource) {
      return !assignedIds[String(resource.id)];
    }).map(function (resource) {
      return '<option value="' + esc(resource.id) + '">' + esc(resource.name || resource.id) + "</option>";
    }).join("");
    if (!options) {
      html += '<p class="empty-message">' +
        esc(t("project-assignment-no-resources", "Add a resource before assigning work.")) + "</p>";
      return html;
    }
    html += '<div class="dep-add assignment-add">' +
      '<select id="assignment-resource" class="form-input" aria-label="' +
      esc(t("project-assignment-resource", "Resource")) + '">' +
      '<option value="">' + esc(t("project-assignment-choose", "Choose a resource")) + "</option>" +
      options + "</select>" +
      '<input type="number" id="assignment-units" class="form-input" value="100" min="1" step="1" aria-label="' +
      esc(t("project-assignment-units", "Units (%)")) + '" title="' + esc(t("project-assignment-units", "Units (%)")) + '" />' +
      '<input type="number" id="assignment-hours" class="form-input" value="8" min="0" step="0.5" aria-label="' +
      esc(t("project-assignment-hours", "Work hours")) + '" title="' + esc(t("project-assignment-hours", "Work hours")) + '" />' +
      '<button type="button" class="btn-primary" onclick="assignProjectResource(\'' +
      esc(task.id) + '\')">' + esc(t("project-assignment-assign", "Assign")) + "</button></div>";
    return html;
  }

  async function renderTaskAssignments(taskId) {
    var details = document.getElementById("task-details");
    var projectId = currentProjectIdValue();
    if (!details || !projectId || !taskId) return;
    var section = document.getElementById("td-assignments");
    if (!section) {
      section = document.createElement("div");
      section.id = "td-assignments";
      section.className = "td-section td-assignments";
      section.innerHTML = '<h5>' + esc(t("project-assignments-title", "Assignments")) + "</h5>";
      details.appendChild(section);
    }
    section.innerHTML = "<h5>" + esc(t("project-assignments-title", "Assignments")) + "</h5>" +
      '<div class="empty-state-inline" role="status">' +
      esc(t("project-loading-resources", "Loading resources…")) + "</div>";
    try {
      var results = await Promise.all([
        api("/api/tasks/" + encodeURIComponent(taskId) + "/assignments", "GET"),
        api("/api/projects/" + encodeURIComponent(projectId) + "/resources", "GET")
      ]);
      if (String(currentProjectIdValue()) !== String(projectId)) return;
      var assignmentList = results[0].ok && Array.isArray(results[0].data) ? results[0].data : [];
      var resourceList = results[1].ok && Array.isArray(results[1].data) ? results[1].data : [];
      var task = (window.currentTasks || []).find(function (item) {
        return String(item.id) === String(taskId);
      }) || { id: taskId };
      section.innerHTML = "<h5>" + esc(t("project-assignments-title", "Assignments")) + "</h5>" +
        assignmentRows(task, assignmentList, resourceList);
    } catch (error) {
      section.innerHTML = "<h5>" + esc(t("project-assignments-title", "Assignments")) + "</h5>" +
        '<p class="empty-message" role="status">' +
        esc(t("project-resources-error", "Error loading resources")) + "</p>";
    }
  }

  window.assignProjectResource = async function (taskId) {
    if (!taskId) return;
    var resourceEl = document.getElementById("assignment-resource");
    var unitsEl = document.getElementById("assignment-units");
    var hoursEl = document.getElementById("assignment-hours");
    if (!resourceEl || !resourceEl.value) return;
    var units = Number(unitsEl ? unitsEl.value : 100);
    var hours = Number(hoursEl ? hoursEl.value : 0);
    if (!isFinite(units) || units <= 0) {
      alertUser(t("project-assignment-units-invalid", "Units must be greater than zero."));
      return;
    }
    if (!isFinite(hours) || hours < 0) {
      alertUser(t("project-assignment-hours-invalid", "Work hours cannot be negative."));
      return;
    }
    try {
      var result = await api("/api/tasks/" + encodeURIComponent(taskId) + "/assign",
        "POST", revisionField({ resource_id: resourceEl.value, units: units, work_hours: hours }));
      if (!result.ok) {
        alertUser(t("project-assignment-failed", "Failed to assign resource") + ": " + conflictMessage(result));
        return;
      }
      reload(taskId);
    } catch (error) {
      alertUser(t("project-assignment-failed", "Failed to assign resource") + ": " + (error.message || String(error)));
    }
  };

  window.removeProjectAssignment = async function (taskId, assignmentId) {
    if (!taskId || !assignmentId) return;
    try {
      var result = await api("/api/tasks/" + encodeURIComponent(taskId) + "/assignments/remove",
        "POST", revisionField({ assignment_id: assignmentId }));
      if (!result.ok) {
        alertUser(t("project-assignment-remove-failed", "Failed to remove assignment") + ": " + conflictMessage(result));
        return;
      }
      reload(taskId);
    } catch (error) {
      alertUser(t("project-assignment-remove-failed", "Failed to remove assignment") + ": " + (error.message || String(error)));
    }
  };

  window.renderResourceView = renderResourceView;
  window.ProjectResources = { renderTaskAssignments: renderTaskAssignments };

  var originalShowTaskDetail = window.showTaskDetail;
  if (typeof originalShowTaskDetail === "function") {
    window.showTaskDetail = function (taskId) {
      originalShowTaskDetail(taskId);
      renderTaskAssignments(taskId);
    };
  }
})(window, document);
