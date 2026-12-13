(function (window) {
  "use strict";
  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (value !== fallback || !params) return value;
    return Object.keys(params).reduce(function (text, name) {
      return text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), params[name]);
    }, fallback);
  }
  var A = (window.__GBAdminModals = window.__GBAdminModals || {});
  var showModal = A.showModal;
  var hideModal = A.hideModal;
  var showNotification = A.showNotification;


let currentRole = null;
let availablePermissions = [];
let assignedPermissions = [];

function deniedMessage(status) {
  return status === 401
    ? t("admin-rbac-signin", "Your session expired. Sign in again to manage roles.")
    : t("admin-rbac-denied", "You do not have permission for this action. Ask an administrator to grant role management.");
}

// A denied call must explain what happened and how to continue; it must not
// look like an empty role list or an unknown error.
function showDenied(status) {
  var box = document.getElementById("rbac-denied");
  if (box) {
    box.textContent = deniedMessage(status);
    box.hidden = false;
  }
  showNotification(deniedMessage(status), "error");
}

// A successful call means the missing permission was granted (or the session
// was renewed), so the stale denial must not stay on screen.
function clearDenied() {
  var box = document.getElementById("rbac-denied");
  if (!box || box.hidden) return;
  box.textContent = "";
  box.hidden = true;
}

function requestJson(url, options) {
  return fetch(url, options).then(function (response) {
    if (response.ok) {
      clearDenied();
      return response.json().catch(function () { return {}; });
    }
    return response.text().catch(function () { return ""; }).then(function (text) {
      var data = null;
      try { data = JSON.parse(text); } catch (error) { data = null; }
      var failure = new Error((data && (data.error || data.message)) || ("HTTP " + response.status));
      failure.status = response.status;
      failure.data = data;
      throw failure;
    });
  });
}

function reportFailure(error, key, fallback) {
  if (error && (error.status === 403 || error.status === 401)) {
    showDenied(error.status);
    return;
  }
  showNotification(t(key, fallback, { reason: (error && error.message) || "?" }), "error");
}

function selectRole(roleId, element) {
  document
    .querySelectorAll(".role-item")
    .forEach((item) => item.classList.remove("selected"));
  if (element) element.classList.add("selected");

  document
    .getElementById("role-placeholder")
    ?.style.setProperty("display", "none");
  document
    .getElementById("role-detail")
    ?.style.setProperty("display", "block");

  requestJson(`/api/rbac/roles/${roleId}`)
    .then((data) => {
      currentRole = data;
      renderRoleDetail(data);
    })
    .catch((err) =>
      reportFailure(err, "admin-notify-failed-to-load-role-reason", "Failed to load role: {reason}"),
    );
}

function renderRoleDetail(role) {
  document.getElementById("role-display-name").textContent =
    role.displayName || role.name;
  document.getElementById("role-name").textContent = role.name;

  const typeBadge = document.getElementById("role-type-badge");
  if (typeBadge) {
    typeBadge.textContent = role.isSystem ? "System" : "Custom";
    typeBadge.className =
      "role-type-badge " + (role.isSystem ? "system" : "custom");
  }

  const deleteBtn = document.getElementById("btn-delete-role");
  if (deleteBtn) deleteBtn.disabled = role.isSystem;

  loadRolePermissions(role.id);
}

function loadRolePermissions(roleId) {
  Promise.all([
    requestJson("/api/rbac/permissions"),
    requestJson(`/api/rbac/roles/${roleId}/permissions`),
  ])
    .then(([allPerms, rolePerms]) => {
      assignedPermissions = rolePerms || [];
      availablePermissions = (allPerms || []).filter(
        (p) => !assignedPermissions.find((rp) => rp.id === p.id),
      );
      renderPermissionLists();
    })
    .catch((err) => {
      const availableList = document.getElementById("available-permissions");
      const assignedList = document.getElementById("assigned-permissions");
      const message = err && (err.status === 403 || err.status === 401)
        ? deniedMessage(err.status)
        : t("admin-notify-failed-to-load-permissions-reason", "Failed to load permissions: {reason}", { reason: err.message });
      if (availableList) availableList.innerHTML = '<div class="empty-state">' + message + "</div>";
      if (assignedList) assignedList.innerHTML = '<div class="empty-state">' + message + "</div>";
      if (err && (err.status === 403 || err.status === 401)) showDenied(err.status);
      else console.error("Failed to load permissions:", err);
    });
}

