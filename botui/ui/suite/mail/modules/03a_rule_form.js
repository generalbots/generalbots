"use strict";
/*
 * #3891 — "Create" used to submit whatever was on screen. A whitespace-only
 * "Sender contains" was trimmed to "", and the server stored it as an active
 * rule, so the very next click wrote a rule that starred, archived or deleted
 * mail with no sender filter at all.
 *
 * This module owns the New Rule dialog:
 *   1. validate the trimmed name and sender before any request;
 *   2. show a localized reason under the field, mark it invalid and keep focus;
 *   3. send exactly one POST per attempt (a double submit sends nothing);
 *   4. explain which messages a rule affects, before it is created.
 * The server repeats the sender/action checks (create_rule in botemail).
 */
(function () {
  var RULE_ACTIONS = ["archive", "star", "delete"];
  var saving = false;

  function text(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function byId(id) {
    return id ? document.getElementById(id) : null;
  }

  function senderMessage() {
    return text("mail-rule-sender-required",
      "Enter part of the sender address, e.g. @company.com.");
  }

  function nameMessage() {
    return text("mail-rule-name-required", "Give the rule a name.");
  }

  function actionLabel(select) {
    if (select && select.options && select.selectedIndex >= 0 && select.options[select.selectedIndex]) {
      var chosen = select.options[select.selectedIndex];
      var label = String(chosen.text || chosen.textContent || "").trim();
      if (label) return label;
    }
    return select && select.value ? select.value : "archive";
  }

  function refreshEffect() {
    var line = byId("new-rule-effect");
    var select = byId("new-rule-action");
    if (!line || !select) return;
    line.textContent = text("mail-rule-effect",
      "Matching new mail will be handled as: {action}.", { action: actionLabel(select) });
  }

  function setMessage(field, message) {
    if (!field) return;
    if (typeof field.setCustomValidity === "function") field.setCustomValidity(message || "");
    var box = byId(field.id ? field.id + "-error" : "");
    if (!box) return;
    box.textContent = message || "";
    if (message) box.removeAttribute("hidden");
    else box.setAttribute("hidden", "");
  }

  function focusField(field) {
    if (!field) return;
    if (typeof field.reportValidity === "function") field.reportValidity();
    if (typeof field.focus === "function") field.focus();
  }

  function setBusy(busy) {
    var button = byId("new-rule-submit");
    if (button) button.disabled = !!busy;
  }

  function notify(message, kind) {
    if (typeof window.showNotification === "function") window.showNotification(message, kind);
  }

  function resetFields() {
    var name = byId("new-rule-name");
    var condition = byId("new-rule-condition");
    if (name) {
      name.value = "";
      setMessage(name, "");
    }
    if (condition) {
      condition.value = "";
      setMessage(condition, "");
    }
  }

  function refreshRules() {
    var list = byId("rules-list");
    if (list && typeof htmx !== "undefined") htmx.trigger(list, "load");
  }

  function rejection(payload) {
    var error = new Error((payload && payload.error) || "Rule was not created");
    if (payload && typeof payload.field === "string") error.field = payload.field;
    return error;
  }

  function onCreated(body) {
    notify(text("mail-rule-created", "Rule “{name}” created", { name: body.name }), "success");
    var modal = byId("new-rule-modal");
    if (modal && typeof modal.close === "function") modal.close();
    resetFields();
    refreshEffect();
    refreshRules();
  }

  function onFailed(error) {
    if (!error) error = {};
    if (error.field === "condition" || error.field === "name") {
      var field = byId("new-rule-" + error.field);
      setMessage(field, error.field === "condition" ? senderMessage() : nameMessage());
      focusField(field);
      return;
    }
    notify(text("mail-rule-create-failed", "Could not create the rule. Try again."), "error");
  }

  function submit(event) {
    if (event && typeof event.preventDefault === "function") event.preventDefault();
    var name = byId("new-rule-name");
    var condition = byId("new-rule-condition");
    var action = byId("new-rule-action");
    if (!name || !condition || !action) return false;
    if (saving) return false;

    var nameMissing = !name.value.trim();
    var senderMissing = !condition.value.trim();
    setMessage(name, nameMissing ? nameMessage() : "");
    setMessage(condition, senderMissing ? senderMessage() : "");
    var firstInvalid = nameMissing ? name : senderMissing ? condition : null;
    if (firstInvalid) {
      focusField(firstInvalid);
      return false;
    }

    var chosen = action.value;
    if (RULE_ACTIONS.indexOf(chosen) < 0) chosen = "archive";
    var body = {
      name: name.value.trim(),
      condition: condition.value.trim(),
      action: chosen
    };

    saving = true;
    setBusy(true);
    fetch("/api/email/rules", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify(body)
    })
    .then(function (response) {
      return response.json().then(function (payload) {
        return { ok: response.ok !== false, payload: payload };
      });
    })
    .then(function (result) {
      var payload = result.payload || {};
      if (!result.ok || payload.success !== true) throw rejection(payload);
      onCreated(body);
    })
    .catch(onFailed)
    .finally(function () {
      saving = false;
      setBusy(false);
    });
    return false;
  }

  function clearOnInput(field) {
    if (!field) return;
    setMessage(field, "");
  }

  function clearMessages() {
    var name = byId("new-rule-name");
    var condition = byId("new-rule-condition");
    if (name) setMessage(name, "");
    if (condition) setMessage(condition, "");
  }

  function wire() {
    var name = byId("new-rule-name");
    var condition = byId("new-rule-condition");
    var action = byId("new-rule-action");
    var modal = byId("new-rule-modal");
    if (name && name.addEventListener) {
      name.addEventListener("input", function () { clearOnInput(name); });
    }
    if (condition && condition.addEventListener) {
      condition.addEventListener("input", function () { clearOnInput(condition); });
    }
    if (action && action.addEventListener) {
      action.addEventListener("change", refreshEffect);
    }
    if (modal && modal.addEventListener) {
      // A reopened dialog starts without a stale reason; a failed save keeps
      // its reason as long as the dialog stays open.
      modal.addEventListener("close", clearMessages);
    }
    if (typeof window.addEventListener === "function") {
      window.addEventListener("localeChanged", refreshEffect);
    }
    refreshEffect();
  }

  wire();
  window.GBMailRuleForm = { submit: submit, refresh: refreshEffect };
})();
