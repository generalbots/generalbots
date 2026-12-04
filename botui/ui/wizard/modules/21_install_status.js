(function () {
  "use strict";

  var App = window.GBWizardApp;
  var B = App.B, esc = App.esc, t = App.t, state = App.state;
  var INSTALL_STEP = 7;

  function componentName(component) {
    var id = component && component.id ? component.id : "";
    var key = "install.comp." + id;
    var translated = t(key);
    if (translated !== key) { return translated; }
    if (component && component.label) { return component.label; }
    return t("install.comp.unknown");
  }

  function rowState(entry) {
    if (!entry) { return t("install.row.pending"); }
    var message = String(entry.message || "");
    if (entry.state === "failed") { return t("install.row.failed"); }
    if (entry.state === "ready") {
      if (/skipped/i.test(message)) { return t("install.row.skipped"); }
      if (/first use/i.test(message)) { return t("install.row.first-use"); }
      return t("install.row.ready");
    }
    if (entry.state === "starting") {
      if (/download/i.test(message)) { return t("install.row.downloading"); }
      if (/bundled files|^installing /i.test(message)) { return t("install.row.bundled"); }
      if (/configuration/i.test(message)) { return t("install.row.configuring"); }
      return t("install.row.starting");
    }
    if (entry.state === "pending") { return t("install.row.preparing"); }
    return t("install.row.pending");
  }

  function setRowState(node, entry) {
    var source = node && node.querySelector(".install-step-source");
    if (source) { source.textContent = rowState(entry); }
  }

  function failedComponentId(components) {
    var id = "";
    (components || []).forEach(function (c) { if (c && c.state === "failed") { id = c.id; } });
    return id;
  }

  function failureRowId(componentId) {
    if (componentId) { return componentId; }
    var id = failedComponentId(state.provisioning.components);
    if (id) { return id; }
    (state.provisioning.components || []).forEach(function (c) {
      if (c && c.state === "starting") { id = c.id; }
    });
    return id;
  }

  var REASONS = [
    [/port (\d+) is already in use by (\S+?)\.?(?=\s|$)/i, function (m) { return t("install.reason.port", { port: m[1], process: m[2].trim() }); }],
    [/exit(?:ed)?(?: with)?(?: exit)? (?:code|status)[ :]*(-?\d+)/i, function (m) { return t("install.reason.exit", { code: m[1] }); }],
    [/did not (?:answer|respond) (?:with)?in (\d+)\s*s/i, function (m) { return t("install.reason.timeout", { seconds: m[1] }); }],
    [/did not (?:answer|respond) in time/i, function () { return t("install.reason.timeout-plain"); }]
  ];

  function explainReason(reason) {
    var parts = [];
    if (/could not start the assistant/i.test(reason)) { parts.push(t("install.reason.start")); }
    for (var i = 0; i < REASONS.length; i += 1) {
      var match = reason.match(REASONS[i][0]);
      if (match) { parts.push(REASONS[i][1](match)); break; }
    }
    return parts.length ? parts.join(" ") : "";
  }

  function clearProvisionError() {
    state.provisioning.failedId = "";
    var box = document.getElementById("provisionError");
    if (box) { box.innerHTML = ""; box.className = "note err"; }
  }

  function showProvisionError(message, componentId) {
    var reason = String(message || t("nav.unknown"));
    var rowId = failureRowId(componentId || state.provisioning.failedId);
    state.provisioning.running = false;
    state.provisioning.failed = reason;
    state.provisioning.failedId = rowId;
    if (rowId) { App.updateComponent({ id: rowId, state: "failed", message: reason }); }
    if (state.step !== INSTALL_STEP) { App.goTo(INSTALL_STEP); }
    paintFailure();
    App.setDetailsOpen(true);
    App.setProvisionUi(false);
    App.updateInstallProgress();
    App.say(t("install.failed-title") + ". " + (explainReason(reason) || reason));
  }

  function paintFailure() {
    var reason = state.provisioning.failed;
    var componentId = state.provisioning.failedId;
    var box = document.getElementById("provisionError");
    if (box && reason) {
      var ctx = state.context || {};
      var step = componentId ? componentName({ id: componentId }) : "";
      var explained = explainReason(reason);
      box.className = "note err install-failure";
      box.setAttribute("role", "alert");
      box.innerHTML =
        '<strong class="install-failure-title">' + esc(t("install.failed-title")) + "</strong>" +
        (step ? '<span class="install-failure-line">' + esc(t("install.failed-step", { name: step })) + "</span>" : "") +
        '<span class="install-failure-line install-failure-reason">' + esc(explained || reason) + "</span>" +
        (explained ? '<span class="install-failure-line install-failure-tech">' +
          esc(t("install.failed-details", { text: reason })) + "</span>" : "") +
        (ctx.log_path ? '<span class="install-failure-line install-failure-log">' +
          esc(t("install.failed-log", { path: ctx.log_path })) + "</span>" : "") +
        '<span class="inline-row install-failure-actions">' +
          '<button type="button" class="btn btn-primary btn-sm" id="retryComponentBtn">' + esc(t("install.retry")) + "</button>" +
          '<button type="button" class="btn btn-secondary btn-sm" id="failureLogsBtn">' + esc(t("install.open-logs")) + "</button>" +
        "</span>";
      var retry = document.getElementById("retryComponentBtn");
      if (retry) {
        retry.addEventListener("click", function () {
          clearProvisionError();
          App.startProvisioning();
        });
      }
      var logs = document.getElementById("failureLogsBtn");
      if (logs) { logs.addEventListener("click", function () { B.openFolder("logs"); }); }
    }
  }

  App.componentName = componentName;
  App.rowState = rowState;
  App.setRowState = setRowState;
  App.failedComponentId = failedComponentId;
  App.explainReason = explainReason;
  App.clearProvisionError = clearProvisionError;
  App.showProvisionError = showProvisionError;
  App.paintFailure = paintFailure;
})();