function renderPermissionLists() {
  const availableList = document.getElementById("available-permissions");
  const assignedList = document.getElementById("assigned-permissions");

  if (availableList) {
    availableList.innerHTML =
      availablePermissions
        .map(
          (p) => `
              <div class="permission-item" data-id="${p.id}" onclick="togglePermissionSelect(this)">
                  <span class="permission-name">${p.name}</span>
                  <span class="permission-scope">${p.scope || "global"}</span>
              </div>
          `,
        )
        .join("") ||
      '<div class="empty-state">No available permissions</div>';
  }

  if (assignedList) {
    assignedList.innerHTML =
      assignedPermissions
        .map(
          (p) => `
              <div class="permission-item" data-id="${p.id}" onclick="togglePermissionSelect(this)">
                  <span class="permission-name">${p.name}</span>
                  <span class="permission-scope">${p.scope || "global"}</span>
              </div>
          `,
        )
        .join("") || '<div class="empty-state">No assigned permissions</div>';
  }
}

function togglePermissionSelect(element) {
  element.classList.toggle("selected");
}

function assignSelected() {
  const selected = document.querySelectorAll(
    "#available-permissions .permission-item.selected",
  );
  selected.forEach((item) => {
    const id = item.dataset.id;
    const perm = availablePermissions.find((p) => p.id === id);
    if (perm) {
      availablePermissions = availablePermissions.filter((p) => p.id !== id);
      assignedPermissions.push(perm);
    }
  });
  renderPermissionLists();
}

function assignAll() {
  assignedPermissions = [...assignedPermissions, ...availablePermissions];
  availablePermissions = [];
  renderPermissionLists();
}

function removeSelected() {
  const selected = document.querySelectorAll(
    "#assigned-permissions .permission-item.selected",
  );
  selected.forEach((item) => {
    const id = item.dataset.id;
    const perm = assignedPermissions.find((p) => p.id === id);
    if (perm) {
      assignedPermissions = assignedPermissions.filter((p) => p.id !== id);
      availablePermissions.push(perm);
    }
  });
  renderPermissionLists();
}

function removeAll() {
  availablePermissions = [...availablePermissions, ...assignedPermissions];
  assignedPermissions = [];
  renderPermissionLists();
}

function savePermissions() {
  if (!currentRole) {
    showNotification(t("admin-notify-no-role-selected", "No role selected"), "error");
    return;
  }

  const permissionIds = assignedPermissions.map((p) => p.id);

  requestJson(`/api/rbac/roles/${currentRole.id}/permissions`, {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ permissions: permissionIds }),
  })
    .then((data) => {
      if (data.success) {
        showNotification(t("admin-notify-permissions-saved-successfully", "Permissions saved successfully"), "success");
      } else {
        showNotification(t("admin-notify-failed-to-save-permissions-reason", "Failed to save permissions: {reason}", { reason: (data.error || "Unknown error") }), "error",
        );
      }
    })
    .catch((err) =>
      reportFailure(err, "admin-notify-error-saving-permissions-reason", "Error saving permissions: {reason}"),
    );
}

function resetPermissions() {
  if (!currentRole) return;
  var msg = t("admin-roles-reset-confirm", "Reset permissions to default? This will undo any unsaved changes.");
  var doReset = function () {
    loadRolePermissions(currentRole.id);
    showNotification(t("admin-notify-permissions-reset-to-saved-state", "Permissions reset to saved state"), "info");
  };

  if (window.GBModal && typeof window.GBModal.confirm === "function") {
    window.GBModal.confirm(msg, t("admin-confirm", "Confirm"), doReset);
    return;
  }
  showNotification(t("admin-confirm-unavailable", "Confirmation dialog unavailable"), "error");
}

function duplicateRole() {
  if (!currentRole) {
    showNotification(t("admin-notify-no-role-selected", "No role selected"), "error");
    return;
  }

  var promptMsg = t("admin-roles-duplicate-prompt", "Enter name for the new role:");
  var defaultName = currentRole.name + "_copy";
  var doDuplicate = function (newName) {
    if (!newName) return;

    requestJson("/api/rbac/roles", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name: newName,
        displayName: currentRole.displayName + " (Copy)",
        description: currentRole.description,
        permissions: assignedPermissions.map((p) => p.id),
      }),
    })
      .then((data) => {
        if (data.success || data.id) {
          showNotification(t("admin-notify-role-duplicated-successfully", "Role duplicated successfully"), "success");
          location.reload();
        } else {
          showNotification(t("admin-notify-failed-to-duplicate-role-reason", "Failed to duplicate role: {reason}", { reason: (data.error || "Unknown error") }), "error",
          );
        }
      })
      .catch((err) => reportFailure(err, "admin-notify-error-reason", "Error: {reason}"));
  };

  if (window.GBModal && typeof window.GBModal.prompt === "function") {
    window.GBModal.prompt(promptMsg, defaultName, t("admin-roles-duplicate-title", "Duplicate role"), doDuplicate);
    return;
  }
  showNotification(t("admin-prompt-unavailable", "Prompt dialog unavailable"), "error");
}

function confirmDeleteRole() {
  if (!currentRole) return;
  if (currentRole.isSystem) {
    showNotification(t("admin-notify-system-roles-cannot-be-deleted", "System roles cannot be deleted"), "error");
    return;
  }
  showModal("delete-role-modal");
}

