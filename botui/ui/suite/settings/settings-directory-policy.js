"use strict";

/* Settings → Directory policy (admin). Reads GET /api/directory/policy, saves
   the password complexity rules with PUT /api/directory/policy, and shows the
   effective MFA policy read-only (the server keeps it read-only on purpose). */
(function () {
  var API = "/api/directory/policy";
  var state = { busy: false, loading: false, editable: true };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function headers(extra) {
    var out = extra ? Object.assign({}, extra) : {};
    var value = token();
    if (value) out.Authorization = "Bearer " + value;
    return out;
  }

  async function request(path, options) {
    var response = await fetch(path, Object.assign({
      credentials: "same-origin",
      cache: "no-store",
      headers: headers(options && options.body ? { "Content-Type": "application/json" } : {}),
    }, options || {}));
    var body = await response.json().catch(function () { return {}; });
    if (!response.ok) {
      var error = new Error(body.error || ("HTTP " + response.status));
      error.status = response.status;
      throw error;
    }
    return body;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function say(message, isError) {
    var node = byId("directory-policy-status");
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.textContent = message || "";
  }

  function setSource(labelKey, fallback) {
    var node = byId("directory-policy-source");
    if (node) node.textContent = t(labelKey, fallback);
  }

  function setEditable(enabled) {
    state.editable = enabled;
    var form = byId("directory-password-policy-form");
    if (!form) return;
    form.querySelectorAll("input, button").forEach(function (node) {
      node.disabled = !enabled;
    });
  }

  function fillPolicy(policy) {
    var source = policy || {};
    var fields = {
      "directory-policy-min-length": source.min_length,
      "directory-policy-max-length": source.max_length,
    };
    Object.keys(fields).forEach(function (id) {
      var input = byId(id);
      if (input && fields[id] !== undefined && fields[id] !== null) input.value = String(fields[id]);
    });
    ["lowercase:require_lowercase", "uppercase:require_uppercase", "digit:require_digit", "symbol:require_symbol"]
      .forEach(function (pair) {
        var parts = pair.split(":");
        var input = byId("directory-policy-" + parts[0]);
        if (input) input.checked = source[parts[1]] !== false && source[parts[1]] !== undefined;
      });
  }

  function paintMfa(mfa) {
    var box = byId("directory-policy-mfa");
    if (!box) return;
    box.replaceChildren();
    var note = document.createElement("p");
    note.className = "setting-desc";
    if (!mfa || mfa.source !== "directory" || !mfa.policy) {
      note.textContent = t("settings-directory-policy-unavailable", "The directory MFA policy is unavailable.");
      box.appendChild(note);
      return;
    }
    var policy = mfa.policy;
    var force = policy.force_mfa === true
      ? t("settings-directory-policy-yes", "Yes")
      : policy.force_mfa === false
        ? t("settings-directory-policy-no", "No")
        : t("settings-directory-policy-unknown", "Unknown");
    var second = Array.isArray(policy.second_factors) && policy.second_factors.length
      ? policy.second_factors.join(", ")
      : "—";
    var multi = Array.isArray(policy.multi_factors) && policy.multi_factors.length
      ? policy.multi_factors.join(", ")
      : "—";
    var rows = [
      [t("settings-directory-policy-mfa-force", "MFA required"), force],
      [t("settings-directory-policy-mfa-second", "Second factors"), second],
      [t("settings-directory-policy-mfa-multi", "Multi factors"), multi],
    ];
    rows.forEach(function (pair) {
      var row = document.createElement("div");
      row.className = "setting-row";
      var info = document.createElement("div");
      info.className = "setting-info";
      var title = document.createElement("span");
      title.className = "setting-title";
      title.textContent = pair[0];
      var value = document.createElement("span");
      value.className = "setting-desc";
      value.textContent = pair[1];
      info.appendChild(title);
      info.appendChild(value);
      row.appendChild(info);
      box.appendChild(row);
    });
  }

  function applyPayload(body) {
    setEditable(true);
    var local = body && body.local ? body.local : {};
    var directory = body && body.directory ? body.directory : { source: "unavailable" };
    var mfa = body && body.mfa ? body.mfa : { source: "unavailable" };
    if (directory.policy && directory.source === "directory") {
      fillPolicy(directory.policy);
      setSource("settings-directory-policy-source-directory", "Directory policy");
    } else {
      fillPolicy(local);
      if (local && Object.keys(local).length) {
        setSource("settings-directory-policy-source-local", "Local defaults (directory unavailable)");
      } else {
        setSource("settings-directory-policy-source-unavailable", "Unavailable");
      }
    }
    paintMfa(mfa);
  }

  async function load(quiet) {
    if (!byId("directory-policy-section") || state.loading) return;
    state.loading = true;
    if (!quiet) say(t("settings-directory-policy-loading", "Loading directory policy…"), false);
    try {
      var body = await request(API);
      applyPayload(body);
      if (!quiet) say("", false);
    } catch (error) {
      if (error.status === 403) {
        say(t("settings-directory-policy-denied", "Administrator access is required for directory policy."), true);
        setEditable(false);
      } else if (error.status === 401) {
        say(t("settings-directory-policy-sign-in", "Sign in again to view directory policy."), true);
        setEditable(false);
      } else {
        say(t("settings-directory-policy-load-failed", "Directory policy could not be loaded."), true);
      }
      setSource("settings-directory-policy-source-unavailable", "Unavailable");
      paintMfa(null);
    } finally {
      state.loading = false;
    }
  }

  function readForm() {
    var min = parseInt((byId("directory-policy-min-length") || {}).value, 10);
    var max = parseInt((byId("directory-policy-max-length") || {}).value, 10);
    if (!isFinite(min) || min < 8) return { error: t("settings-directory-policy-invalid-min", "Minimum length must be at least 8.") };
    if (!isFinite(max) || max < min || max > 128) {
      return { error: t("settings-directory-policy-invalid-max", "Maximum length must be between the minimum and 128.") };
    }
    var payload = {
      min_length: min,
      max_length: max,
      require_lowercase: !!(byId("directory-policy-lowercase") || {}).checked,
      require_uppercase: !!(byId("directory-policy-uppercase") || {}).checked,
      require_digit: !!(byId("directory-policy-digit") || {}).checked,
      require_symbol: !!(byId("directory-policy-symbol") || {}).checked,
    };
    if (!payload.require_lowercase && !payload.require_uppercase && !payload.require_digit && !payload.require_symbol) {
      return { error: t("settings-directory-policy-invalid-classes", "Require at least one character class.") };
    }
    return { payload: payload };
  }

  async function save(event) {
    if (event) event.preventDefault();
    if (state.busy) return;
    var checked = readForm();
    if (checked.error) {
      say(checked.error, true);
      return;
    }
    var button = byId("directory-policy-save");
    state.busy = true;
    if (button) button.disabled = true;
    say(t("settings-directory-policy-saving", "Saving password policy…"), false);
    try {
      var body = await request(API, { method: "PUT", body: JSON.stringify(checked.payload) });
      if (body && body.applied) fillPolicy(body.applied);
      await load(true);
      say(t("settings-directory-policy-saved", "Password policy saved."), false);
    } catch (error) {
      if (error.status === 403) {
        say(t("settings-directory-policy-denied", "Administrator access is required for directory policy."), true);
        setEditable(false);
      } else if (error.status === 401) {
        say(t("settings-directory-policy-sign-in", "Sign in again to view directory policy."), true);
        setEditable(false);
      } else if (error.status === 400) {
        say(t("settings-directory-policy-invalid", "The directory refused these rules. Check the values and try again."), true);
      } else {
        say(t("settings-directory-policy-save-failed", "Could not save the password policy. Try again."), true);
      }
    } finally {
      state.busy = false;
      if (button) button.disabled = !state.editable;
    }
  }

  function bind() {
    var form = byId("directory-password-policy-form");
    if (form && form.dataset.bound !== "1") {
      form.dataset.bound = "1";
      form.addEventListener("submit", save);
    }
  }

  function activate() {
    if (!byId("directory-policy-section")) return;
    bind();
    load();
  }

  window.loadDirectoryPolicyPanel = activate;

  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try { previousHook(section); } catch (e) { /* keep the next hook */ }
    }
    if (section === "directory-policy") activate();
  };

  function onMounted(event) {
    var target = event && (
      (event.detail && (event.detail.elt || event.detail.target)) || event.target);
    if (!target || !((target.matches && target.matches("#directory-policy-section")) ||
        (target.querySelector && target.querySelector("#directory-policy-section")))) return;
    bind();
    var section = document.getElementById("directory-policy-section");
    if (section && (section.classList.contains("active") || window.location.hash === "#directory-policy")) {
      activate();
    }
  }

  document.addEventListener("htmx:afterSwap", onMounted);
  document.addEventListener("htmx:load", onMounted);

  if (document.readyState !== "loading" && document.getElementById("directory-policy-section")) {
    bind();
    if (window.location.hash === "#directory-policy") activate();
  }
  if (window.location.hash === "#directory-policy") {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", activate);
    else activate();
  }
})();
