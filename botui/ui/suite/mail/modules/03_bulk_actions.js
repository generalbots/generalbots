
  function archiveSelected() {
    if (selectedEmails.size === 0) return;
    var ids = Array.from(selectedEmails);
    fetch("/api/email/bulk/archive", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ ids: ids })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res && res.success) {
        if (typeof window.showNotification === "function") {
          window.showNotification(ids.length + " emails archived", "success");
        }
        selectedEmails.clear();
        updateBulkActions();
        refreshMailList();
      } else {
        throw new Error(res.message || "Failed to archive");
      }
    })
    .catch(function(err) {
      if (typeof window.showNotification === "function") {
        window.showNotification("Archive error: " + err.message, "error");
      }
    });
  }

  function markAsRead() {
    if (selectedEmails.size === 0) return;
    var ids = Array.from(selectedEmails);
    fetch("/api/email/bulk/mark-read", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ ids: ids, is_read: true })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res && res.success) {
        if (typeof window.showNotification === "function") {
          window.showNotification(ids.length + " emails marked as read", "success");
        }
        selectedEmails.clear();
        updateBulkActions();
        refreshMailList();
      } else {
        throw new Error(res.message || "Failed to mark as read");
      }
    })
    .catch(function(err) {
      if (typeof window.showNotification === "function") {
        window.showNotification("Update error: " + err.message, "error");
      }
    });
  }

  function addLabelToSelected() {
    if (selectedEmails.size === 0) {
      if (typeof window.showNotification === "function") {
        window.showNotification("No emails selected", "warning");
      }
      return;
    }
    var modal = window.GBModal;
    if (!modal || typeof modal.prompt !== "function") {
      return;
    }
    modal.prompt("Enter label name to add to selected emails:", "", "Add label", function (labelName) {
      if (!labelName || !labelName.trim()) return;

      var ids = Array.from(selectedEmails);
      fetch("/api/email/bulk/add-label", {
        method: "POST",
        headers: mailAuthHeaders(mailSuiteToken()),
        body: JSON.stringify({ ids: ids, label_name: labelName.trim() })
      })
      .then(function(r) { return r.json(); })
      .then(function(res) {
        if (res && res.success) {
          if (typeof window.showNotification === "function") {
            window.showNotification("Label applied to selected emails", "success");
          }
          selectedEmails.clear();
          updateBulkActions();
          refreshMailList();
          var labelsList = document.getElementById("labels-list");
          if (labelsList && typeof htmx !== "undefined") {
            htmx.trigger(labelsList, "load");
          }
        }
      })
      .catch(function(e) {
        console.error(e);
      });
    });
  }

  function deleteSelected() {
    if (selectedEmails.size === 0) return;
    var modal = window.GBModal;
    if (!modal || typeof modal.confirm !== "function") {
      return;
    }
    modal.confirm("Delete " + selectedEmails.size + " emails?", "Delete emails", function () {
      var ids = Array.from(selectedEmails);
      fetch("/api/email/bulk/delete", {
        method: "POST",
        headers: mailAuthHeaders(mailSuiteToken()),
        body: JSON.stringify({ ids: ids })
      })
      .then(function(r) { return r.json(); })
      .then(function(res) {
        if (res && res.success) {
          if (typeof window.showNotification === "function") {
            window.showNotification(ids.length + " emails deleted", "success");
          }
          selectedEmails.clear();
          updateBulkActions();
          refreshMailList();
        } else {
          throw new Error(res.message || "Failed to delete");
        }
      })
      .catch(function(err) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Delete error: " + err.message, "error");
        }
      });
    });
  }

  function saveLabel() {
    var nameInput = document.getElementById("new-label-name");
    var colorInput = document.getElementById("new-label-color");
    if (!nameInput || !nameInput.value.trim()) return;

    var name = nameInput.value.trim();
    var color = colorInput ? colorInput.value : "#3b82f6";  

    fetch("/api/email/labels", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ name: name, color: color })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res && res.success) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Label created successfully", "success");
        }
        document.getElementById("labels-modal").close();
        nameInput.value = "";
        var labelsList = document.getElementById("labels-list");
        if (labelsList && typeof htmx !== "undefined") {
          htmx.trigger(labelsList, "load");
        }
      }
    })
    .catch(function(e) {
      console.error(e);
    });
  }

  function saveSignature() {
    var nameInput = document.getElementById("new-sig-name");
    var contentInput = document.getElementById("new-sig-content");
    if (!nameInput || !nameInput.value.trim() || !contentInput || !contentInput.value.trim()) return;

    var name = nameInput.value.trim();
    var content = contentInput.value.trim();

    fetch("/api/email/signatures", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ name: name, content_html: content, content_plain: content, is_default: false })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Signature saved successfully", "success");
        }
        document.getElementById("new-signature-modal").close();
        nameInput.value = "";
        contentInput.value = "";
        var sigList = document.getElementById("signatures-list");
        if (sigList && typeof htmx !== "undefined") {
          htmx.trigger(sigList, "load");
        }
      }
    })
    .catch(function(e) {
      console.error(e);
    });
  }

  function saveRule() {
    var nameInput = document.getElementById("new-rule-name");
    var condInput = document.getElementById("new-rule-condition");
    var actionInput = document.getElementById("new-rule-action");
    if (!nameInput || !nameInput.value.trim()) return;

    var name = nameInput.value.trim();
    var condition = condInput ? condInput.value.trim() : "";
    var action = actionInput ? actionInput.value : "archive";

    fetch("/api/email/rules", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ name: name, condition: condition, action: action })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res && res.success) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Rule '" + name + "' created successfully", "success");
        }
        document.getElementById("new-rule-modal").close();
        nameInput.value = "";
        if (condInput) condInput.value = "";
        var rulesList = document.getElementById("rules-list");
        if (rulesList && typeof htmx !== "undefined") {
          htmx.trigger(rulesList, "load");
        }
      }
    })
    .catch(function(e) {
      console.error(e);
    });
  }

  // ---- Saved rule switches (#3902) -----------------------------------------
  // The switch used to be paint only: it changed the checkbox but never wrote
  // the rule. A flip now sends exactly one update for the rule it belongs to,
  // shows the value the server acknowledged, and restores the confirmed value
  // with a visible reason when the write fails.
  function ruleText(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function ruleListOf(node) {
    var el = node;
    while (el && el !== document.body) {
      if (el.classList && el.classList.contains("rules-list")) return el;
      el = el.parentNode;
    }
    return null;
  }

  function ruleItemOf(node, list) {
    var el = node;
    while (el && el !== list) {
      if (el.classList && el.classList.contains("rule-item")) return el;
      el = el.parentNode;
    }
    return null;
  }

  function setRuleStatus(item, message, kind) {
    if (!item) return;
    var line = item.querySelector ? item.querySelector(".rule-status") : null;
    if (!line && message) {
      line = document.createElement("p");
      line.className = "rule-status";
      line.setAttribute("data-rule-status", "");
      line.setAttribute("role", "status");
      line.setAttribute("aria-live", "polite");
      item.appendChild(line);
    }
    if (!line) return;
    line.textContent = message || "";
    line.className = "rule-status" + (kind === "error" ? " rule-status-error" : "");
    if (message) {
      line.removeAttribute("hidden");
    } else {
      line.setAttribute("hidden", "");
    }
  }

  function notifyRule(message, kind) {
    if (typeof window.showNotification === "function") {
      window.showNotification(message, kind === "error" ? "error" : "success");
    }
  }

  function saveRuleEnabled(ruleId, enabled) {
    var headers = { "Content-Type": "application/json" };
    if (typeof mailAuthHeaders === "function" && typeof mailSuiteToken === "function") {
      headers = mailAuthHeaders(mailSuiteToken());
    }
    return fetch("/api/email/rules/" + encodeURIComponent(ruleId) + "/enabled", {
      method: "POST",
      headers: headers,
      body: JSON.stringify({ is_active: !!enabled })
    })
    .then(function(response) {
      if (!response || response.ok === false) {
        throw new Error("HTTP " + (response && response.status ? response.status : "error"));
      }
      return response.json();
    })
    .then(function(payload) {
      if (!payload || payload.success !== true || typeof payload.is_active !== "boolean") {
        throw new Error((payload && payload.error) || "Rule update was not acknowledged");
      }
      return payload.is_active;
    });
  }

  function changeRuleEnabled(box) {
    if (!box || box.disabled || box.dataset.rulePending === "1") return;
    var list = ruleListOf(box);
    if (!list) return;
    var ruleId = box.dataset.ruleId || "";
    if (!ruleId) return;
    var item = ruleItemOf(box, list);
    var requested = !!box.checked;
    var confirmed = box.dataset.ruleActive === "1" ? true
      : box.dataset.ruleActive === "0" ? false : !requested;
    var hadFocus = document.activeElement === box;

    box.dataset.rulePending = "1";
    box.disabled = true;
    setRuleStatus(item, ruleText("mail-rule-updating", "Updating…"), "");

    saveRuleEnabled(ruleId, requested)
      .then(function(saved) {
        box.checked = saved;
        box.dataset.ruleActive = saved ? "1" : "0";
        setRuleStatus(item, "", "");
        notifyRule(ruleText(saved ? "mail-rule-enabled" : "mail-rule-disabled",
          saved ? "Rule enabled" : "Rule disabled"), "success");
      }, function() {
        box.checked = confirmed;
        box.dataset.ruleActive = confirmed ? "1" : "0";
        var message = ruleText("mail-rule-update-failed",
          "Could not update the rule. Try again.");
        setRuleStatus(item, message, "error");
        notifyRule(message, "error");
      })
      .finally(function() {
        delete box.dataset.rulePending;
        box.disabled = false;
        if (hadFocus && typeof box.focus === "function") box.focus();
      });
  }

  function handleRuleToggleChange(event) {
    var target = event && event.target;
    if (!target || !target.classList || !target.classList.contains("rule-toggle")) return;
    changeRuleEnabled(target);
  }

  if (document.body) {
    if (window.GBMailRuleToggleHandler) {
      document.body.removeEventListener("change", window.GBMailRuleToggleHandler);
    }
    window.GBMailRuleToggleHandler = handleRuleToggleChange;
    document.body.addEventListener("change", handleRuleToggleChange);
  } else if (document.addEventListener) {
    document.addEventListener("DOMContentLoaded", function() {
      if (!document.body) return;
      if (window.GBMailRuleToggleHandler) {
        document.body.removeEventListener("change", window.GBMailRuleToggleHandler);
      }
      window.GBMailRuleToggleHandler = handleRuleToggleChange;
      document.body.addEventListener("change", handleRuleToggleChange);
    });
  }
  window.GBMailRules = { change: changeRuleEnabled };

  function saveTemplate() {
    var nameInput = document.getElementById("new-template-name");
    var subjInput = document.getElementById("new-template-subject");
    var bodyInput = document.getElementById("new-template-body");
    if (!nameInput || !nameInput.value.trim()) return;

    var name = nameInput.value.trim();
    var subject = subjInput ? subjInput.value.trim() : "";
    var body = bodyInput ? bodyInput.value.trim() : "";

    fetch("/api/email/templates", {
      method: "POST",
      headers: mailAuthHeaders(mailSuiteToken()),
      body: JSON.stringify({ name: name, subject: subject, body: body })
    })
    .then(function(r) { return r.json(); })
    .then(function(res) {
      if (res && res.success) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Template '" + name + "' saved successfully", "success");
        }
        document.getElementById("new-template-modal").close();
        nameInput.value = "";
        if (subjInput) subjInput.value = "";
        if (bodyInput) bodyInput.value = "";
        var templatesList = document.getElementById("templates-list");
        if (templatesList && typeof htmx !== "undefined") {
          htmx.trigger(templatesList, "load");
        }
      }
    })
    .catch(function(e) {
      console.error(e);
    });
  }
