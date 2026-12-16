"use strict";
/* Settings → Vibe → Vibe limits (#3246).
 *
 * The three numbers that used to be VIBE_* variables live in the branch
 * `vibe_policy` record (`GET|PUT /api/vibe/policy`, org admin) and, for the two
 * run-scoped values, in the project record (`GET|PUT
 * /api/vibe/projects/:id/limits`, developer+). The server refuses an
 * out-of-range value instead of clamping it, so this panel mirrors the ceiling
 * from `botserver/crates/botvibe/src/policy.rs` and refuses the same values
 * before sending — the UI never claims a limit the server would not store.
 *
 * The policy answer is `{success, policy:{max_projects_per_kind,
 * run_timeout_secs, llm_cost_per_1m_tokens}, error}`; a refusal is HTTP 200
 * with `success:false` (validation) or 403 (role), so a save checks `success`,
 * not only the status code.
 */
(function () {
  /* Ceilings of `policy.rs`: MIN_PROJECTS_PER_KIND / MAX_PROJECTS_PER_KIND_LIMIT,
   * MIN_RUN_TIMEOUT_SECS / MAX_RUN_TIMEOUT_SECS (24 h) and price >= 0. */
  var CEILING = {
    cap: { min: 1, max: 100 },
    timeout: { min: 30, max: 86400 },
    price: { min: 0, max: null }
  };
  /* `settings.rs`: MAX_PROJECTS_PER_KIND / RUN_TIMEOUT_SECS / LLM_COST_PER_1M_TOKENS.
   * Read back only when the API omits a field; the panel shows what the server said. */
  var DEFAULTS = { max_projects_per_kind: 2, run_timeout_secs: 600, llm_cost_per_1m_tokens: 0 };
  var IDS = {
    org: { cap: "vibe-limit-cap", timeout: "vibe-limit-timeout", price: "vibe-limit-price" },
    project: { timeout: "vibe-project-timeout", price: "vibe-project-price" }
  };
  var TEXT = {
    "settings-vibe-limits-cap": "Projects per kind",
    "settings-vibe-limits-timeout": "Run timeout (seconds)",
    "settings-vibe-limits-price": "Price per 1M tokens",
    "settings-vibe-limits-range-cap": "between 1 and 100",
    "settings-vibe-limits-range-timeout": "between 30 and 86400 seconds (24 hours)",
    "settings-vibe-limits-range-price": "zero or more",
    "settings-vibe-limits-ceiling": "Allowed: { $range }",
    "settings-vibe-limits-number": "Enter a number for { $field }.",
    "settings-vibe-limits-out-of-range": "{ $field } must be { $range }.",
    "settings-vibe-limits-loading": "Loading Vibe limits…",
    "settings-vibe-limits-load-fail": "Could not load the Vibe limits: { $error }",
    "settings-vibe-limits-save-fail": "Could not save the limits: { $error }",
    "settings-vibe-limits-admin-only": "Only an organization admin can change branch limits.",
    "settings-vibe-limits-forbidden": "You do not have permission to view or change these limits.",
    "settings-vibe-limits-no-branch": "No Vibe project yet, so the branch limits show the code defaults. Create a project to edit them.",
    "settings-vibe-limits-saving": "Saving…",
    "settings-vibe-limits-saved": "Branch limits saved.",
    "settings-vibe-limits-project-saved": "Project limits saved.",
    "settings-vibe-limits-project-none": "No projects yet"
  };
  var LABEL = {
    cap: "settings-vibe-limits-cap",
    timeout: "settings-vibe-limits-timeout",
    price: "settings-vibe-limits-price"
  };
  var RANGE = {
    cap: "settings-vibe-limits-range-cap",
    timeout: "settings-vibe-limits-range-timeout",
    price: "settings-vibe-limits-range-price"
  };
  var state = { branchId: null, projectId: null, projects: [], org: null, project: null, busy: false };

  function fill(text, params) {
    var out = String(text == null ? "" : text);
    Object.keys(params || {}).forEach(function (name) {
      out = out.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return out;
  }
  function t(key, params) {
    var fallback = TEXT[key] || key;
    if (typeof window.gbT === "function") { return window.gbT(key, fallback, params); }
    return fill(fallback, params);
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
  function request(path, options) {
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) { headers.Authorization = "Bearer " + value; }
    return fetch(path, Object.assign({ headers: headers }, options || {})).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        return { status: response.status, body: body || {} };
      });
    });
  }
  function id(name) { return document.getElementById(name); }
  function setValue(name, value) {
    var el = id(name);
    if (el) { el.value = String(value == null ? "" : value); }
  }
  function valueOf(name) {
    var el = id(name);
    return el ? String(el.value == null ? "" : el.value) : "";
  }
  function setInvalid(name, invalid) {
    var el = id(name);
    if (!el) { return; }
    if (invalid) { el.setAttribute("aria-invalid", "true"); }
    else { el.removeAttribute("aria-invalid"); }
  }
  function clearInvalid() {
    [IDS.org.cap, IDS.org.timeout, IDS.org.price, IDS.project.timeout, IDS.project.price]
      .forEach(function (name) { setInvalid(name, false); });
  }
  function sayStatus(text, name) {
    var el = id(name || "vibe-limits-status");
    if (el) { el.textContent = text; }
  }
  function sayError(text, name) {
    var box = id(name || "vibe-limits-alert");
    if (!box) { return; }
    box.textContent = text;
    box.hidden = false;
    box.setAttribute("role", "alert");
    box.setAttribute("aria-live", "assertive");
    box.setAttribute("aria-atomic", "true");
  }
  function quietAlert(name) {
    var box = id(name || "vibe-limits-alert");
    if (!box) { return; }
    box.textContent = "";
    box.hidden = true;
  }

  function label(kind) { return t(LABEL[kind]); }
  function range(kind) { return t(RANGE[kind]); }
  function ceilingText(kind) { return t("settings-vibe-limits-ceiling", { range: range(kind) }); }
  function paintCeilings() {
    ["cap", "timeout", "price"].forEach(function (kind) {
      var el = id("vibe-limit-" + kind + "-ceiling");
      if (el) { el.textContent = ceilingText(kind); }
    });
    ["timeout", "price"].forEach(function (kind) {
      var el = id("vibe-project-" + kind + "-ceiling");
      if (el) { el.textContent = ceilingText(kind); }
    });
  }

  /* Client-side twin of `VibePolicy::validate`. */
  function checkField(kind, text) {
    var raw = String(text == null ? "" : text).trim();
    var number = raw === "" ? NaN : Number(raw);
    var whole = kind !== "price";
    if (!isFinite(number) || (whole && Math.floor(number) !== number)) {
      return { ok: false, key: "settings-vibe-limits-number", params: { field: label(kind) } };
    }
    var limit = CEILING[kind];
    if (number < limit.min || (limit.max !== null && number > limit.max)) {
      return {
        ok: false,
        key: "settings-vibe-limits-out-of-range",
        params: { field: label(kind), range: range(kind) }
      };
    }
    return { ok: true, value: number };
  }
  function parseForm(ids) {
    var values = {};
    var kinds = Object.keys(ids);
    for (var i = 0; i < kinds.length; i++) {
      var kind = kinds[i];
      var outcome = checkField(kind, valueOf(ids[kind]));
      if (!outcome.ok) {
        return { ok: false, id: ids[kind], key: outcome.key, params: outcome.params };
      }
      values[kind] = outcome.value;
    }
    return { ok: true, values: values };
  }
  /* Bodies exactly as the handlers document them. The project endpoint refuses
   * `max_projects_per_kind` (branch scope) and needs no `branch_id`. */
  function orgPayload(branchId, values) {
    return {
      branch_id: branchId,
      max_projects_per_kind: values.cap,
      run_timeout_secs: values.timeout,
      llm_cost_per_1m_tokens: values.price
    };
  }
  function projectPayload(values) {
    return { run_timeout_secs: values.timeout, llm_cost_per_1m_tokens: values.price };
  }
  function numberOr(value, fallback) {
    return typeof value === "number" && isFinite(value) ? value : fallback;
  }
  function policyOf(body) {
    var policy = (body && body.policy) || {};
    return {
      max_projects_per_kind: numberOr(policy.max_projects_per_kind, DEFAULTS.max_projects_per_kind),
      run_timeout_secs: numberOr(policy.run_timeout_secs, DEFAULTS.run_timeout_secs),
      llm_cost_per_1m_tokens: numberOr(policy.llm_cost_per_1m_tokens, DEFAULTS.llm_cost_per_1m_tokens)
    };
  }
  function applyOrg(policy) {
    setValue(IDS.org.cap, policy.max_projects_per_kind);
    setValue(IDS.org.timeout, policy.run_timeout_secs);
    setValue(IDS.org.price, policy.llm_cost_per_1m_tokens);
  }
  function applyProject(policy) {
    setValue(IDS.project.timeout, policy.run_timeout_secs);
    setValue(IDS.project.price, policy.llm_cost_per_1m_tokens);
  }

  function failureOf(result, action, forbidKey) {
    if (result.status === 403) { return { key: forbidKey, params: {} }; }
    var body = result.body || {};
    if (body.success === true && body.policy) { return null; }
    var detail = body.error || ("HTTP " + result.status);
    return {
      key: action === "save" ? "settings-vibe-limits-save-fail" : "settings-vibe-limits-load-fail",
      params: { error: detail }
    };
  }
  function messageOf(error) {
    if (error && error.key) { return t(error.key, error.params || {}); }
    return t("settings-vibe-limits-load-fail", { error: (error && error.message) || String(error) });
  }
  function messageOfSave(error) {
    if (error && error.key) { return t(error.key, error.params || {}); }
    return t("settings-vibe-limits-save-fail", { error: (error && error.message) || String(error) });
  }
  function send(path, payload, onOk, onRestore, names) {
    var button = id(names.button);
    var alertName = names.alert;
    var statusName = names.status;
    state.busy = true;
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    sayStatus(t("settings-vibe-limits-saving"), statusName);
    return request(path, { method: "PUT", body: JSON.stringify(payload) }).then(function (result) {
      onOk(result);
    }).catch(function (error) {
      onRestore();
      sayStatus("", statusName);
      sayError(messageOfSave(error), alertName);
    }).then(function () {
      state.busy = false;
      if (button) {
        button.disabled = false;
        button.removeAttribute("aria-busy");
      }
    });
  }

  function fillProjects(list) {
    var select = id("vibe-limits-project");
    if (!select) { return; }
    select.innerHTML = "";
    if (!list.length) {
      var empty = document.createElement("option");
      empty.value = "";
      empty.textContent = t("settings-vibe-limits-project-none");
      select.appendChild(empty);
      select.value = "";
      return;
    }
    list.forEach(function (project) {
      var option = document.createElement("option");
      option.value = project.id || "";
      option.textContent = project.name || String(project.id || "").substring(0, 8);
      select.appendChild(option);
    });
    select.value = list[0].id;
  }
  function chosenProject() {
    var wanted = String(state.projectId == null ? "" : state.projectId);
    var found = state.projects.filter(function (project) { return String(project.id) === wanted; })[0];
    return found || state.projects[0] || null;
  }
  function loadProjects() {
    return request("/api/vibe/projects").then(function (result) {
      state.projects = (result.body && result.body.projects) || [];
      fillProjects(state.projects);
      var project = chosenProject();
      state.projectId = project ? project.id : null;
      state.branchId = project && project.branch_id ? project.branch_id : null;
      return loadOrg();
    });
  }
  function loadOrg() {
    var path = "/api/vibe/policy";
    if (state.branchId) { path += "?branch_id=" + encodeURIComponent(state.branchId); }
    return request(path).then(function (result) {
      var failure = failureOf(result, "load", "settings-vibe-limits-forbidden");
      if (failure) { throw failure; }
      state.org = policyOf(result.body);
      applyOrg(state.org);
      quietAlert();
      sayStatus(state.branchId ? "" : t("settings-vibe-limits-no-branch"));
    });
  }
  function loadProject() {
    if (!state.projectId) { return Promise.resolve(); }
    return request("/api/vibe/projects/" + encodeURIComponent(state.projectId) + "/limits").then(function (result) {
      var failure = failureOf(result, "load", "settings-vibe-limits-forbidden");
      if (failure) { throw failure; }
      state.project = policyOf(result.body);
      applyProject(state.project);
      quietAlert("vibe-project-limits-alert");
    });
  }
  function load() {
    sayStatus(t("settings-vibe-limits-loading"));
    paintCeilings();
    return loadProjects().then(loadProject).catch(function (error) {
      sayStatus("");
      sayError(messageOf(error));
    });
  }

  function saveOrg() {
    if (state.busy) { return Promise.resolve(); }
    var parsed = parseForm(IDS.org);
    if (!parsed.ok) {
      clearInvalid();
      setInvalid(parsed.id, true);
      sayError(t(parsed.key, parsed.params));
      return Promise.resolve();
    }
    clearInvalid();
    if (!state.branchId) {
      sayError(t("settings-vibe-limits-no-branch"));
      return Promise.resolve();
    }
    return send("/api/vibe/policy", orgPayload(state.branchId, parsed.values), function (result) {
      var failure = failureOf(result, "save", "settings-vibe-limits-admin-only");
      if (failure) { throw failure; }
      state.org = policyOf(result.body);
      applyOrg(state.org);
      quietAlert();
      sayStatus(t("settings-vibe-limits-saved"));
    }, function () {
      if (state.org) { applyOrg(state.org); }
    }, { button: "vibe-limits-save", alert: "vibe-limits-alert", status: "vibe-limits-status" });
  }
  function saveProject() {
    if (state.busy || !state.projectId) { return Promise.resolve(); }
    var parsed = parseForm(IDS.project);
    if (!parsed.ok) {
      clearInvalid();
      setInvalid(parsed.id, true);
      sayError(t(parsed.key, parsed.params), "vibe-project-limits-alert");
      return Promise.resolve();
    }
    clearInvalid();
    var path = "/api/vibe/projects/" + encodeURIComponent(state.projectId) + "/limits";
    return send(path, projectPayload(parsed.values), function (result) {
      var failure = failureOf(result, "save", "settings-vibe-limits-forbidden");
      if (failure) { throw failure; }
      state.project = policyOf(result.body);
      applyProject(state.project);
      quietAlert("vibe-project-limits-alert");
      sayStatus(t("settings-vibe-limits-project-saved"), "vibe-project-limits-status");
    }, function () {
      if (state.project) { applyProject(state.project); }
    }, { button: "vibe-limits-project-save", alert: "vibe-project-limits-alert", status: "vibe-project-limits-status" });
  }
  function chooseProject() {
    var select = id("vibe-limits-project");
    state.projectId = select && select.value ? select.value : null;
    var project = chosenProject();
    if (project && project.branch_id) { state.branchId = project.branch_id; }
    return loadOrg().then(loadProject).catch(function (error) {
      sayStatus("");
      sayError(messageOf(error));
    });
  }
  function bind() {
    var select = id("vibe-limits-project");
    if (select && !select.dataset.bound) {
      select.dataset.bound = "1";
      select.addEventListener("change", chooseProject);
    }
    [["vibe-limits-save", saveOrg], ["vibe-limits-project-save", saveProject]].forEach(function (pair) {
      var button = id(pair[0]);
      if (button && !button.dataset.bound) {
        button.dataset.bound = "1";
        button.addEventListener("click", pair[1]);
      }
    });
  }

  window.GBSettingsVibeLimits = {
    CEILING: CEILING,
    DEFAULTS: DEFAULTS,
    checkField: checkField,
    ceilingText: ceilingText,
    range: range,
    label: label,
    orgPayload: orgPayload,
    projectPayload: projectPayload,
    policyOf: policyOf
  };
  window.loadVibeLimitsPanel = function () {
    if (!id("vibe-section")) { return Promise.resolve(); }
    bind();
    paintCeilings();
    return load();
  };

  var previousHook = window.GBSettingsOnSection;
  window.GBSettingsOnSection = function (section) {
    if (typeof previousHook === "function") {
      try { previousHook(section); } catch (e) { /* another panel's failure must not stop this one */ }
    }
    if (section === "vibe") { window.loadVibeLimitsPanel(); }
  };
})();