function deleteRole() {
  if (!currentRole) return;

  requestJson(`/api/rbac/roles/${currentRole.id}`, { method: "DELETE" })
    .then((data) => {
      if (data.success) {
        showNotification(t("admin-notify-role-deleted", "Role deleted"), "success");
        hideModal("delete-role-modal");
        location.reload();
      } else {
        showNotification(t("admin-notify-failed-to-delete-role-reason", "Failed to delete role: {reason}", { reason: (data.error || "Unknown error") }), "error",
        );
      }
    })
    .catch((err) => reportFailure(err, "admin-notify-error-reason", "Error: {reason}"));
}

function assignUsersToRole() {
  const selectedUsers = Array.from(
    document.querySelectorAll("#user-assign-list input:checked"),
  ).map((input) => input.value);

  if (selectedUsers.length === 0) {
    showNotification(t("admin-notify-please-select-at-least-one-user", "Please select at least one user"), "error");
    return;
  }

  if (!currentRole) {
    showNotification(t("admin-notify-no-role-selected", "No role selected"), "error");
    return;
  }

  requestJson(`/api/rbac/roles/${currentRole.id}/users`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ userIds: selectedUsers }),
  })
    .then((data) => {
      if (data.success) {
        showNotification(
          t("admin-notify-users-assigned", "{count} user(s) assigned to role", { count: selectedUsers.length }),
          "success",
        );
        hideModal("assign-users-modal");
      } else {
        showNotification(t("admin-notify-failed-to-assign-users-reason", "Failed to assign users: {reason}", { reason: (data.error || "Unknown error") }), "error",
        );
      }
    })
    .catch((err) => reportFailure(err, "admin-notify-error-reason", "Error: {reason}"));
}

function assignGroupsToRole() {
  const selectedGroups = Array.from(
    document.querySelectorAll("#group-assign-list input:checked"),
  ).map((input) => input.value);

  if (selectedGroups.length === 0) {
    showNotification(t("admin-notify-please-select-at-least-one-group", "Please select at least one group"), "error");
    return;
  }

  if (!currentRole) {
    showNotification(t("admin-notify-no-role-selected", "No role selected"), "error");
    return;
  }

  requestJson(`/api/rbac/roles/${currentRole.id}/groups`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ groupIds: selectedGroups }),
  })
    .then((data) => {
      if (data.success) {
        showNotification(
          t("admin-notify-groups-assigned", "{count} group(s) assigned to role", { count: selectedGroups.length }),
          "success",
        );
        hideModal("assign-groups-modal");
      } else {
        showNotification(t("admin-notify-failed-to-assign-groups-reason", "Failed to assign groups: {reason}", { reason: (data.error || "Unknown error") }), "error",
        );
      }
    })
    .catch((err) => reportFailure(err, "admin-notify-error-reason", "Error: {reason}"));
}

function filterRoles(type) {
  const items = document.querySelectorAll(".role-item");
  items.forEach((item) => {
    const isSystem = item.dataset.system === "true";
    if (type === "all") {
      item.style.display = "";
    } else if (type === "system") {
      item.style.display = isSystem ? "" : "none";
    } else if (type === "custom") {
      item.style.display = isSystem ? "none" : "";
    }
  });
}


document.body.addEventListener("htmx:responseError", function (event) {
  var xhr = event && event.detail && event.detail.xhr;
  if (!xhr || (xhr.status !== 403 && xhr.status !== 401)) return;
  showDenied(xhr.status);
  var list = document.getElementById("roles-list");
  if (list) {
    list.innerHTML = '<div class="empty-state">' + deniedMessage(xhr.status) + "</div>";
  }
});

document.body.addEventListener("htmx:afterRequest", function (event) {
  var detail = event && event.detail;
  var xhr = detail && detail.xhr;
  if (!xhr || xhr.status < 200 || xhr.status >= 300) return;
  var target = detail.target;
  if (target && target.closest && target.closest(".roles-view")) clearDenied();
});

  A.showDenied = showDenied;
  A.requestJson = requestJson;
  A.selectRole = selectRole;
  A.renderRoleDetail = renderRoleDetail;
  A.loadRolePermissions = loadRolePermissions;
  A.renderPermissionLists = renderPermissionLists;
  A.togglePermissionSelect = togglePermissionSelect;
  A.assignSelected = assignSelected;
  A.assignAll = assignAll;
  A.removeSelected = removeSelected;
  A.removeAll = removeAll;
  A.savePermissions = savePermissions;
  A.resetPermissions = resetPermissions;
  A.duplicateRole = duplicateRole;
  A.confirmDeleteRole = confirmDeleteRole;
  A.deleteRole = deleteRole;
  A.assignUsersToRole = assignUsersToRole;
  A.assignGroupsToRole = assignGroupsToRole;
  A.filterRoles = filterRoles;
})(window);
