(function (window) {
  "use strict";
  var S = window.__GBSettingsMain;
  var API_ENDPOINTS = S.API_ENDPOINTS;
  var currentUser = null;

function loadCurrentUser() {
  var run = window.GBSession?.fetch?.bind(window.GBSession) || window.fetch.bind(window);
  var identity = window.GBNavRegistry?.identity || run(API_ENDPOINTS.CURRENT_USER, {
    credentials: "same-origin",
  })
    .then(function (r) { return r.ok ? r.json() : null; });
  return identity
    .then(function (payload) {
      var user = payload && (payload.user || payload);
      if (user && !user.is_anonymous) {
        currentUser = user;
        S.currentOrgId = user.organization_id;
        updateUserDisplay();
        checkAdminAccess();
      } else {
        currentUser = null;
        checkAdminAccess();
      }
    })
    .catch(function () {
      currentUser = null;
      checkAdminAccess();
      S.showToast(window.gbT?.("app-service-unavailable", "Service unavailable") || "Service unavailable", "error");
    });
}

function updateUserDisplay() {
  if (!currentUser) return;
  var displayNameEl = document.getElementById("user-display-name");
  var emailEl = document.getElementById("user-email");
  if (displayNameEl) {
    displayNameEl.textContent =
      currentUser.display_name || currentUser.username || "";
  }
  if (emailEl) {
    emailEl.textContent = currentUser.email || "";
  }
}

function getInitials(name) {
  if (!name) return "??";
  var parts = name.split(" ");
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
  return name.substring(0, 2).toUpperCase();
}

function checkAdminAccess() {
  S.adminActorId = currentUser?.id;
  var isAdmin = Array.isArray(currentUser?.roles) && currentUser.roles.some(function (r) {
    if (window.GBNavRegistry?.isAdminRole) return window.GBNavRegistry.isAdminRole(r);
    return typeof r === "string" && /^(?:role[_-])?(?:super|(?:super[_-]?)?admin(?:istrator)?)$/i.test(String(r).trim());
  });
  var adminSections = document.querySelectorAll(
    '[data-admin-only="true"], .admin-only',
  );
  var adminNavItems = document.querySelectorAll(
    '.nav-item[href="#users"], .nav-item[href="#groups"]',
  );
  adminSections.forEach(function (s) {
    s.style.display = isAdmin ? "" : "none";
  });
  adminNavItems.forEach(function (i) {
    i.style.display = isAdmin ? "" : "none";
  });
  if (!isAdmin) {
    document.querySelectorAll("#users-list, #groups-list").forEach(function (el) {
      el.replaceChildren();
    });
    if (document.querySelector('.settings-section.active[data-admin-only="true"]')) {
      document.querySelector('.nav-item[href="#profile"]')?.click();
    }
  }
  if (isAdmin) {
    S.loadUsers();
    S.loadGroups();
  }
}

  S.loadCurrentUser = loadCurrentUser;
  S.updateUserDisplay = updateUserDisplay;
  S.getInitials = getInitials;
  S.checkAdminAccess = checkAdminAccess;
})(window);
