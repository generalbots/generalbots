"use strict";

/*
 * #3487 — one Send email action for the selected task.
 *
 * The action puts the task reference and a link back to Tasks in a Mail draft.
 * The recipient is entered here, so the person confirms it before Mail opens.
 * Nothing is sent until Send is pressed in Mail.
 */
(function (window) {
  if (window.__gbTasksEmail) return;
  window.__gbTasksEmail = true;

  var TO_ID = "task-email-to";
  var BUTTON_ID = "task-email-send";

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function toast(message, kind) {
    if (typeof window.showToast === "function") {
      window.showToast(message, kind || "warning");
      return;
    }
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(t("tasks-title", "Tasks"), message, kind || "warning");
    }
  }

  function selectedId() {
    return window.TasksState ? window.TasksState.selectedTaskId : null;
  }

  function sendEmail() {
    var toInput = document.getElementById(TO_ID);
    var to = toInput ? toInput.value.trim() : "";
    if (!to) {
      toast(t("share-enter-email", "Enter an email"));
      return;
    }
    var id = selectedId();
    if (!id) {
      toast(t("tasks-select-task", "Select a task"));
      return;
    }
    var titleNode = document.getElementById("detail-title");
    var label = (titleNode && titleNode.textContent ? titleNode.textContent : "").trim() ||
      t("tasks-title", "Tasks");
    if (!window.GBSendEmail || typeof window.GBSendEmail.compose !== "function") return;
    var link = window.location.origin + "/tasks";
    window.GBSendEmail.compose({
      to: to,
      subject: label,
      body: t("mail-record-context", "Regarding { $label }", { label: label }) +
        "\r\n\r\n" + link,
      record: {
        app: "tasks",
        entity: "task",
        id: String(id),
        label: label
      }
    });
  }

  function mount() {
    var panel = document.getElementById("task-detail-panel");
    if (!panel || panel.querySelector("#" + BUTTON_ID)) return;
    var row = document.createElement("div");
    row.className = "task-email-row";
    row.style.cssText = "display:flex;gap:8px;margin:0 12px 12px;";
    var input = document.createElement("input");
    input.type = "email";
    input.id = TO_ID;
    input.autocomplete = "off";
    input.placeholder = t("mail-placeholder-recipients", "Recipients");
    input.style.cssText =
      "flex:1;min-width:0;padding:8px 10px;border-radius:var(--id-radius-control);" +
      "border:1px solid var(--id-line);background:var(--id-surface-solid);color:var(--id-ink);";
    var button = document.createElement("button");
    button.type = "button";
    button.id = BUTTON_ID;
    button.className = "btn-secondary";
    button.textContent = t("contacts-action-send-email", "Send Email");
    button.addEventListener("click", sendEmail);
    row.appendChild(input);
    row.appendChild(button);
    var share = panel.querySelector(".task-share-btn");
    if (share && share.nextSibling) panel.insertBefore(row, share.nextSibling);
    else panel.appendChild(row);
  }

  function tryMount() {
    if (document.getElementById("task-detail-panel")) mount();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", tryMount);
  } else {
    tryMount();
  }

  var attempts = 0;
  var retry = setInterval(function () {
    attempts += 1;
    if (document.getElementById("task-detail-panel")) { mount(); clearInterval(retry); }
    else if (attempts > 40) clearInterval(retry);
  }, 250);
})(window);
