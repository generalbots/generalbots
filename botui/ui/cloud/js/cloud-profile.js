(function () {
  "use strict";
  var API_BASE = "/api/cloud";

  function token() {
    return typeof getToken === "function" ? getToken() :
      localStorage.getItem("management_token");
  }

  function authHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var t = token();
    if (t) headers.Authorization = "Bearer " + t;
    return headers;
  }

  async function loadProfile() {
    var nameEl = document.getElementById("prof-name");
    var emailEl = document.getElementById("prof-email");
    var orgEl = document.getElementById("prof-org");
    if (emailEl && !emailEl.value) {
      emailEl.value = localStorage.getItem("management_email") || "";
    }
    try {
      var res = await fetch(API_BASE + "/profile", {
        headers: authHeaders(),
        credentials: "same-origin"
      });
      if (res.ok) {
        var data = await res.json();
        if (nameEl) nameEl.value = data.name || "";
        if (emailEl && data.email) emailEl.value = data.email;
        if (orgEl) orgEl.value = data.company || data.organization || "";
      } else if (emailEl && !emailEl.value) {
        var me = await fetch("/api/auth/me", { credentials: "same-origin" });
        if (me.ok) {
          var identity = await me.json();
          if (emailEl && identity.email) emailEl.value = identity.email;
        }
      }
    } catch (_) { /* keep the form usable even if profile API is unavailable */ }
  }

  window.saveProfile = async function () {
    var name = (document.getElementById("prof-name") || {}).value || "";
    var email = (document.getElementById("prof-email") || {}).value || "";
    var org = (document.getElementById("prof-org") || {}).value || "";
    try {
      var res = await fetch(API_BASE + "/profile", {
        method: "PUT",
        credentials: "same-origin",
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ name: name, email: email, company: org })
      });
      if (!res.ok) {
        var err = await res.json().catch(function () { return {}; });
        if (window.gbAlert) await window.gbAlert(err.detail || err.error || "Save failed");
        return;
      }
      if (window.gbAlert) await window.gbAlert(gbT("cloud-profile-saved", "Profile saved!"));
    } catch (err) {
      if (window.gbAlert) await window.gbAlert((gbT("cloud-error-prefix", "Error:") || "Error:") + " " + err.message);
    }
  };

  window.changePassword = async function () {
    var current = (document.getElementById("pw-current") || {}).value || "";
    var next = (document.getElementById("pw-new") || {}).value || "";
    var confirm = (document.getElementById("pw-confirm") || {}).value || "";
    if (!current || !next) {
      if (window.gbAlert) await window.gbAlert(gbT("cloud-profile-password-required", "Enter your current and new password."));
      return;
    }
    if (next !== confirm) {
      if (window.gbAlert) await window.gbAlert(gbT("cloud-profile-password-mismatch", "The new passwords do not match."));
      return;
    }
    if (window.gbAlert) await window.gbAlert(gbT("cloud-profile-password-portal", "Password changes are managed on the central login portal."));
  };

  window.confirmDelete = async function () {
    if (window.gbAlert) await window.gbAlert(gbT("cloud-profile-delete-manual", "Account deletion requires confirmation from the platform administrator."));
  };

  document.addEventListener("DOMContentLoaded", loadProfile);
})();
