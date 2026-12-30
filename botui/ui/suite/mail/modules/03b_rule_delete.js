"use strict";
/*
 * #4752 — remove one saved mail rule from the caller's list.
 * The server checks the session and the rule owner; this module only asks for
 * confirmation, sends one DELETE, and refreshes the localized rules fragment.
 */
(function (window, document) {
  function text(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }
  function notify(key, fallback, kind) {
    if (typeof window.showNotification === "function") {
      window.showNotification(text(key, fallback), kind);
    }
  }
  function reloadRules() {
    var list = document.getElementById("rules-list");
    if (!list) return;
    var api = window.htmx || (typeof htmx !== "undefined" ? htmx : null);
    if (api && typeof api.ajax === "function") {
      api.ajax("GET", "/api/ui/email/rules", { target: "#rules-list", swap: "innerHTML" });
    } else if (api && typeof api.trigger === "function") {
      api.trigger(list, "load");
    }
  }
  function remove(ruleId) {
    if (!ruleId) return Promise.resolve(false);
    var headers = { "Content-Type": "application/json" };
    if (typeof window.mailAuthHeaders === "function" && typeof window.mailSuiteToken === "function") {
      headers = window.mailAuthHeaders(window.mailSuiteToken());
    } else if (typeof mailAuthHeaders === "function" && typeof mailSuiteToken === "function") {
      headers = mailAuthHeaders(mailSuiteToken());
    }
    return fetch("/api/email/rules/" + encodeURIComponent(ruleId), {
      method: "DELETE",
      headers: headers
    }).then(function (response) {
      return response.json().then(function (payload) {
        if (!response.ok || !payload || payload.success !== true) {
          throw new Error((payload && payload.error) || "Rule was not deleted");
        }
        return payload;
      });
    }).then(function () {
      notify("mail-rule-deleted", "Rule deleted", "success");
      reloadRules();
      return true;
    }).catch(function () {
      notify("mail-rule-delete-failed", "Could not delete the rule. Try again.", "error");
      return false;
    });
  }
  function deleteRule(ruleId) {
    if (!ruleId) return;
    var prompt = text("mail-rule-delete-confirm", "Delete this rule?");
    var modal = window.GBModal;
    if (modal && typeof modal.confirm === "function") {
      modal.confirm(prompt, text("action-delete", "Delete"), function () { remove(ruleId); });
      return;
    }
    if (typeof window.confirm === "function" && window.confirm(prompt)) remove(ruleId);
  }
  window.deleteRule = deleteRule;
  window.GBMailRuleDelete = { run: remove, refresh: reloadRules };
})(window, document);
