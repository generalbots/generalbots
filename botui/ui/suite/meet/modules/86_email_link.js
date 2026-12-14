"use strict";

/*
 * #3487 — one Send email action for a meeting.
 *
 * The invite dialog already carries the joinable meeting link. This module adds
 * a recipient field and hands Mail the link, so the invitation is reviewed and
 * sent in Mail. It never posts an invite and never opens the link itself.
 */
(function () {
  if (window.__gbMeetEmailLink) return;
  window.__gbMeetEmailLink = true;

  var TO_ID = "meet-email-link-to";
  var BUTTON_ID = "meet-email-link";

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function notify(message) {
    if (typeof window.showNotification === "function") {
      window.showNotification(message);
      return;
    }
    if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(t("nav-meet", "Meet"), message, "error");
    }
  }

  function roomId() {
    var input = document.getElementById("room-id-input");
    return input ? String(input.value || "").trim() : "";
  }

  function meetingLink() {
    var input = document.getElementById("meeting-link");
    var value = input ? String(input.value || "").trim() : "";
    if (!value && typeof window.prepareInviteModal === "function") {
      window.prepareInviteModal();
      value = input ? String(input.value || "").trim() : "";
    }
    return value;
  }

  function sendLink() {
    var toInput = document.getElementById(TO_ID);
    var to = toInput ? toInput.value.trim() : "";
    if (!to) {
      notify(t("share-enter-email", "Enter an email"));
      return;
    }
    var link = meetingLink();
    if (!link) {
      notify(t("meet-join-room-first", "Join a room first"));
      return;
    }
    if (!window.GBSendEmail || typeof window.GBSendEmail.compose !== "function") {
      return;
    }
    var title = document.getElementById("room-title");
    var label = (title && title.textContent ? title.textContent : "").trim() ||
      t("nav-meet", "Meet");
    window.GBSendEmail.compose({
      to: to,
      subject: label,
      body: t("mail-record-context", "Regarding { $label }", { label: label }) +
        "\r\n\r\n" + link,
      record: {
        app: "meet",
        entity: "meeting",
        id: roomId(),
        label: label
      }
    });
  }

  function ensure() {
    var modal = document.getElementById("invite-modal");
    if (!modal) return false;
    var actions = modal.querySelector(".modal-actions");
    if (!actions) return false;
    if (actions.querySelector("#" + BUTTON_ID)) return true;
    var row = document.createElement("div");
    row.className = "meet-email-link-row";
    row.style.cssText = "display:flex;gap:8px;align-items:center;margin-right:auto;";
    var input = document.createElement("input");
    input.type = "email";
    input.id = TO_ID;
    input.autocomplete = "off";
    input.placeholder = t("mail-placeholder-recipients", "Recipients");
    input.style.cssText =
      "min-width:180px;padding:8px 10px;border-radius:var(--id-radius-control);" +
      "border:1px solid var(--id-line);background:var(--id-paper);color:var(--id-ink);";
    var button = document.createElement("button");
    button.type = "button";
    button.id = BUTTON_ID;
    button.className = "btn-secondary";
    button.textContent = t("contacts-action-send-email", "Send Email");
    button.addEventListener("click", sendLink);
    row.appendChild(input);
    row.appendChild(button);
    actions.insertBefore(row, actions.firstChild);
    return true;
  }

  var attempts = 0;
  var retry = setInterval(function () {
    attempts += 1;
    if (ensure() || attempts > 40) clearInterval(retry);
  }, 250);

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ensure);
  } else {
    ensure();
  }
})();
